//! Map shared lookup failures to this protocol's phase and delivery contract.
use super::{
    config::{Deadline, Host},
    error::{ClientError, ClientErrorKind as K, Delivery, Phase},
};
use std::net::IpAddr;
use ts5250_base::native_dns::{DnsError, PreparedDns};

#[derive(Clone)]
pub(crate) struct Prepared(PreparedDns);

impl Prepared {
    pub(crate) fn system() -> Result<Self, ClientError> {
        PreparedDns::system().map(Self).map_err(failure)
    }

    pub(crate) async fn resolve(
        &self,
        host: &Host,
        deadline: Deadline,
    ) -> Result<Vec<IpAddr>, ClientError> {
        self.0
            .resolve(host.name(), deadline.instant())
            .await
            .map_err(failure)
    }
}

fn failure(error: DnsError) -> ClientError {
    let kind = match error {
        DnsError::InvalidConfig => K::InvalidConfig,
        DnsError::Resolve => K::Resolve,
        DnsError::Limit => K::Limit,
        DnsError::Allocation => K::Allocation,
        DnsError::Timeout => K::Timeout,
    };
    ClientError::new(kind, Phase::Dns, Delivery::NotSent)
}
