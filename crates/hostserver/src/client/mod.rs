//! Optional I/O owner. Runtime and trust are supplied by the caller; pure authentication never imports this module.
mod bootstrap;
mod command;
mod config;
mod connection;
mod data_queue;
pub mod database;
mod ddm;
mod dns;
mod error;
mod frame;
mod ifs;
mod print;
mod transport;

pub use command::{
    CommandClient, CommandMetadata, CommandOptions, DefinedOperationReply, DefinitionFailure,
    DefinitionOperationReply, DefinitionPolicy, ListCleanup, ListCompletion, ListFailure,
    ListFailureKind, ListResult, OpenError, OperationError, OperationReply, PcmlOperationReply,
    QueueOperationReply, ReplyDisposition, ServiceOperationReply,
};
pub use config::{ClientConfig, Host, PortSelection, Timeouts, TlsTrust};
pub use connection::Connection;
pub use data_queue::{
    DataQueueClient, DataQueueFailure, DataQueueFailureKind, DataQueueMetadata,
    DataQueueMutationOutcome, DataQueueOptions, DataQueueStage,
};
pub use ddm::{
    DdmClient, DdmMember, DdmMemberFailure, DdmMemberFailureKind, DdmMemberOperation, DdmMetadata,
    DdmOptions, DdmWriteReport,
};
pub use error::{ClientError, ClientErrorKind, ConnectionState, Delivery, Phase};
pub use ifs::{
    DirectoryCursor, IfsClient, IfsContentTag, IfsFailure, IfsFailureKind, IfsFileCleanup,
    IfsMetadata, IfsMutationOutcome, IfsOptions, IfsReadEnd, IfsReadResult, IfsRenamePolicy,
    IfsStage, IfsTextResult, IfsWriteEnd, IfsWriteOpen, IfsWriteResult,
};
pub use print::{
    PrintClient, PrintFailure, PrintFailureKind, PrintLanguage, PrintMetadata, PrintOptions,
    PrintStage, SpoolCleanup, SpoolMutationOutcome, SpoolReadResult, SpoolTransferEnd,
    WaitingMessage,
};

/// Identity alone links separately authenticated sockets from one preparation; it contains no credentials.
pub(crate) struct PreparedContext;

