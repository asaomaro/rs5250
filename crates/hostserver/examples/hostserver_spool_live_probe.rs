//! Closed own-job Spool lifecycle verification probe (`T11.spool-live-*`).
//! Generates a dedicated dummy SCS spool (`QPRTLIBL` with `USRDTA('RS5250SP')`) in the
//! current job, lists/locates it, retrieves attributes & waiting-message status, reads and
//! decodes SCS body, deletes ONLY that spool, confirms absence, and closes cleanly.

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
use ts5250_hostserver::{
    auth::{AdditionalFactor, Credentials},
    client::{
        Client, ClientConfig, CommandClient, CommandOptions, ListCleanup, ListCompletion,
        PrintClient, PrintFailureKind, PrintOptions, ReplyDisposition, SpoolCleanup,
        SpoolMutationOutcome, SpoolTransferEnd,
    },
    handshake::Service,
    lists::ListOptions,
    program::{names::ObjectName, wire::MessageOption},
    spool::{SpoolQuery, SpoolReadOptions, SpoolText},
};
use ts5250_scs::model::ScsLimits;
use zeroize::Zeroizing;

#[allow(dead_code)]
mod support;
use support::{Configuration, Sensitive, Unsigned, names};

const USER_DATA_TAG: &str = "RS5250SP";
const SPOOL_FILE_NAME: &str = "QPRTLIBL";
const BODY_LIMIT: usize = 64 * 1024;
const RECEIPT_CAP: usize = 1024;

const STEPS: [&str; 13] = [
    "command_open",
    "spool_created",
    "spool_listed",
    "command_closed",
    "print_open",
    "scs_attributes",
    "waiting_message_checked",
    "eof",
    "spool_closed",
    "scs_decoded",
    "spool_deleted",
    "spool_absent",
    "print_closed",
];

names!(Field {
    Version => "version",
    Config => "config",
    Scenario => "scenario",
    User => "user",
    Password => "password",
    Factor => "factor",
    Timeout => "operation_timeout_ms"
});
names!(Scenario {
    Lifecycle => "spool_lifecycle"
});

struct Request {
    config: Configuration,
    user: Sensitive<u16>,
    password: Sensitive<u16>,
    factor: Option<Sensitive<u16>>,
    timeout_ms: u32,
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
                let (mut factor, mut timeout) = (None, None);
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
                    }
                }
                let _ = (support::required(version)?, support::required(scenario)?);
                let timeout_ms = support::required(timeout)?.0;
                if !(1000..=300_000).contains(&timeout_ms) {
                    return Err(de::Error::custom("timeout"));
                }
                Ok(Request {
                    config: support::required(config)?,
                    user: support::required(user)?,
                    password: support::required(password)?,
                    factor,
                    timeout_ms,
                })
            }
        }
        d.deserialize_map(V)
    }
}

struct Prepared {
    profile: ObjectName,
    command_options: CommandOptions,
    list_options: ListOptions,
    print_options: PrintOptions,
    read_options: SpoolReadOptions,
    query_tag: SpoolText,
}

impl Prepared {
    fn new(profile: &str, timeout: Duration) -> Result<Self, ()> {
        let profile_upper = Zeroizing::new(profile.to_ascii_uppercase());
        let profile = ObjectName::new(profile_upper.as_str()).map_err(|_| ())?;
        let command_options = CommandOptions::default().with_timeout(timeout).map_err(|_| ())?;
        let list_options = ListOptions::new(32, 4).map_err(|_| ())?;
        let print_options = PrintOptions::default().with_timeout(timeout).map_err(|_| ())?;
        let read_options = SpoolReadOptions::new(BODY_LIMIT, 4096, 32)
            .and_then(|o| o.with_wire_bytes(2 * BODY_LIMIT))
            .map_err(|_| ())?;
        let query_tag = SpoolText::new(USER_DATA_TAG).map_err(|_| ())?;
        Ok(Self {
            profile,
            command_options,
            list_options,
            print_options,
            read_options,
            query_tag,
        })
    }
}

struct Admitted {
    config: ClientConfig,
    cmd_credentials: Credentials,
    cmd_factor: Option<AdditionalFactor>,
    print_credentials: Credentials,
    print_factor: Option<AdditionalFactor>,
    prepared: Prepared,
    output: Vec<u8>,
}

fn admit(bytes: &[u8]) -> Result<Admitted, ()> {
    if bytes.len() > support::INPUT_LIMIT {
        return Err(());
    }
    let request: Request = serde_json::from_slice(bytes).map_err(|_| ())?;
    let profile = Zeroizing::new(String::from_utf16(&request.user.0).map_err(|_| ())?);
    let config = request.config.admit()?;
    let (cmd_credentials, cmd_factor) = support::admit_credentials_from_units(
        &request.user.0,
        &request.password.0,
        request.factor.as_ref().map(|f| f.0.as_slice()),
    )?;
    let (print_credentials, print_factor) =
        support::admit_credentials(request.user, request.password, request.factor)?;
    let prepared = Prepared::new(&profile, Duration::from_millis(u64::from(request.timeout_ms)))?;
    let output = support::reserve_output(RECEIPT_CAP)?;
    Ok(Admitted {
        config,
        cmd_credentials,
        cmd_factor,
        print_credentials,
        print_factor,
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
            "scenario": "spool_lifecycle",
            "ok": ok,
            "steps": &STEPS[..confirmed],
            "failure": error,
        }),
        u8::from(!ok),
    )
}

