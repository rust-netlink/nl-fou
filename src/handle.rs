// SPDX-License-Identifier: MIT

use std::sync::Arc;

use futures_util::{Stream, StreamExt, future::ready};
use genetlink::{GenetlinkHandle, RawGenlMessage};
use netlink_packet_core::{
    NLM_F_ACK, NLM_F_DUMP, NLM_F_REQUEST, NetlinkMessage, NetlinkPayload,
};
use netlink_packet_fou::{FouCmd, FouMessage};
use netlink_packet_generic::GenlMessage;
use netlink_proto::ConnectionHandle;

use crate::{ErrorKind, FouConfig, FouError};

/// A handle for issuing FOU generic-netlink requests.
///
/// Cloning the handle is cheap and shares the underlying connection and
/// generic-netlink family ID cache.
#[derive(Clone, Debug)]
pub struct FouHandle {
    handle: GenetlinkHandle,
}

impl From<GenetlinkHandle> for FouHandle {
    fn from(handle: GenetlinkHandle) -> Self {
        Self { handle }
    }
}

impl From<ConnectionHandle<RawGenlMessage>> for FouHandle {
    fn from(handle: ConnectionHandle<RawGenlMessage>) -> Self {
        Self::from(GenetlinkHandle::from(handle))
    }
}

impl FouHandle {
    pub(crate) fn new(handle: GenetlinkHandle) -> Self {
        Self::from(handle)
    }

    /// Add the FOU listener defined by `config`.
    ///
    /// The kernel rejects the request with `EALREADY` when a listener which
    /// holds the same local port, address family, addresses, peer port and
    /// interface index exists; delete it first to replace it.
    pub async fn add(&self, config: &FouConfig) -> Result<(), FouError> {
        self.do_request(config.build(FouCmd::Add)?).await
    }

    /// Delete the FOU listener defined by `config`.
    ///
    /// The listener is identified by its local port, address family, local
    /// and peer addresses, peer port and interface index. Deleting a
    /// listener which does not exist fails with [ErrorKind::NotFound].
    pub async fn delete(&self, config: &FouConfig) -> Result<(), FouError> {
        self.do_request(config.build(FouCmd::Del)?).await
    }

    /// Get the FOU listener selected by `config`.
    ///
    /// The kernel compares the local port, address family, local and peer
    /// addresses, peer port and interface index. The encapsulation type and
    /// IP protocol do not participate in the comparison. A missing listener
    /// is reported with [ErrorKind::NotFound] from the kernel `ESRCH` error.
    pub async fn get(&self, config: &FouConfig) -> Result<FouConfig, FouError> {
        let message = config.build(FouCmd::Get)?;
        let mut stream =
            self.execute(NLM_F_REQUEST | NLM_F_ACK, message).await?;

        let mut listeners = Vec::new();
        while let Some(reply) = stream.next().await {
            listeners.push(reply?);
        }
        match listeners.len() {
            0 => Err(FouError::new(
                ErrorKind::Bug,
                "received no reply for a targeted FOU get",
            )),
            1 => Ok(FouConfig::try_from(listeners.remove(0))?),
            count => Err(FouError::new(
                ErrorKind::Bug,
                format!("received {count} replies for a targeted FOU get"),
            )),
        }
    }

    /// Dump all FOU listeners of the current network namespace.
    ///
    /// Every listener is parsed into a [FouConfig] containing the modeled
    /// attributes. Unmodeled attributes are available through
    /// [FouHandle::request].
    pub async fn get_all(&self) -> Result<Vec<FouConfig>, FouError> {
        let message = FouMessage::new(FouCmd::Get);
        let mut stream =
            self.execute(NLM_F_REQUEST | NLM_F_DUMP, message).await?;

        let mut listeners = Vec::new();
        while let Some(reply) = stream.next().await {
            listeners.push(FouConfig::try_from(reply?)?);
        }
        Ok(listeners)
    }

    /// Send a complete netlink request and return the kernel replies.
    ///
    /// The generic-netlink family ID is resolved automatically. Unlike the
    /// high-level operations, this method does not consume acknowledgements
    /// or dump termination messages, and preserves outer netlink headers and
    /// generic-netlink metadata.
    pub async fn request(
        &self,
        message: NetlinkMessage<GenlMessage<FouMessage>>,
    ) -> Result<
        impl Stream<
            Item = Result<NetlinkMessage<GenlMessage<FouMessage>>, FouError>,
        > + use<>,
        FouError,
    > {
        let request_for_error = message.clone();
        let request_for_stream = message.clone();
        self.handle
            .request(message)
            .await
            .map(move |stream| {
                stream.map(move |reply| {
                    reply.map_err(|err| {
                        FouError::from_genetlink_error(
                            err,
                            Some(&request_for_stream),
                        )
                    })
                })
            })
            .map_err(|err| {
                FouError::from_genetlink_error(err, Some(&request_for_error))
            })
    }

    async fn execute(
        &self,
        nl_header_flags: u16,
        message: FouMessage,
    ) -> Result<
        impl Stream<Item = Result<FouMessage, FouError>> + use<>,
        FouError,
    > {
        let mut nl_msg =
            NetlinkMessage::from(GenlMessage::from_payload(message));
        nl_msg.header.flags = nl_header_flags;
        let request = nl_msg.clone();
        let stream = self.request(nl_msg).await?;
        Ok(parse_nl_msg_stream(request, stream))
    }

    async fn do_request(&self, message: FouMessage) -> Result<(), FouError> {
        // A successful request is acknowledged with an `NLMSG_ERROR`
        // message without an error code, which ends the reply stream
        // without yielding an item, therefore an error is the only way a
        // request fails.
        let mut stream =
            self.execute(NLM_F_REQUEST | NLM_F_ACK, message).await?;
        while let Some(reply) = stream.next().await {
            reply?;
        }
        Ok(())
    }
}

