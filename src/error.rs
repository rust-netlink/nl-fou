// SPDX-License-Identifier: MIT

use std::{
    fmt::{self, Display},
    io,
};

use genetlink::GenetlinkError;
use netlink_packet_core::{
    DecodeError, EncodeError, ErrorMessage, NetlinkMessage,
};
use netlink_packet_fou::FouMessage;
use netlink_packet_generic::GenlMessage;
use netlink_proto::NetlinkProtoError;

/// Kind of a [`FouError`].
///
/// This enum is `#[non_exhaustive]`, a `match` on it needs a wildcard arm.
/// Otherwise every new error kind would break the code of every user.
#[derive(Clone, Copy, Eq, PartialEq, Debug)]
#[non_exhaustive]
pub enum ErrorKind {
    Bug,
    NetlinkError,
    RequestFailed,
    DecodeError,
    EncodeError,
    IoError,
    /// Invalid input from the caller, e.g. missing required property.
    InvalidInput,
    /// The requested object does not exist.
    NotFound,
}

impl Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Bug => "bug",
            Self::NetlinkError => "netlink_error",
            Self::RequestFailed => "request_failed",
            Self::DecodeError => "decode_error",
            Self::EncodeError => "encode_error",
            Self::IoError => "io_error",
            Self::InvalidInput => "invalid_input",
            Self::NotFound => "not_found",
        })
    }
}

/// Error returned by FOU connection and request operations.
///
/// `kind` and `msg` are the stable public view of the error. Other details,
/// such as the errno and the netlink message, are available through
/// [FouError::raw_os_error] and [FouError::netlink_message].
///
/// This struct is `#[non_exhaustive]`, it can not be built with a struct
/// literal outside of this crate. Use [FouError::new] or
/// [FouError::invalid_input] instead.
#[derive(Debug)]
#[non_exhaustive]
pub struct FouError {
    /// The kind of this error.
    pub kind: ErrorKind,
    /// Human-readable error message.
    pub msg: String,
    errno: Option<i32>,
    netlink_msg: Option<Box<NetlinkMessage<GenlMessage<FouMessage>>>>,
    source: Option<Box<dyn std::error::Error + Send + Sync>>,
}

impl Display for FouError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.kind, self.msg)
    }
}

impl std::error::Error for FouError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.source
            .as_deref()
            .map(|err| err as &(dyn std::error::Error + 'static))
    }
}

impl From<GenetlinkError> for FouError {
    fn from(err: GenetlinkError) -> Self {
        Self::from_genetlink_error(err, None)
    }
}

impl From<io::Error> for FouError {
    fn from(err: io::Error) -> Self {
        Self::from_io_error(err, None)
    }
}

impl From<DecodeError> for FouError {
    fn from(err: DecodeError) -> Self {
        Self::from_decode_error(err, None)
    }
}

impl From<EncodeError> for FouError {
    fn from(err: EncodeError) -> Self {
        Self::from_encode_error(err, None)
    }
}

impl FouError {
    /// Create an error with the given kind and message.
    pub fn new(kind: ErrorKind, msg: impl Into<String>) -> Self {
        Self {
            kind,
            msg: msg.into(),
            errno: None,
            netlink_msg: None,
            source: None,
        }
    }

    /// Return the kind of this error.
    pub fn kind(&self) -> ErrorKind {
        self.kind
    }

    /// Return the human-readable message of this error.
    pub fn message(&self) -> &str {
        &self.msg
    }

    /// Return the original OS error number when this error wraps one.
    pub fn raw_os_error(&self) -> Option<i32> {
        self.errno
    }

    /// Return the attached netlink request or unexpected reply, when present.
    pub fn netlink_message(
        &self,
    ) -> Option<&NetlinkMessage<GenlMessage<FouMessage>>> {
        self.netlink_msg.as_deref()
    }

    /// Create an invalid-input error from the given message.
    pub fn invalid_input(msg: impl Into<String>) -> Self {
        Self::new(ErrorKind::InvalidInput, msg)
    }

    pub(crate) fn from_genetlink_error(
        err: GenetlinkError,
        request: Option<&NetlinkMessage<GenlMessage<FouMessage>>>,
    ) -> Self {
        match err {
            GenetlinkError::NetlinkError(err) => {
                Self::from_netlink_error(err, request)
            }
            GenetlinkError::DecodeError(err) => {
                Self::from_decode_error(err, request)
            }
            GenetlinkError::EncodeError(err) => {
                Self::from_encode_error(err, request)
            }
            GenetlinkError::ProtocolError(NetlinkProtoError::SocketIo(err)) => {
                Self::from_io_error(err, request)
            }
            GenetlinkError::ProtocolError(NetlinkProtoError::Decode(err)) => {
                Self::from_decode_error(err, request)
            }
            GenetlinkError::ProtocolError(NetlinkProtoError::Encode(err)) => {
                Self::from_encode_error(err, request)
            }
            err => {
                let kind = match &err {
                    GenetlinkError::MulticastGroupNotFound { .. } => {
                        ErrorKind::NotFound
                    }
                    _ => ErrorKind::RequestFailed,
                };
                let msg = err.to_string();
                Self {
                    kind,
                    msg,
                    errno: None,
                    netlink_msg: request.cloned().map(Box::new),
                    source: Some(Box::new(err)),
                }
            }
        }
    }

