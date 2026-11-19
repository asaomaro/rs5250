//! A Node-free verification receipt for one read-only, exactly identified SCS spool (spool D5).
use super::support;
use serde_json::{Value, json};
use std::time::Duration;
use ts5250_hostserver::{
    auth::{AdditionalFactor, Credentials},
    client::{
        Client, CommandClient, ListCleanup, ListCompletion, PrintClient, PrintFailure,
        PrintFailureKind, PrintOptions, SpoolCleanup, SpoolTransferEnd,
    },
    error::{Error, ErrorKind},
    handshake::Service,
    lists::ListOptions,
    program::names::ObjectName,
    spool::{SpoolQuery, SpoolReadOptions},
};
use ts5250_scs::model::ScsLimits;

pub(super) const RECEIPT_CAP: usize = 1024;
const BODY_LIMIT: usize = 64 * 1024;
const STEPS: [&str; 10] = [
    "command_open",
    "own_list",
    "command_closed",
    "print_open",
    "scs_attributes",
    "no_waiting_message",
    "eof",
    "spool_closed",
    "scs_decoded",
    "print_closed",
];

pub(super) struct Policy {
    list: ListOptions,
    print: PrintOptions,
    read: SpoolReadOptions,
}
impl Policy {
    pub(super) fn new(timeout: Duration) -> Result<Self, Error> {
        Ok(Self {
            list: ListOptions::new(1, 1).map_err(|_| Error::new(ErrorKind::InvalidLimit))?,
            print: PrintOptions::default().with_timeout(timeout)?,
            read: SpoolReadOptions::new(BODY_LIMIT, 4096, 32)?.with_wire_bytes(2 * BODY_LIMIT)?,
        })
    }
}

pub(super) struct Requests {
    profile: ObjectName,
    policy: Policy,
    print_credentials: (Credentials, Option<AdditionalFactor>),
}
impl Requests {
    pub(super) fn new(
        profile: &str,
        timeout: Duration,
        print_credentials: (Credentials, Option<AdditionalFactor>),
    ) -> Result<Self, ()> {
        Ok(Self {
            profile: ObjectName::new(profile).map_err(|_| ())?,
            policy: Policy::new(timeout).map_err(|_| ())?,
            print_credentials,
        })
    }
}

#[derive(Default)]
struct Receipt {
    confirmed: usize,
    size: Option<&'static str>,
}
impl Receipt {
    fn confirm(&mut self) {
        self.confirmed += 1;
    }

    fn finish(self, failure: Option<Failure>) -> (Value, u8) {
        let ok = self.confirmed == STEPS.len() && failure.is_none();
        let error = failure.map(|failure| {
            json!({
                "step": STEPS[self.confirmed],
                "kind": failure.kind,
                "delivery": failure.delivery,
                "return_code": failure.return_code,
            })
        });
        let document = json!({
            "version": 1,
            "scenario": "spool",
            "ok": ok,
            "steps": &STEPS[..self.confirmed],
            "body_size": self.size,
            "failure": error,
        });
        (document, if ok { 0 } else { 1 })
    }
}

struct Failure {
    kind: &'static str,
    delivery: Option<&'static str>,
    return_code: Option<u16>,
}
impl Failure {
    fn local(kind: &'static str) -> Self {
        Self {
            kind,
            delivery: None,
            return_code: None,
        }
    }

    fn print(error: &PrintFailure) -> Self {
        let (kind, return_code) = match error.kind() {
            PrintFailureKind::Input(_) => ("input", None),
            PrintFailureKind::Conversation(_) => ("conversation", None),
            PrintFailureKind::InvalidResponse(_) => ("invalid_response", None),
            PrintFailureKind::HostRefused { return_code } => ("host_refused", Some(return_code)),
            PrintFailureKind::UnexpectedReturnCode { return_code } => {
                ("unexpected_return_code", Some(return_code))
            }
            PrintFailureKind::WorkLimit => ("work_limit", None),
        };
        Self {
            kind,
            delivery: Some(support::delivery_name(error.delivery())),
            return_code,
        }
    }
}

pub(super) fn early_failure() -> Value {
    Receipt::default()
        .finish(Some(Failure::local("unavailable")))
        .0
}