fn parse_nl_msg_stream(
    nl_msg: NetlinkMessage<GenlMessage<FouMessage>>,
    stream: impl Stream<
        Item = Result<NetlinkMessage<GenlMessage<FouMessage>>, FouError>,
    >,
) -> impl Stream<Item = Result<FouMessage, FouError>> {
    let nl_msg = Arc::new(nl_msg);

    stream.filter_map(move |reply| {
        let nl_msg = Arc::clone(&nl_msg);
        ready(match reply {
            Ok(reply_msg) => {
                let (header, payload) = reply_msg.into_parts();
                match payload {
                    NetlinkPayload::InnerMessage(genl_msg) => {
                        let (_genl_hdr, fou_msg, _family_id) =
                            genl_msg.into_parts();
                        Some(Ok(fou_msg))
                    }
                    // An acknowledgement holds no error code and completes
                    // the request.
                    NetlinkPayload::Error(err) if err.code == 0 => None,
                    NetlinkPayload::Error(err) => Some(Err(
                        FouError::from_netlink_error(err, Some(&nl_msg)),
                    )),
                    // A dump reports its error code in the message which
                    // ends the dump.
                    NetlinkPayload::Done(done) => match done.code {
                        None | Some(0) => None,
                        Some(code) => Some(Err(FouError::netlink_dump_error(
                            code,
                            Some(&nl_msg),
                        ))),
                    },
                    NetlinkPayload::Noop => None,
                    // An overrun message holds raw bytes of a message which
                    // could not be read.
                    NetlinkPayload::Overrun(_) => Some(Err(FouError::new(
                        ErrorKind::RequestFailed,
                        "Netlink message overrun, messages were lost",
                    ))),
                    payload => Some(Err(FouError::unexpected_message(
                        NetlinkMessage::new(header, payload),
                    ))),
                }
            }
            Err(e) => Some(Err(e)),
        })
    })
}

#[cfg(test)]
mod tests {
    use futures_util::stream;
    use netlink_packet_core::{DoneMessage, ErrorMessage, NetlinkHeader};
    use netlink_packet_fou::FouAttribute;

    use super::*;

    type NetlinkMsg = NetlinkMessage<GenlMessage<FouMessage>>;

    fn inner_message() -> NetlinkMsg {
        NetlinkMessage::from(GenlMessage::from_payload(FouMessage::from_parts(
            FouCmd::Get,
            vec![FouAttribute::Port(5555)],
        )))
    }

    fn acknowledgement() -> NetlinkMsg {
        NetlinkMessage::new(
            NetlinkHeader::default(),
            NetlinkPayload::Error(ErrorMessage::default()),
        )
    }

    fn error(code: i32) -> NetlinkMsg {
        let mut error_message = ErrorMessage::default();
        error_message.code = code;
        NetlinkMessage::new(
            NetlinkHeader::default(),
            NetlinkPayload::Error(error_message),
        )
    }

    fn done(code: i32) -> NetlinkMsg {
        NetlinkMessage::new(
            NetlinkHeader::default(),
            NetlinkPayload::Done(DoneMessage::new(code)),
        )
    }

    async fn parse_replies(
        replies: Vec<NetlinkMsg>,
    ) -> Vec<Result<FouMessage, FouError>> {
        let replies: Vec<Result<NetlinkMsg, FouError>> =
            replies.into_iter().map(Ok).collect();
        parse_nl_msg_stream(inner_message(), stream::iter(replies))
            .collect()
            .await
    }

    #[tokio::test]
    async fn acknowledgement_and_done_are_not_errors() {
        let replies =
            parse_replies(vec![inner_message(), done(0), acknowledgement()])
                .await;

        assert_eq!(replies.len(), 1);
        assert!(replies[0].is_ok());
    }

    #[tokio::test]
    async fn netlink_error_is_reported() {
        let replies = parse_replies(vec![error(-22)]).await;

        assert_eq!(replies.len(), 1);
        let err = replies[0].as_ref().expect_err("expected an error");
        assert_eq!(err.kind(), crate::ErrorKind::NetlinkError);
        assert_eq!(err.raw_os_error(), Some(22));
        assert!(err.netlink_message().is_some());
        assert!(err.to_string().contains("Invalid argument"));
    }

    #[tokio::test]
    async fn dump_error_is_reported() {
        let replies = parse_replies(vec![done(-19)]).await;

        assert_eq!(replies.len(), 1);
        let err = replies[0].as_ref().expect_err("expected an error");
        assert_eq!(err.kind(), crate::ErrorKind::NetlinkError);
        assert_eq!(err.raw_os_error(), Some(19));
        assert!(err.to_string().contains("No such device"));
    }

    #[tokio::test]
    async fn overrun_is_reported() {
        let replies = parse_replies(vec![NetlinkMessage::new(
            NetlinkHeader::default(),
            NetlinkPayload::Overrun(Vec::new()),
        )])
        .await;

        assert_eq!(replies.len(), 1);
        let err = replies[0].as_ref().expect_err("expected an error");
        assert_eq!(err.kind(), crate::ErrorKind::RequestFailed);
    }

    #[tokio::test]
    async fn stream_error_is_forwarded() {
        let replies =
            vec![Err(FouError::from(std::io::Error::from_raw_os_error(13)))];

        let replies =
            parse_nl_msg_stream(inner_message(), stream::iter(replies))
                .collect::<Vec<_>>()
                .await;

        assert_eq!(replies.len(), 1);
        let err = replies[0].as_ref().expect_err("expected an error");
        assert_eq!(err.kind(), crate::ErrorKind::IoError);
        assert_eq!(err.raw_os_error(), Some(13));
    }
}