    pub(crate) fn from_netlink_error(
        mut err: ErrorMessage,
        request: Option<&NetlinkMessage<GenlMessage<FouMessage>>>,
    ) -> Self {
        let errno = (err.code < 0).then_some(-err.code);
        let msg = format!("Netlink error: {err}");
        err.original_request.clear();
        Self {
            kind: Self::kind_for_errno(errno),
            msg,
            errno,
            netlink_msg: request.cloned().map(Box::new),
            source: Some(Box::new(err)),
        }
    }

    pub(crate) fn netlink_dump_error(
        code: i32,
        request: Option<&NetlinkMessage<GenlMessage<FouMessage>>>,
    ) -> Self {
        let errno = (code < 0).then_some(-code);
        let err = io::Error::from_raw_os_error(-code);
        let msg = format!("Netlink dump failed: {err}");
        Self {
            kind: Self::kind_for_errno(errno),
            msg,
            errno,
            netlink_msg: request.cloned().map(Box::new),
            source: Some(Box::new(err)),
        }
    }

    pub(crate) fn unexpected_message(
        message: NetlinkMessage<GenlMessage<FouMessage>>,
    ) -> Self {
        let msg = format!("Received an unexpected message {message:?}");
        Self {
            kind: ErrorKind::Bug,
            msg,
            errno: None,
            netlink_msg: Some(Box::new(message)),
            source: None,
        }
    }

    fn from_io_error(
        err: io::Error,
        request: Option<&NetlinkMessage<GenlMessage<FouMessage>>>,
    ) -> Self {
        let msg = format!("Netlink I/O failed: {err}");
        Self {
            kind: ErrorKind::IoError,
            msg,
            errno: err.raw_os_error(),
            netlink_msg: request.cloned().map(Box::new),
            source: Some(Box::new(err)),
        }
    }

    fn from_decode_error(
        err: DecodeError,
        request: Option<&NetlinkMessage<GenlMessage<FouMessage>>>,
    ) -> Self {
        let msg = format!("Failed to decode netlink packet: {err}");
        Self {
            kind: ErrorKind::DecodeError,
            msg,
            errno: None,
            netlink_msg: request.cloned().map(Box::new),
            source: Some(Box::new(err)),
        }
    }

    fn from_encode_error(
        err: EncodeError,
        request: Option<&NetlinkMessage<GenlMessage<FouMessage>>>,
    ) -> Self {
        let msg = format!("Failed to encode netlink packet: {err}");
        Self {
            kind: ErrorKind::EncodeError,
            msg,
            errno: None,
            netlink_msg: request.cloned().map(Box::new),
            source: Some(Box::new(err)),
        }
    }

