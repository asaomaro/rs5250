//! Closed own-library DDM member open/write/close lifecycle verification probe (`T11.ddm-live-*`).
//! Creates a temporary PF `TS5250DM` (RCDLEN 20) in the authenticated user's own library
//! (`<USER>1` or `<USER>`), opens its member via DDM, writes single + batched records, closes
//! member & DDM session, deletes the temporary PF, confirms absence, and closes CommandClient.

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
    client::{Client, ClientConfig, CommandClient, CommandOptions, DdmOptions, ReplyDisposition},
    ddm::{DdmColumn, DdmFieldType, DdmFieldValue, DdmMemberName, DdmOpenOptions, DdmRecordLayout},
    handshake::Service,
    program::{names::ObjectName, wire::MessageOption},
};
use zeroize::Zeroizing;

#[allow(dead_code)]
mod support;
use support::{Configuration, Sensitive, Unsigned, names};

const FILE_NAME: &str = "TS5250DM";
const RECORD_BYTES: u16 = 20;
const RECEIPT_CAP: usize = 1024;

const STEPS: [&str; 12] = [
    "command_open",
    "own_library",
    "pf_created",
    "ddm_authenticated",
    "member_opened",
    "write_one",
    "write_many",
    "member_closed",
    "ddm_closed",
    "pf_deleted",
    "pf_absent",
    "command_closed",
];

