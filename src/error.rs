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
#[derive(Debug)]
#[non_exhaustive]
pub enum FouError {
    /// A reply carried a payload which is not valid for this request.
    UnexpectedMessage(NetlinkMessage<GenlMessage<FouMessage>>),
    /// The kernel reported an error for a request.
    NetlinkError {
        error: ErrorMessage,
        /// Structured request which triggered the error.
        request: Option<Box<NetlinkMessage<GenlMessage<FouMessage>>>>,
    },
    /// A dump ended with a non-zero status code.
    NetlinkDumpError {
        code: i32,
        /// Structured request which triggered the error.
        request: Option<Box<NetlinkMessage<GenlMessage<FouMessage>>>>,
    },
    RequestFailed(String),
    DecodeFailed(DecodeError),
    EncodeFailed(EncodeError),
    IoError(io::Error),
    InvalidInput(String),
    NotFound(String),
    Bug(String),
}

impl Display for FouError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnexpectedMessage(message) => {
                write!(f, "Received an unexpected message {message:?}")
            }
            Self::NetlinkError { error, request } => {
                write!(f, "Received a netlink error message {error}")?;
                if let Some(request) = request {
                    write!(f, ", request: {request:?}")?;
                }
                Ok(())
            }
            Self::NetlinkDumpError { code, request } => {
                write!(
                    f,
                    "Netlink dump failed: {}",
                    io::Error::from_raw_os_error(-code)
                )?;
                if let Some(request) = request {
                    write!(f, ", request: {request:?}")?;
                }
                Ok(())
            }
            Self::RequestFailed(msg) => {
                write!(f, "A netlink request failed: {msg}")
            }
            Self::DecodeFailed(err) => {
                write!(f, "Failed to decode netlink packet: {err}")
            }
            Self::EncodeFailed(err) => {
                write!(f, "Failed to encode netlink packet: {err}")
            }
            Self::IoError(err) => write!(f, "Netlink I/O failed: {err}"),
            Self::InvalidInput(msg) => write!(f, "Invalid input: {msg}"),
            Self::NotFound(msg) => write!(f, "Not found: {msg}"),
            Self::Bug(msg) => write!(f, "A bug in this crate: {msg}"),
        }
    }
}

impl std::error::Error for FouError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::NetlinkError { error, .. } => Some(error),
            Self::DecodeFailed(err) => Some(err),
            Self::EncodeFailed(err) => Some(err),
            Self::IoError(err) => Some(err),
            _ => None,
        }
    }
}

impl From<GenetlinkError> for FouError {
    fn from(err: GenetlinkError) -> Self {
        Self::from_genetlink_error(err, None)
    }
}

impl From<io::Error> for FouError {
    fn from(err: io::Error) -> Self {
        Self::IoError(err)
    }
}

impl From<DecodeError> for FouError {
    fn from(err: DecodeError) -> Self {
        Self::DecodeFailed(err)
    }
}

impl From<EncodeError> for FouError {
    fn from(err: EncodeError) -> Self {
        Self::EncodeFailed(err)
    }
}

impl FouError {
    pub fn kind(&self) -> ErrorKind {
        match self {
            Self::UnexpectedMessage(_) => ErrorKind::Bug,
            Self::NetlinkError { .. } | Self::NetlinkDumpError { .. } => {
                ErrorKind::NetlinkError
            }
            Self::RequestFailed(_) => ErrorKind::RequestFailed,
            Self::DecodeFailed(_) => ErrorKind::DecodeError,
            Self::EncodeFailed(_) => ErrorKind::EncodeError,
            Self::IoError(_) => ErrorKind::IoError,
            Self::InvalidInput(_) => ErrorKind::InvalidInput,
            Self::NotFound(_) => ErrorKind::NotFound,
            Self::Bug(_) => ErrorKind::Bug,
        }
    }

    /// Return the original OS error number when this error wraps one.
    pub fn raw_os_error(&self) -> Option<i32> {
        match self {
            Self::NetlinkError { error, .. } if error.code < 0 => {
                Some(-error.code)
            }
            Self::NetlinkDumpError { code, .. } if *code < 0 => Some(-*code),
            Self::IoError(err) => err.raw_os_error(),
            _ => None,
        }
    }

    /// Return the attached netlink request or unexpected reply, when present.
    pub fn netlink_message(
        &self,
    ) -> Option<&NetlinkMessage<GenlMessage<FouMessage>>> {
        match self {
            Self::UnexpectedMessage(message) => Some(message),
            Self::NetlinkError { request, .. }
            | Self::NetlinkDumpError { request, .. } => request.as_deref(),
            _ => None,
        }
    }

    pub fn invalid_input(msg: impl Into<String>) -> Self {
        Self::InvalidInput(msg.into())
    }

