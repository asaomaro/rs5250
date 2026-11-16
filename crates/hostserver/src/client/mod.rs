//! Optional I/O owner. Runtime and trust are supplied by the caller; pure authentication never imports this module.
mod bootstrap;
mod config;
mod connection;
mod dns;
mod error;
mod frame;
mod transport;

pub use config::{ClientConfig, Host, PortSelection, Timeouts, TlsTrust};
pub use error::{ClientError, ClientErrorKind, ConnectionState, Delivery, Phase};

/// Prepared configuration only: no background resolver, socket, runtime or credentials are retained.
pub struct Client {
    config: ClientConfig,
    dns: Option<dns::Prepared>,
}
impl Client {
    /// Synchronously prepare resolver configuration; network operations require the caller's Tokio time/net runtime.
    pub fn prepare(config: ClientConfig) -> Result<Self, ClientError> {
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
}
impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Client { redacted }")
    }
}