names!(Field {
    Version => "version",
    Config => "config",
    Scenario => "scenario",
    User => "user",
    Password => "password",
    Factor => "factor",
    Timeout => "operation_timeout_ms",
    Ccsid => "ddm_ccsid"
});
names!(Scenario {
    Lifecycle => "ddm_lifecycle"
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
    profile_upper: Zeroizing<String>,
    ccsid: u16,
    command_options: CommandOptions,
    ddm_options: DdmOptions,
    layout: DdmRecordLayout,
}

impl Prepared {
    fn new(profile: &str, ccsid: u16, timeout: Duration) -> Result<Self, ()> {
        let profile_upper = Zeroizing::new(profile.to_ascii_uppercase());
        if profile_upper.is_empty() || profile_upper.len() > 10 {
            return Err(());
        }
        let command_options = CommandOptions::default().with_timeout(timeout).map_err(|_| ())?;
        let ddm_options = DdmOptions::new(u32::from(ccsid))
            .and_then(|o| o.with_timeout(timeout))
            .map_err(|_| ())?;
        let format = ObjectName::new(FILE_NAME).map_err(|_| ())?;
        let layout = DdmRecordLayout::new(
            format,
            &[DdmColumn {
                field_type: DdmFieldType::Character {
                    bytes: RECORD_BYTES,
                    ccsid: u32::from(ccsid),
                },
                nullable: true,
            }],
        )
        .map_err(|_| ())?;
        // Verify record encoding before any network I/O.
        let _ = layout
            .encode(&[DdmFieldValue::Text("RS5250-DDM-CHECK")])
            .map_err(|_| ())?;
        Ok(Self {
            profile_upper,
            ccsid,
            command_options,
            ddm_options,
            layout,
        })
    }
}

struct Admitted {
    config: ClientConfig,
    cmd_credentials: Credentials,
    cmd_factor: Option<AdditionalFactor>,
    ddm_credentials: Credentials,
    ddm_factor: Option<AdditionalFactor>,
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
    let (ddm_credentials, ddm_factor) =
        support::admit_credentials(request.user, request.password, request.factor)?;
    let prepared = Prepared::new(
        &profile,
        request.ccsid,
        Duration::from_millis(u64::from(request.timeout_ms)),
    )?;
    let output = support::reserve_output(RECEIPT_CAP)?;
    Ok(Admitted {
        config,
        cmd_credentials,
        cmd_factor,
        ddm_credentials,
        ddm_factor,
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
            "scenario": "ddm_lifecycle",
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
    ddm_credentials: Credentials,
    ddm_factor: Option<AdditionalFactor>,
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

    // Resolve user's own library: PUB400 uses `<USER>1`, fallback to `<USER>`.
    let mut selected_lib: Option<Zeroizing<String>> = None;
    let cand1 = Zeroizing::new(format!("{}1", prepared.profile_upper.as_str()));
    if cand1.len() <= 10 {
        let chk = Zeroizing::new(format!("QSYS/CHKOBJ OBJ({}) OBJTYPE(*LIB)", cand1.as_str()));
        if run_cl(&mut command, chk.as_str()).await.unwrap_or(false) {
            selected_lib = Some(cand1);
        }
    }
    if selected_lib.is_none() {
        let cand2 = prepared.profile_upper.clone();
        let chk = Zeroizing::new(format!("QSYS/CHKOBJ OBJ({}) OBJTYPE(*LIB)", cand2.as_str()));
        if run_cl(&mut command, chk.as_str()).await.unwrap_or(false) {
            selected_lib = Some(cand2);
        }
    }
    let own_lib = selected_lib.ok_or("own_library_missing")?;
    let lib_obj = ObjectName::new(own_lib.as_str()).map_err(|_| "own_library_invalid")?;
    *confirmed += 1;

    let dlt = Zeroizing::new(format!("QSYS/DLTF FILE({}/{})", own_lib.as_str(), FILE_NAME));
    let _ = run_cl(&mut command, dlt.as_str()).await;

    // Create temporary externally-described PF in user's own library.
    let crt = Zeroizing::new(format!(
        "QSYS/RUNSQL SQL('CREATE TABLE {}/{} (TAG CHAR({}) CCSID {})') COMMIT(*NONE)",
        own_lib.as_str(),
        FILE_NAME,
        RECORD_BYTES,
        prepared.ccsid
    ));
    if !run_cl(&mut command, crt.as_str()).await.map_err(|_| "pf_create_failed")? {
        return Err("pf_create_refused");
    }
    *confirmed += 1;

    let ddm_result: Result<(), &'static str> = async {
        let mut ddm = client
            .connect_ddm(prepared.ddm_options, ddm_credentials, ddm_factor)
            .await
            .map_err(|_| "ddm_unavailable")?;
        *confirmed += 1;

        let member_name = DdmMemberName::new(
            lib_obj,
            ObjectName::new(FILE_NAME).map_err(|_| "member_open_failed")?,
            ObjectName::new(FILE_NAME).map_err(|_| "member_open_failed")?,
        );
        let mut member = ddm
            .open_member(&member_name, &prepared.layout, DdmOpenOptions::default())
            .await
            .map_err(|_| "member_open_failed")?;
        if member.metadata().record_bytes() != RECORD_BYTES {
            let _ = member.close().await;
            return Err("member_metadata_mismatch");
        }
        *confirmed += 1;

        let row1 = prepared
            .layout
            .encode(&[DdmFieldValue::Text("RS5250-DDM-ROW1")])
            .map_err(|_| "write_one_failed")?;
        let rep1 = member.write_one(&row1).await;
        if rep1.confirmed_rows() != 1
            || rep1.failure().is_some()
            || rep1.uncertain_range().is_some()
        {
            let _ = member.close().await;
            return Err("write_one_failed");
        }
        *confirmed += 1;

        let row2 = prepared
            .layout
            .encode(&[DdmFieldValue::Text("RS5250-DDM-ROW2")])
            .map_err(|_| "write_many_failed")?;
        let row3 = prepared
            .layout
            .encode(&[DdmFieldValue::Text("RS5250-DDM-ROW3")])
            .map_err(|_| "write_many_failed")?;
        let rep2 = member.write_many(&[row2, row3]).await;
        if rep2.confirmed_rows() != 2
            || rep2.failure().is_some()
            || rep2.uncertain_range().is_some()
        {
            let _ = member.close().await;
            return Err("write_many_failed");
        }
        *confirmed += 1;

        member.close().await.map_err(|_| "member_close_failed")?;
        *confirmed += 1;

        ddm.close().await.map_err(|_| "ddm_close_failed")?;
        *confirmed += 1;
        Ok(())
    }
    .await;
    if let Err(err) = ddm_result {
        let _ = run_cl(&mut command, dlt.as_str()).await;
        let _ = command.close().await;
        return Err(err);
    }

    if !run_cl(&mut command, dlt.as_str()).await.map_err(|_| "pf_delete_failed")? {
        return Err("pf_delete_refused");
    }
    *confirmed += 1;

    let chk_absent = Zeroizing::new(format!(
        "QSYS/CHKOBJ OBJ({}/{}) OBJTYPE(*FILE)",
        own_lib.as_str(),
        FILE_NAME
    ));
    if run_cl(&mut command, chk_absent.as_str())
        .await
        .map_err(|_| "pf_absence_unconfirmed")?
    {
        return Err("pf_still_present");
    }
    *confirmed += 1;

    command.close().await.map_err(|_| "command_close_failed")?;
    *confirmed += 1;
    Ok(())
}

fn self_check() -> ExitCode {
    if Prepared::new("VERIFYUSER", 37, Duration::from_secs(10)).is_err() {
        return ExitCode::from(2);
    }
    let out = json!({
        "version": 1,
        "scenario": "ddm_lifecycle",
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
            admitted.ddm_credentials,
            admitted.ddm_factor,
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