    pub(crate) fn from_genetlink_error(
        err: GenetlinkError,
        request: Option<&NetlinkMessage<GenlMessage<FouMessage>>>,
    ) -> Self {
        match err {
            GenetlinkError::NetlinkError(err) => {
                Self::from_netlink_error(err, request)
            }
            GenetlinkError::DecodeError(err) => Self::DecodeFailed(err),
            GenetlinkError::EncodeError(err) => Self::EncodeFailed(err),
            GenetlinkError::ProtocolError(NetlinkProtoError::SocketIo(err)) => {
                Self::IoError(err)
            }
            GenetlinkError::ProtocolError(NetlinkProtoError::Decode(err)) => {
                Self::DecodeFailed(err)
            }
            GenetlinkError::ProtocolError(NetlinkProtoError::Encode(err)) => {
                Self::EncodeFailed(err)
            }
            GenetlinkError::MulticastGroupNotFound { family, group } => {
                Self::NotFound(format!(
                    "multicast group '{group}' of generic netlink family \
                     '{family}'"
                ))
            }
            err => Self::RequestFailed(err.to_string()),
        }
    }

    pub(crate) fn from_netlink_error(
        mut err: ErrorMessage,
        request: Option<&NetlinkMessage<GenlMessage<FouMessage>>>,
    ) -> Self {
        err.original_request.clear();
        Self::NetlinkError {
            error: err,
            request: request.cloned().map(Box::new),
        }
    }

    pub(crate) fn netlink_dump_error(
        code: i32,
        request: Option<&NetlinkMessage<GenlMessage<FouMessage>>>,
    ) -> Self {
        Self::NetlinkDumpError {
            code,
            request: request.cloned().map(Box::new),
        }
    }

    pub(crate) fn unexpected_message(
        message: NetlinkMessage<GenlMessage<FouMessage>>,
    ) -> Self {
        Self::UnexpectedMessage(message)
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
    fn invalid_input_reports_kind() {
        let err = FouError::invalid_input("missing port");

        assert_eq!(err.kind(), ErrorKind::InvalidInput);
        assert_eq!("Invalid input: missing port", err.to_string());
    }

    #[test]
    fn netlink_error_preserves_code_and_request() {
        let mut error = ErrorMessage::default();
        error.code = -114;
        let request = request();
        let err = FouError::from_netlink_error(error, Some(&request));

        assert_eq!(err.kind(), ErrorKind::NetlinkError);
        assert_eq!(err.raw_os_error(), Some(114));
        assert_eq!(err.netlink_message(), Some(&request));
        let FouError::NetlinkError {
            error,
            request: saved,
        } = err
        else {
            panic!("expected a kernel error");
        };
        assert_eq!(error.code, -114);
        assert!(error.original_request.is_empty());
        assert_eq!(saved.as_deref(), Some(&request));
    }

    #[test]
    fn genetlink_socket_errors_use_io_error() {
        let err = FouError::from(GenetlinkError::ProtocolError(
            NetlinkProtoError::SocketIo(io::Error::from_raw_os_error(13)),
        ));

        assert_eq!(err.kind(), ErrorKind::IoError);
        assert_eq!(err.raw_os_error(), Some(13));
        assert!(std::error::Error::source(&err).is_some());
        assert!(err.to_string().contains("Permission denied"));
    }

    #[test]
    fn decode_errors_expose_source() {
        let decode = DecodeError::new(DecodeErrorKind::InvalidLength, "short");
        let err = FouError::from(GenetlinkError::DecodeError(decode.clone()));

        assert_eq!(err.kind(), ErrorKind::DecodeError);
        assert_eq!(
            err.to_string(),
            format!("Failed to decode netlink packet: {decode}")
        );
        assert!(std::error::Error::source(&err).is_some());
    }

    #[test]
    fn encode_errors_use_encode_error_kind() {
        let err = FouError::from(GenetlinkError::EncodeError(
            EncodeError::too_large("attribute"),
        ));

        assert_eq!(err.kind(), ErrorKind::EncodeError);
        assert!(err.to_string().contains("Failed to encode netlink packet"));
        assert!(std::error::Error::source(&err).is_some());
    }

    #[test]
    fn failed_dump_preserves_code() {
        let request = request();
        let err = FouError::netlink_dump_error(-19, Some(&request));

        assert_eq!(err.kind(), ErrorKind::NetlinkError);
        assert_eq!(err.raw_os_error(), Some(19));
        assert_eq!(err.netlink_message(), Some(&request));
        assert!(err.to_string().contains("No such device"));
    }

    #[test]
    fn unexpected_message_is_exposed() {
        let message = NetlinkMessage::new(
            NetlinkHeader::default(),
            NetlinkPayload::Overrun(vec![1, 2, 3]),
        );
        let err = FouError::unexpected_message(message.clone());

        assert_eq!(err.kind(), ErrorKind::Bug);
        assert_eq!(err.netlink_message(), Some(&message));
    }

    #[test]
    fn multicast_group_error_maps_to_not_found() {
        let err = FouError::from(GenetlinkError::MulticastGroupNotFound {
            family: "fou".to_string(),
            group: "events".to_string(),
        });

        assert_eq!(err.kind(), ErrorKind::NotFound);
    }

    #[test]
    fn raw_genetlink_error_has_no_message() {
        let err = FouError::from(GenetlinkError::NoMessageReceived);

        assert!(err.netlink_message().is_none());
        assert_eq!(
            GenetlinkError::NoMessageReceived.to_string(),
            err.to_string()
                .trim_start_matches("A netlink request failed: ")
        );
    }
}
