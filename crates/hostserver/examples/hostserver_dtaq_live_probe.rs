//! Closed job-local QTEMP Data Queue lifecycle verification probe (`T11.dtaq-live-*`).
//! Exercises create, attributes, send, peek, receive, 1-second wait empty, delete,
//! absent-after-delete, and close without touching any shared library or emitting secrets/body.

use serde::{
    Deserialize, Deserializer,
    de::{self, MapAccess, Visitor},
};
use serde_json::{Value, json};
use std::{
    fmt,
    io::{self, Write},
    process::ExitCode,
    time::Duration,
};
use ts5250_ebcdic::strict::StrictCodec;
use ts5250_hostserver::{
    auth::{AdditionalFactor, Credentials},
    client::{
        Client, ClientConfig, DataQueueClient, DataQueueFailureKind, DataQueueMutationOutcome,
        DataQueueOptions, Delivery,
    },
    data_queue::{
        DataQueueCreateOptions, DataQueueName, DataQueueOrder, DataQueueRead, DataQueueRefusal,
        DataQueueSelector, DataQueueWait,
    },
    handshake::Service,
    program::names::ObjectName,
};

#[allow(dead_code)]
mod support;
use support::{Configuration, Sensitive, Unsigned, names};

const LIBRARY: &str = "QTEMP";
const QUEUE_NAME: &str = "TS5250DQ";
const PAYLOAD: &[u8] = b"RS5250";
const MAX_ENTRY_BYTES: u32 = 64;
const RECEIPT_CAP: usize = 1024;
const STEPS: [&str; 10] = [
    "data_queue_open",
    "created",
    "attributes",
    "sent",
    "peeked",
    "received",
    "waited_empty",
    "deleted",
    "absent_after_delete",
    "closed",
];

names!(Field {
    Version => "version",
    Config => "config",
    Scenario => "scenario",
    User => "user",
    Password => "password",
    Factor => "factor",
    Timeout => "operation_timeout_ms",
    Ccsid => "data_queue_ccsid"
});
names!(Scenario {
    Lifecycle => "data_queue_lifecycle"
});

struct Request {
    config: Configuration,
    user: Sensitive<u16>,
    password: Sensitive<u16>,
    factor: Option<Sensitive<u16>>,
    timeout_ms: u32,
    ccsid: u16,
}

impl<'de> Deserialize<'de> for Request {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Request;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("object")
            }
            fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Self::Value, M::Error> {
                let mut seen = 0u64;
                let (mut version, mut config, mut scenario, mut user, mut password) =
                    (None, None, None, None, None);
                let (mut factor, mut timeout, mut ccsid) = (None, None, None);
                while let Some(key) = map.next_key::<Field>()? {
                    support::mark_seen(&mut seen, key as u32)?;
                    match key {
                        Field::Version => {
                            let value = map.next_value::<Unsigned<u8>>()?;
                            if value.0 != 1 {
                                return Err(de::Error::custom("version"));
                            }
                            version = Some(value.0);
                        }
                        Field::Config => config = Some(map.next_value()?),
                        Field::Scenario => scenario = Some(map.next_value::<Scenario>()?),
                        Field::User => user = Some(map.next_value()?),
                        Field::Password => password = Some(map.next_value()?),
                        Field::Factor => factor = Some(map.next_value()?),
                        Field::Timeout => timeout = Some(map.next_value::<Unsigned<u32>>()?),
                        Field::Ccsid => ccsid = Some(map.next_value::<Unsigned<u16>>()?),
                    }
                }
                let _ = (support::required(version)?, support::required(scenario)?);
                let timeout_ms = support::required(timeout)?.0;
                if !(1000..=300_000).contains(&timeout_ms) {
                    return Err(de::Error::custom("timeout"));
                }
                let ccsid = support::required(ccsid)?.0;
                if ccsid == 0 || ccsid == 65535 {
                    return Err(de::Error::custom("ccsid"));
                }
                Ok(Request {
                    config: support::required(config)?,
                    user: support::required(user)?,
                    password: support::required(password)?,
                    factor,
                    timeout_ms,
                    ccsid,
                })
            }
        }
        d.deserialize_map(V)
    }
}