pub(super) async fn run(client: Client, command: CommandClient, requests: Requests) -> (Value, u8) {
    let mut receipt = Receipt::default();
    receipt.confirm();
    let failure = suite(&client, command, requests, &mut receipt).await.err();
    receipt.finish(failure)
}

async fn suite(
    client: &Client,
    mut command: CommandClient,
    requests: Requests,
    receipt: &mut Receipt,
) -> Result<(), Failure> {
    let list = command
        .list_spooled_files(SpoolQuery::default(), requests.policy.list)
        .await;
    if !matches!(list.cleanup, ListCleanup::Acknowledged)
        || !matches!(
            list.completion,
            ListCompletion::Complete | ListCompletion::MaxEntries { .. }
        )
    {
        return Err(Failure::local("unconfirmed_list"));
    }
    let [entry] =
        <[_; 1]>::try_from(list.entries).map_err(|_| Failure::local("scope_unavailable"))?;
    let identity = entry.id;
    if identity.job_user().expose() != requests.profile.expose() {
        return Err(Failure::local("scope_unavailable"));
    }
    receipt.confirm();
    command
        .close()
        .await
        .map_err(|_| Failure::local("local_close"))?;
    receipt.confirm();

    let (credentials, factor) = requests.print_credentials;
    let connection = client
        .connect(Service::Print, credentials, factor)
        .await
        .map_err(|_| Failure::local("unavailable"))?;
    let mut print = PrintClient::open(connection, requests.policy.print)
        .await
        .map_err(|error| Failure::print(&error))?;
    receipt.confirm();
    let attributes = print
        .retrieve_spool_attributes(&identity)
        .await
        .map_err(|error| Failure::print(&error))?;
    if attributes.format() != Some("*SCS")
        || attributes.job_ccsid().is_none()
        || attributes.available_bytes().is_none()
    {
        return Err(Failure::local("scs_unavailable"));
    }
    receipt.confirm();
    if print
        .retrieve_waiting_message(&identity)
        .await
        .map_err(|error| Failure::print(&error))?
        .is_some()
    {
        return Err(Failure::local("waiting_message"));
    }
    receipt.confirm();

    let result = print
        .read_spooled_file(&identity, requests.policy.read)
        .await;
    if let SpoolTransferEnd::Failed(error) = result.end() {
        return Err(Failure::print(error));
    }
    receipt.size = Some(match result.body().len() {
        0 => "empty",
        1..=4096 => "up_to_4_kib",
        _ => "over_4_kib",
    });
    receipt.confirm();
    match result.cleanup() {
        SpoolCleanup::Acknowledged => {}
        SpoolCleanup::Failed(error) | SpoolCleanup::Unknown(Some(error)) => {
            return Err(Failure::print(error));
        }
        _ => return Err(Failure::local("unconfirmed_spool_close")),
    }
    receipt.confirm();
    if !result
        .attributes()
        .is_some_and(|observed| observed.job_ccsid() == attributes.job_ccsid())
    {
        return Err(Failure::local("scs_unavailable"));
    }
    let limits = ScsLimits {
        max_input_bytes: BODY_LIMIT,
        ..ScsLimits::default()
    };
    let decoded = result
        .decode_scs(None, limits)
        .map_err(|_| Failure::local("scs_decode"))?;
    if decoded.truncated_tail || decoded.pages.is_empty() {
        return Err(Failure::local("scs_decode"));
    }
    receipt.confirm();
    print
        .close()
        .await
        .map_err(|_| Failure::local("local_close"))?;
    receipt.confirm();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn receipt_capacity_covers_all_complete_and_failed_prefixes() {
        for confirmed in 0..=STEPS.len() {
            let receipt = Receipt {
                confirmed,
                size: Some("over_4_kib"),
            };
            let failure = (confirmed < STEPS.len()).then_some(Failure {
                kind: "unexpected_return_code",
                delivery: Some("possibly_sent"),
                return_code: Some(u16::MAX),
            });
            let (report, _) = receipt.finish(failure);
            assert!(support::count(&report).unwrap() < RECEIPT_CAP);
        }
    }
}