async fn run_cl(command: &mut CommandClient, text: &str) -> Result<bool, &'static str> {
    let reply = command
        .run_command(text.into(), MessageOption::All)
        .await
        .map_err(|_| "command_failed")?;
    if reply.disposition() != ReplyDisposition::Ready {
        return Err("command_not_ready");
    }
    Ok(reply.reply().return_code() == 0)
}

async fn run_suite(
    client: Client,
    cmd_credentials: Credentials,
    cmd_factor: Option<AdditionalFactor>,
    print_credentials: Credentials,
    print_factor: Option<AdditionalFactor>,
    prepared: Prepared,
    confirmed: &mut usize,
) -> Result<(), &'static str> {
    let cmd_conn = client
        .connect(Service::Command, cmd_credentials, cmd_factor)
        .await
        .map_err(|_| "unavailable")?;
    let mut command = CommandClient::open(cmd_conn, prepared.command_options)
        .await
        .map_err(|_| "unavailable")?;
    *confirmed += 1;

    let ovr = format!(
        "QSYS/OVRPRTF FILE({}) USRDTA('{}') OVRSCOPE(*JOB)",
        SPOOL_FILE_NAME, USER_DATA_TAG
    );
    if !run_cl(&mut command, &ovr)
        .await
        .map_err(|_| "spool_create_failed")?
        || !run_cl(&mut command, "QSYS/DSPLIBL OUTPUT(*PRINT)")
            .await
            .map_err(|_| "spool_create_failed")?
    {
        return Err("spool_create_refused");
    }
    *confirmed += 1;

    let query = SpoolQuery {
        user_data: Some(prepared.query_tag),
        ..SpoolQuery::default()
    };
    let list = command
        .list_spooled_files(query, prepared.list_options)
        .await;
    if !matches!(list.cleanup, ListCleanup::Acknowledged)
        || !matches!(
            list.completion,
            ListCompletion::Complete | ListCompletion::MaxEntries { .. }
        )
    {
        return Err("spool_list_failed");
    }
    let identity = list
        .entries
        .into_iter()
        .filter(|e| {
            e.id.job_user().expose() == prepared.profile.expose()
                && e.id.file().expose() == SPOOL_FILE_NAME
                && e.user_data.expose() == USER_DATA_TAG
        })
        .map(|e| e.id)
        .next_back()
        .ok_or("spool_not_found")?;
    *confirmed += 1;

    command.close().await.map_err(|_| "command_close_failed")?;
    *confirmed += 1;

    let print_conn = client
        .connect(Service::Print, print_credentials, print_factor)
        .await
        .map_err(|_| "print_unavailable")?;
    let mut print = PrintClient::open(print_conn, prepared.print_options)
        .await
        .map_err(|_| "print_unavailable")?;
    *confirmed += 1;

    let attrs = print
        .retrieve_spool_attributes(&identity)
        .await
        .map_err(|_| "attributes_failed")?;
    if attrs.format() != Some("*SCS")
        || attrs.job_ccsid().is_none()
        || attrs.available_bytes().is_none()
    {
        let _ = print.delete_spooled_file(&identity).await;
        return Err("scs_unavailable");
    }
    *confirmed += 1;

    match print.retrieve_waiting_message(&identity).await {
        Ok(None) => {}
        Ok(Some(_)) => {
            let _ = print.delete_spooled_file(&identity).await;
            return Err("unexpected_waiting_message");
        }
        Err(_) => {
            let _ = print.delete_spooled_file(&identity).await;
            return Err("waiting_message_failed");
        }
    }
    *confirmed += 1;

    let read = print
        .read_spooled_file(&identity, prepared.read_options)
        .await;
    if !matches!(read.end(), SpoolTransferEnd::Eof) || read.body().is_empty() {
        let _ = print.delete_spooled_file(&identity).await;
        return Err("read_failed");
    }
    *confirmed += 1;

    if !matches!(read.cleanup(), SpoolCleanup::Acknowledged) {
        let _ = print.delete_spooled_file(&identity).await;
        return Err("spool_close_failed");
    }
    *confirmed += 1;

    let limits = ScsLimits {
        max_input_bytes: BODY_LIMIT,
        ..ScsLimits::default()
    };
    let decoded = match read.decode_scs(None, limits) {
        Ok(d) if !d.truncated_tail && !d.pages.is_empty() => d,
        _ => {
            let _ = print.delete_spooled_file(&identity).await;
            return Err("scs_decode_failed");
        }
    };
    let _ = decoded;
    *confirmed += 1;

    match print.delete_spooled_file(&identity).await {
        SpoolMutationOutcome::Acknowledged => {}
        SpoolMutationOutcome::Refused(_) => return Err("delete_refused"),
        SpoolMutationOutcome::NotSent(_) => return Err("delete_not_sent"),
        SpoolMutationOutcome::Unknown(_) => return Err("delete_unknown"),
    }
    *confirmed += 1;

    match print.retrieve_spool_attributes(&identity).await {
        Err(err) if matches!(err.kind(), PrintFailureKind::HostRefused { .. }) => {}
        _ => return Err("absence_unconfirmed"),
    }
    *confirmed += 1;

    print.close().await.map_err(|_| "print_close_failed")?;
    *confirmed += 1;
    Ok(())
}

fn self_check() -> ExitCode {
    if Prepared::new("VERIFYUSER", Duration::from_secs(10)).is_err() {
        return ExitCode::from(2);
    }
    let out = json!({
        "version": 1,
        "scenario": "spool_lifecycle",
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
            admitted.cmd_credentials,
            admitted.cmd_factor,
            admitted.print_credentials,
            admitted.print_factor,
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