struct Prepared {
    name: DataQueueName,
    options: DataQueueOptions,
    create_options: DataQueueCreateOptions<'static>,
    wait_one_sec: DataQueueWait,
}

impl Prepared {
    fn new(ccsid: u16, timeout: Duration) -> Result<Self, ()> {
        let options = DataQueueOptions::new(u32::from(ccsid))
            .and_then(|o| o.with_timeout(timeout))
            .map_err(|_| ())?;
        let codec = StrictCodec::new(u32::from(ccsid)).map_err(|_| ())?;
        for part in [LIBRARY, QUEUE_NAME] {
            if codec.encoded_len(part).map_err(|_| ())? > 10 {
                return Err(());
            }
        }
        let name = DataQueueName::new(
            ObjectName::new(LIBRARY).map_err(|_| ())?,
            ObjectName::new(QUEUE_NAME).map_err(|_| ())?,
        );
        let create_options =
            DataQueueCreateOptions::new(MAX_ENTRY_BYTES, DataQueueOrder::Fifo).map_err(|_| ())?;
        let wait_one_sec = DataQueueWait::seconds(1).map_err(|_| ())?;
        Ok(Self {
            name,
            options,
            create_options,
            wait_one_sec,
        })
    }
}

struct Admitted {
    config: ClientConfig,
    credentials: Credentials,
    factor: Option<AdditionalFactor>,
    prepared: Prepared,
    output: Vec<u8>,
}

fn admit(bytes: &[u8]) -> Result<Admitted, ()> {
    if bytes.len() > support::INPUT_LIMIT {
        return Err(());
    }
    let request: Request = serde_json::from_slice(bytes).map_err(|_| ())?;
    let config = request.config.admit()?;
    let (credentials, factor) =
        support::admit_credentials(request.user, request.password, request.factor)?;
    let prepared = Prepared::new(request.ccsid, Duration::from_millis(u64::from(request.timeout_ms)))?;
    let output = support::reserve_output(RECEIPT_CAP)?;
    Ok(Admitted {
        config,
        credentials,
        factor,
        prepared,
        output,
    })
}

fn receipt(confirmed: usize, failure: Option<&'static str>) -> (Value, u8) {
    let ok = failure.is_none() && confirmed == STEPS.len();
    let error = failure.map(|kind| json!({"step": STEPS[confirmed], "kind": kind}));
    (
        json!({
            "version": 1,
            "scenario": "data_queue_lifecycle",
            "ok": ok,
            "steps": &STEPS[..confirmed],
            "failure": error,
        }),
        u8::from(!ok),
    )
}

