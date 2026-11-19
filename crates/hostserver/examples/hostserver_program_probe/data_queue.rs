//! One read-only check of an absent data queue in the authenticated job's temporary library (DTAQ D5).
use serde_json::{Value, json};
use std::time::Duration;
use ts5250_ebcdic::strict::StrictCodec;
use ts5250_hostserver::{
    auth::{AdditionalFactor, Credentials},
    client::{
        Client, DataQueueClient, DataQueueFailure, DataQueueFailureKind, DataQueueOptions, Delivery,
    },
    data_queue::{DataQueueName, DataQueueRefusal, DataQueueSelector, DataQueueWait},
    handshake::Service,
    program::names::ObjectName,
};

pub(super) const RECEIPT_CAP: usize = 1024;
const LIBRARY: &str = "QTEMP";
const STEPS: [&str; 4] = [
    "data_queue_open",
    "absent_attributes",
    "absent_peek",
    "data_queue_closed",
];

pub(super) struct Requests {
    name: DataQueueName,
    options: DataQueueOptions,
}
impl Requests {
    pub(super) fn new(name: &[u8], ccsid: u16, timeout: Duration) -> Result<Self, ()> {
        let name = std::str::from_utf8(name).map_err(|_| ())?;
        let options = DataQueueOptions::new(u32::from(ccsid))
            .and_then(|options| options.with_timeout(timeout))
            .map_err(|_| ())?;
        let codec = StrictCodec::new(u32::from(ccsid)).map_err(|_| ())?;
        for component in [LIBRARY, name] {
            if codec.encoded_len(component).map_err(|_| ())? > 10 {
                return Err(());
            }
        }
        Ok(Self {
            name: DataQueueName::new(
                ObjectName::new(LIBRARY).map_err(|_| ())?,
                ObjectName::new(name).map_err(|_| ())?,
            ),
            options,
        })
    }
}

fn receipt(confirmed: usize, failure: Option<&'static str>) -> (Value, u8) {
    let ok = failure.is_none() && confirmed == STEPS.len();
    let error = failure.map(|kind| json!({"step":STEPS[confirmed],"kind":kind}));
    (
        json!({"version":1,"scenario":"data_queue","ok":ok,"steps":&STEPS[..confirmed],"failure":error}),
        u8::from(!ok),
    )
}

pub(super) fn early_failure() -> Value {
    receipt(0, Some("unavailable")).0
}

pub(super) async fn run(
    client: Client,
    credentials: Credentials,
    factor: Option<AdditionalFactor>,
    requests: Requests,
) -> (Value, u8) {
    let mut confirmed = 0;
    let failure = suite(client, credentials, factor, requests, &mut confirmed)
        .await
        .err();
    receipt(confirmed, failure)
}

async fn suite(
    client: Client,
    credentials: Credentials,
    factor: Option<AdditionalFactor>,
    requests: Requests,
    confirmed: &mut usize,
) -> Result<(), &'static str> {
    let connection = client
        .connect(Service::DataQueue, credentials, factor)
        .await
        .map_err(|_| "unavailable")?;
    let mut queue = DataQueueClient::open(connection, requests.options)
        .await
        .map_err(|_| "unavailable")?;
    *confirmed += 1;
    verify_absence(queue.attributes(&requests.name).await)?;
    *confirmed += 1;
    verify_absence(
        queue
            .peek(
                &requests.name,
                DataQueueSelector::Unkeyed,
                DataQueueWait::IMMEDIATE,
            )
            .await,
    )?;
    *confirmed += 1;
    queue.close().await.map_err(|_| "local_close")?;
    *confirmed += 1;
    Ok(())
}

fn verify_absence<T>(result: Result<T, DataQueueFailure>) -> Result<(), &'static str> {
    match result {
        Err(error)
            if error.delivery() == Delivery::ReplyReceived
                && error.kind()
                    == (DataQueueFailureKind::HostRefused {
                        return_code: 0xf001,
                        reason: DataQueueRefusal::QueueNotFound,
                    }) =>
        {
            Ok(())
        }
        _ => Err("absence_unconfirmed"),
    }
}