    fn kind_for_errno(errno: Option<i32>) -> ErrorKind {
        // The kernel reports a missing FOU listener with ESRCH from the
        // targeted get and delete operations.
        if errno == Some(libc::ESRCH) {
            ErrorKind::NotFound
        } else {
            ErrorKind::NetlinkError
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io;

    use genetlink::GenetlinkError;
    use netlink_packet_core::{
        DecodeError, DecodeErrorKind, EncodeError, ErrorMessage, NetlinkHeader,
        NetlinkMessage, NetlinkPayload,
    };
    use netlink_packet_fou::{FouCmd, FouMessage};
    use netlink_packet_generic::GenlMessage;
    use netlink_proto::NetlinkProtoError;

    use super::{ErrorKind, FouError};

    fn request() -> NetlinkMessage<GenlMessage<FouMessage>> {
        NetlinkMessage::from(GenlMessage::from_payload(FouMessage::new(
            FouCmd::Get,
        )))
    }

    #[test]
    fn error_kind_display() {
        for (kind, name) in [
            (ErrorKind::Bug, "bug"),
            (ErrorKind::NetlinkError, "netlink_error"),
            (ErrorKind::RequestFailed, "request_failed"),
            (ErrorKind::DecodeError, "decode_error"),
            (ErrorKind::EncodeError, "encode_error"),
            (ErrorKind::IoError, "io_error"),
            (ErrorKind::InvalidInput, "invalid_input"),
            (ErrorKind::NotFound, "not_found"),
        ] {
            assert_eq!(name, kind.to_string());
        }
    }

    #[test]
    fn invalid_input_reports_kind_and_message() {
        let err = FouError::invalid_input("missing port");

        assert_eq!(err.kind, ErrorKind::InvalidInput);
        assert_eq!(err.kind(), ErrorKind::InvalidInput);
        assert_eq!(err.msg, "missing port");
        assert_eq!(err.message(), "missing port");
        assert_eq!("invalid_input: missing port", err.to_string());
    }

    #[test]
    fn netlink_error_preserves_code_and_request() {
        let mut error = ErrorMessage::default();
        error.code = -114;
        let request = request();
        let err = FouError::from_netlink_error(error, Some(&request));

        assert_eq!(err.kind, ErrorKind::NetlinkError);
        assert_eq!(err.raw_os_error(), Some(114));
        assert_eq!(err.netlink_message(), Some(&request));
        assert!(err.msg.contains("Netlink error"));

        let source = std::error::Error::source(&err)
            .expect("netlink error should expose its source");
        let error = source
            .downcast_ref::<ErrorMessage>()
            .expect("source should be the netlink error message");
        assert_eq!(error.code, -114);
        assert!(error.original_request.is_empty());
    }

    #[test]
    fn genetlink_socket_errors_use_io_error() {
        let err = FouError::from(GenetlinkError::ProtocolError(
            NetlinkProtoError::SocketIo(io::Error::from_raw_os_error(13)),
        ));

        assert_eq!(err.kind, ErrorKind::IoError);
        assert_eq!(err.raw_os_error(), Some(13));
        assert!(std::error::Error::source(&err).is_some());
        assert!(err.msg.contains("Permission denied"));
        assert!(err.to_string().contains("io_error: "));
    }

    #[test]
    fn decode_errors_expose_source() {
        let decode = DecodeError::new(DecodeErrorKind::InvalidLength, "short");
        let err = FouError::from(GenetlinkError::DecodeError(decode.clone()));

        assert_eq!(err.kind, ErrorKind::DecodeError);
        assert_eq!(
            err.msg,
            format!("Failed to decode netlink packet: {decode}")
        );
        assert_eq!(err.to_string(), format!("decode_error: {}", err.msg));
        assert!(std::error::Error::source(&err).is_some());
    }

    #[test]
    fn encode_errors_use_encode_error_kind() {
        let err = FouError::from(GenetlinkError::EncodeError(
            EncodeError::too_large("attribute"),
        ));

        assert_eq!(err.kind, ErrorKind::EncodeError);
        assert!(err.msg.contains("Failed to encode netlink packet"));
        assert!(std::error::Error::source(&err).is_some());
    }

    #[test]
    fn esrch_maps_to_not_found() {
        let mut error = ErrorMessage::default();
        error.code = -libc::ESRCH;
        let request = request();
        let err = FouError::from_netlink_error(error, Some(&request));

        assert_eq!(err.kind, ErrorKind::NotFound);
        assert_eq!(err.raw_os_error(), Some(libc::ESRCH));
        assert_eq!(err.netlink_message(), Some(&request));
    }

    #[test]
    fn failed_dump_preserves_code() {
        let request = request();
        let err = FouError::netlink_dump_error(-19, Some(&request));

        assert_eq!(err.kind, ErrorKind::NetlinkError);
        assert_eq!(err.raw_os_error(), Some(19));
        assert_eq!(err.netlink_message(), Some(&request));
        assert!(err.msg.contains("No such device"));
        assert!(std::error::Error::source(&err).is_some());
    }

    #[test]
    fn unexpected_message_is_exposed() {
        let message = NetlinkMessage::new(
            NetlinkHeader::default(),
            NetlinkPayload::Overrun(vec![1, 2, 3]),
        );
        let err = FouError::unexpected_message(message.clone());

        assert_eq!(err.kind, ErrorKind::Bug);
        assert_eq!(err.netlink_message(), Some(&message));
        assert!(err.msg.contains("unexpected message"));
    }

    #[test]
    fn multicast_group_error_maps_to_not_found() {
        let err = FouError::from(GenetlinkError::MulticastGroupNotFound {
            family: "fou".to_string(),
            group: "events".to_string(),
        });

        assert_eq!(err.kind, ErrorKind::NotFound);
        assert!(err.msg.contains("multicast group 'events'"));
    }

    #[test]
    fn raw_genetlink_error_has_no_message() {
        let err = FouError::from(GenetlinkError::NoMessageReceived);

        assert!(err.netlink_message().is_none());
        assert_eq!(err.kind, ErrorKind::RequestFailed);
        assert_eq!(err.msg, "Desired netlink message type not received");
        assert_eq!(err.to_string(), format!("request_failed: {}", err.msg));
        assert!(std::error::Error::source(&err).is_some());
    }
}