async fn run_suite(
    client: Client,
    credentials: Credentials,
    factor: Option<AdditionalFactor>,
    prepared: Prepared,
    confirmed: &mut usize,
) -> Result<(), &'static str> {
    let connection = client
        .connect(Service::DataQueue, credentials, factor)
        .await
        .map_err(|_| "unavailable")?;
    let mut queue = DataQueueClient::open(connection, prepared.options)
        .await
        .map_err(|_| "unavailable")?;
    *confirmed += 1;

    match queue.create(&prepared.name, prepared.create_options).await {
        DataQueueMutationOutcome::Acknowledged => {}
        DataQueueMutationOutcome::Refused(_) => return Err("create_refused"),
        DataQueueMutationOutcome::NotSent(_) => return Err("create_not_sent"),
        DataQueueMutationOutcome::Unknown(_) => return Err("create_unknown"),
    }
    *confirmed += 1;

    let attrs = queue
        .attributes(&prepared.name)
        .await
        .map_err(|_| "attributes_failed")?;
    if attrs.maximum_entry_bytes() != MAX_ENTRY_BYTES {
        return Err("attributes_mismatch");
    }
    *confirmed += 1;

    match queue.send(&prepared.name, PAYLOAD, None).await {
        DataQueueMutationOutcome::Acknowledged => {}
        DataQueueMutationOutcome::Refused(_) => return Err("send_refused"),
        DataQueueMutationOutcome::NotSent(_) => return Err("send_not_sent"),
        DataQueueMutationOutcome::Unknown(_) => return Err("send_unknown"),
    }
    *confirmed += 1;

    match queue
        .peek(&prepared.name, DataQueueSelector::Unkeyed, DataQueueWait::IMMEDIATE)
        .await
        .map_err(|_| "peek_failed")?
    {
        DataQueueRead::Entry(entry) if entry.expose_body() == PAYLOAD => {}
        _ => return Err("peek_mismatch"),
    }
    *confirmed += 1;

    match queue
        .receive(&prepared.name, DataQueueSelector::Unkeyed, prepared.wait_one_sec)
        .await
        .map_err(|_| "receive_failed")?
    {
        DataQueueRead::Entry(entry) if entry.expose_body() == PAYLOAD => {}
        _ => return Err("receive_mismatch"),
    }
    *confirmed += 1;

    match queue
        .receive(&prepared.name, DataQueueSelector::Unkeyed, prepared.wait_one_sec)
        .await
        .map_err(|_| "wait_failed")?
    {
        DataQueueRead::Empty => {}
        DataQueueRead::Entry(_) => return Err("wait_not_empty"),
    }
    *confirmed += 1;

    match queue.delete(&prepared.name).await {
        DataQueueMutationOutcome::Acknowledged => {}
        DataQueueMutationOutcome::Refused(_) => return Err("delete_refused"),
        DataQueueMutationOutcome::NotSent(_) => return Err("delete_not_sent"),
        DataQueueMutationOutcome::Unknown(_) => return Err("delete_unknown"),
    }
    *confirmed += 1;

    match queue.attributes(&prepared.name).await {
        Err(error)
            if error.delivery() == Delivery::ReplyReceived
                && error.kind()
                    == (DataQueueFailureKind::HostRefused {
                        return_code: 0xf001,
                        reason: DataQueueRefusal::QueueNotFound,
                    }) => {}
        _ => return Err("absence_unconfirmed"),
    }
    *confirmed += 1;

    queue.close().await.map_err(|_| "local_close")?;
    *confirmed += 1;
    Ok(())
}

fn self_check() -> ExitCode {
    if Prepared::new(37, Duration::from_secs(10)).is_err() {
        return ExitCode::from(2);
    }
    let out = json!({
        "version": 1,
        "scenario": "data_queue_lifecycle",
        "ok": true,
        "network": false,
        "steps": STEPS.len(),
    });
    if serde_json::to_writer(io::stdout().lock(), &out).is_err()
        || io::stdout().lock().flush().is_err()
    {
        return ExitCode::from(2);
    }
    ExitCode::SUCCESS
}

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    if let Some(arg) = args.next() {
        if arg == "--self-check" && args.next().is_none() {
            return self_check();
        }
        return ExitCode::from(2);
    }

    let Ok(input) = support::read_input(io::stdin().lock()) else {
        return ExitCode::from(2);
    };
    let Ok(admitted) = admit(&input) else {
        let _ = support::publish(io::stdout().lock(), support::INVALID);
        return ExitCode::from(2);
    };
    drop(input);

    let Ok(client) = Client::prepare(admitted.config) else {
        let (doc, code) = receipt(0, Some("unavailable"));
        let Ok(bytes) = support::encode(&doc, admitted.output) else {
            return ExitCode::from(2);
        };
        let _ = support::publish(io::stdout().lock(), &bytes);
        return ExitCode::from(code);
    };
    let Ok(rt) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        let (doc, code) = receipt(0, Some("unavailable"));
        let Ok(bytes) = support::encode(&doc, admitted.output) else {
            return ExitCode::from(2);
        };
        let _ = support::publish(io::stdout().lock(), &bytes);
        return ExitCode::from(code);
    };

    let mut confirmed = 0usize;
    let failure = rt
        .block_on(run_suite(
            client,
            admitted.credentials,
            admitted.factor,
            admitted.prepared,
            &mut confirmed,
        ))
        .err();
    let (doc, code) = receipt(confirmed, failure);
    let Ok(bytes) = support::encode(&doc, admitted.output) else {
        return ExitCode::from(2);
    };
    if support::publish(io::stdout().lock(), &bytes).is_err() {
        return ExitCode::from(2);
    }
    ExitCode::from(code)
}
