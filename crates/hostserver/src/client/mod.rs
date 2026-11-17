//! Optional I/O owner. Runtime and trust are supplied by the caller; pure authentication never imports this module.
mod bootstrap;
mod command;
mod config;
mod connection;
mod dns;
mod error;
mod frame;
mod transport;

pub use command::{
    CommandClient, CommandMetadata, CommandOptions, DefinedOperationReply, DefinitionFailure,
    DefinitionOperationReply, DefinitionPolicy, OpenError, OperationError, OperationReply,
    PcmlOperationReply, QueueOperationReply, ReplyDisposition, ServiceOperationReply,
};
pub use config::{ClientConfig, Host, PortSelection, Timeouts, TlsTrust};
pub use connection::Connection;
pub use error::{ClientError, ClientErrorKind, ConnectionState, Delivery, Phase};

/// Prepared configuration only: no background resolver, socket, runtime or credentials are retained.
pub struct Client {
    config: ClientConfig,
    dns: Option<dns::Prepared>,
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
        Ok(Self { config, dns })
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