/// Prepared configuration only: no background resolver, socket, runtime or credentials are retained.
/// ```compile_fail
/// use ts5250_hostserver::client::Client;
/// fn duplicate(client: &Client) -> Client { client.clone() }
/// ```
/// ```compile_fail
/// use ts5250_hostserver::client::Client;
/// fn context(client: &Client) { let _ = &client.context; }
/// ```
pub struct Client {
    config: ClientConfig,
    dns: Option<dns::Prepared>,
    context: std::sync::Arc<PreparedContext>,
}
impl Client {
    /// Synchronously prepare DNS and discard an OS RNG readiness probe; network operations require the caller's Tokio time/net runtime.
    pub fn prepare(config: ClientConfig) -> Result<Self, ClientError> {
        Self::prepare_with(config, || {
            config::entropy(Phase::Prepare, Delivery::NotSent)
        })
    }
    /// A private readiness seam tests admission failure without a public seed override or global RNG hook.
    fn prepare_with(
        config: ClientConfig,
        readiness: impl FnOnce() -> Result<crate::auth::Seed, ClientError>,
    ) -> Result<Self, ClientError> {
        drop(readiness()?);
        let dns = if config.host.ip().is_some() {
            None
        } else {
            Some(dns::Prepared::system()?)
        };
        Ok(Self {
            config,
            dns,
            context: std::sync::Arc::new(PreparedContext),
        })
    }
    /// Return anonymous host attributes after normal close; this does not authenticate any user.
    pub async fn attributes(&self) -> Result<crate::handshake::AttributesReply, ClientError> {
        bootstrap::attributes(self).await
    }
    /// Authenticate one owned credential set and return the interpreted sign-on reply after normal close.
    pub async fn verify_signon(
        &self,
        credentials: crate::auth::Credentials,
        factor: Option<crate::auth::AdditionalFactor>,
    ) -> Result<crate::handshake::SignonReply, ClientError> {
        bootstrap::verify_signon(self, credentials, factor).await
    }
    /// Authenticate a selected general service, retaining only its owned reply and single socket.
    pub async fn connect(
        &self,
        service: crate::handshake::Service,
        credentials: crate::auth::Credentials,
        factor: Option<crate::auth::AdditionalFactor>,
    ) -> Result<Connection, ClientError> {
        bootstrap::connect(self, service, credentials, factor).await
    }
    /// Authenticate a dedicated DDM socket pinned to the sign-on peer.
    pub async fn connect_ddm(
        &self,
        options: DdmOptions,
        credentials: crate::auth::Credentials,
        factor: Option<crate::auth::AdditionalFactor>,
    ) -> Result<DdmClient, ClientError> {
        ddm::connect(self, options, credentials, factor).await
    }
}
impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Client { redacted }")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn readiness_is_required_per_prepare_and_not_cached_in_client() {
        let calls = std::cell::Cell::new(0);
        let cfg = || ClientConfig::plaintext(Host::new("127.0.0.1").unwrap());
        let error = Client::prepare_with(cfg(), || {
            calls.set(calls.get() + 1);
            Err(ClientError::new(
                ClientErrorKind::Entropy,
                Phase::Prepare,
                Delivery::NotSent,
            ))
        })
        .unwrap_err();
        assert_eq!(error.kind(), ClientErrorKind::Entropy);
        for _ in 0..2 {
            Client::prepare_with(cfg(), || {
                calls.set(calls.get() + 1);
                Ok(crate::auth::Seed::new([0; 8]))
            })
            .unwrap();
        }
        assert_eq!(calls.get(), 3);
    }
}

#[cfg(test)]
mod bootstrap_identity_tests {
    use super::*;
    use crate::{
        auth::{Credentials, Password, UserId},
        handshake::Service,
    };
    use std::{num::NonZeroU16, sync::Arc, time::Duration};
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::{TcpListener, TcpStream},
    };

    /// Independent synthetic wire reply, with no fixture seed or credentials observed from a real host.
    fn reply(server: u16, id: u16, template: &[u8], params: &[(u16, &[u8])]) -> Vec<u8> {
        let length = 20
            + template.len()
            + params
                .iter()
                .map(|(_, bytes)| 6 + bytes.len())
                .sum::<usize>();
        let mut bytes = vec![0; 20];
        bytes[..4].copy_from_slice(&(length as u32).to_be_bytes());
        bytes[6..8].copy_from_slice(&server.to_be_bytes());
        bytes[16..18].copy_from_slice(&(template.len() as u16).to_be_bytes());
        bytes[18..20].copy_from_slice(&id.to_be_bytes());
        bytes.extend_from_slice(template);
        for (code, payload) in params {
            bytes.extend_from_slice(&((payload.len() + 6) as u32).to_be_bytes());
            bytes.extend_from_slice(&code.to_be_bytes());
            bytes.extend_from_slice(payload);
        }
        bytes
    }
    /// Bound every peer operation and verify the bootstrap raw-zero request identity.
    async fn request(stream: &mut TcpStream, server: u16, id: u16) {
        tokio::time::timeout(Duration::from_secs(3), async {
            let mut header = [0; 20];
            stream.read_exact(&mut header).await.unwrap();
            let length = u32::from_be_bytes(header[..4].try_into().unwrap()) as usize;
            assert!((20..=8192).contains(&length));
            assert_eq!(u16::from_be_bytes(header[6..8].try_into().unwrap()), server);
            assert_eq!(u16::from_be_bytes(header[18..20].try_into().unwrap()), id);
            assert_eq!(&header[12..16], &[0; 4]);
            let mut payload = vec![0; length - 20];
            stream.read_exact(&mut payload).await.unwrap();
        })
        .await
        .unwrap();
    }
    /// EOF, without any extra request, proves drop closes instead of opening cleanup or retry sockets.
    async fn eof(stream: &mut TcpStream) {
        let mut byte = [0];
        assert_eq!(
            tokio::time::timeout(Duration::from_secs(3), stream.read(&mut byte))
                .await
                .unwrap()
                .unwrap(),
            0
        );
    }

    #[tokio::test]
    async fn actual_bootstrap_hands_the_same_prepared_identity_to_each_database_connection() {
        let signon = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let database = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let config = ClientConfig::plaintext(Host::new("127.0.0.1").unwrap())
            .with_signon_port(PortSelection::Explicit(
                NonZeroU16::new(signon.local_addr().unwrap().port()).unwrap(),
            ))
            .with_service_port(
                Service::Database,
                PortSelection::Explicit(
                    NonZeroU16::new(database.local_addr().unwrap().port()).unwrap(),
                ),
            );
        let first = Client::prepare(config.clone()).unwrap();
        let separately_prepared = Client::prepare(config).unwrap();
        assert!(!Arc::ptr_eq(&first.context, &separately_prepared.context));
        let auth_peer = tokio::spawn(async move {
            let mut accepted = 0;
            for _ in 0..2 {
                let (mut stream, _) = signon.accept().await.unwrap();
                accepted += 1;
                request(&mut stream, 0xe009, 0x7003).await;
                stream
                    .write_all(&reply(
                        0xe009,
                        0xf003,
                        &[0; 4],
                        &[
                            (0x1101, &0x00070501u32.to_be_bytes()),
                            (0x1102, &18u16.to_be_bytes()),
                            (0x1119, &[2]),
                            (0x1103, &[8, 7, 6, 5, 4, 3, 2, 1]),
                        ],
                    ))
                    .await
                    .unwrap();
                request(&mut stream, 0xe009, 0x7006).await;
                eof(&mut stream).await;
            }
            assert!(
                tokio::time::timeout(Duration::from_millis(20), signon.accept())
                    .await
                    .is_err()
            );
            accepted
        });
        let service_peer = tokio::spawn(async move {
            let mut accepted = 0;
            for _ in 0..2 {
                let (mut stream, _) = database.accept().await.unwrap();
                accepted += 1;
                request(&mut stream, Service::Database.server_id(), 0x7001).await;
                let mut template = vec![0; 4];
                template.extend_from_slice(&[8, 7, 6, 5, 4, 3, 2, 1]);
                stream
                    .write_all(&reply(
                        Service::Database.server_id(),
                        0xf001,
                        &template,
                        &[],
                    ))
                    .await
                    .unwrap();
                request(&mut stream, Service::Database.server_id(), 0x7002).await;
                stream
                    .write_all(&reply(Service::Database.server_id(), 0xf002, &[0; 4], &[]))
                    .await
                    .unwrap();
                eof(&mut stream).await;
            }
            assert!(
                tokio::time::timeout(Duration::from_millis(20), database.accept())
                    .await
                    .is_err()
            );
            accepted
        });
        for _ in 0..2 {
            let credentials = Credentials::new(
                UserId::new("USER").unwrap(),
                Password::new("password".into()).unwrap(),
            );
            let parts = first
                .connect(Service::Database, credentials, None)
                .await
                .unwrap()
                .into_database_parts(64, Phase::Exchange)
                .unwrap();
            assert!(Arc::ptr_eq(&parts.context, &first.context));
            assert!(!Arc::ptr_eq(&parts.context, &separately_prepared.context));
            assert_eq!(parts.authenticated_version, 0x70501);
            drop(parts);
        }
        assert_eq!(auth_peer.await.unwrap(), 2);
        assert_eq!(service_peer.await.unwrap(), 2);
    }
}
