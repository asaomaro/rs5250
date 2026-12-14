//! Closed own-home IFS lifecycle verification probe (`T11.ifs-live-*`).
//! Exercises stat, mkdir, create/write, list, read, replace/update, rename, read renamed,
//! delete, rmdir, absent-after-delete, and close strictly under `/home/<profile>/ts5250_ifs_live`.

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
        Client, ClientConfig, IfsClient, IfsFileCleanup, IfsMutationOutcome, IfsOptions,
        IfsReadEnd, IfsWriteEnd, IfsWriteOpen,
    },
    handshake::Service,
    ifs::{
        IfsListOptions, IfsNotFound, IfsObjectKind, IfsPath, IfsReadOptions, IfsStat,
        IfsTextOptions, IfsWriteMode, IfsWriteOptions,
    },
};
use zeroize::Zeroizing;

#[allow(dead_code)]
mod support;
use support::{Configuration, Sensitive, Unsigned, names};

const WORKDIR_NAME: &str = "ts5250_ifs_live";
const FILE_A: &str = "sample.txt";
const FILE_B: &str = "renamed.txt";
const BODY_V1: &str = "RS5250-IFS-V1";
const BODY_V2: &str = "RS5250-IFS-V2-UPD";
const TEXT_CCSID: u16 = 1208;
const RECEIPT_CAP: usize = 1024;

const STEPS: [&str; 12] = [
    "file_open",
    "home_stat",
    "mkdir",
    "write_file",
    "list_dir",
    "read_file",
    "update_file",
    "rename_file",
    "read_renamed",
    "delete_file",
    "rmdir",
    "file_closed",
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
    Lifecycle => "ifs_lifecycle"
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
    home: IfsPath,
    workdir: IfsPath,
    file_a: IfsPath,
    file_b: IfsPath,
    open: IfsOptions,
    list: IfsListOptions,
    read_text: IfsTextOptions,
}

impl Prepared {
    fn new(profile: &str, timeout: Duration) -> Result<Self, ()> {
        let home_str = Zeroizing::new(format!("/home/{profile}"));
        let work_str = Zeroizing::new(format!("/home/{profile}/{WORKDIR_NAME}"));
        let a_str = Zeroizing::new(format!("/home/{profile}/{WORKDIR_NAME}/{FILE_A}"));
        let b_str = Zeroizing::new(format!("/home/{profile}/{WORKDIR_NAME}/{FILE_B}"));
        let read_limits = IfsReadOptions::default()
            .with_limits(4096, 4096, 4, 65536)
            .map_err(|_| ())?;
        Ok(Self {
            home: IfsPath::new(&home_str).map_err(|_| ())?,
            workdir: IfsPath::new(&work_str).map_err(|_| ())?,
            file_a: IfsPath::new(&a_str).map_err(|_| ())?,
            file_b: IfsPath::new(&b_str).map_err(|_| ())?,
            open: IfsOptions::default().with_timeout(timeout).map_err(|_| ())?,
            list: IfsListOptions::new(32, 4, 65536).map_err(|_| ())?,
            read_text: IfsTextOptions::default()
                .with_read_limits(read_limits)
                .map_err(|_| ())?
                .with_ccsid(TEXT_CCSID)
                .with_output_limit(4096)
                .map_err(|_| ())?,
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
    let profile = Zeroizing::new(String::from_utf16(&request.user.0).map_err(|_| ())?);
    let config = request.config.admit()?;
    let (credentials, factor) =
        support::admit_credentials(request.user, request.password, request.factor)?;
    let prepared = Prepared::new(&profile, Duration::from_millis(u64::from(request.timeout_ms)))?;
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
            "scenario": "ifs_lifecycle",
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
        .connect(Service::File, credentials, factor)
        .await
        .map_err(|_| "unavailable")?;
    let mut file = IfsClient::open(connection, prepared.open)
        .await
        .map_err(|_| "unavailable")?;
    *confirmed += 1;

    match file.stat(&prepared.home).await {
        Ok(IfsStat::Present(entry))
            if entry.kind == IfsObjectKind::Directory && entry.symbolic_link == Some(false) => {}
        _ => return Err("home_unavailable"),
    }
    *confirmed += 1;

    match file.create_directory(&prepared.workdir).await {
        IfsMutationOutcome::Acknowledged => {}
        IfsMutationOutcome::Refused(_) => return Err("mkdir_refused"),
        IfsMutationOutcome::NotSent(_) => return Err("mkdir_not_sent"),
        IfsMutationOutcome::Unknown(_) => return Err("mkdir_unknown"),
    }
    *confirmed += 1;

    let created = file
        .write_text_file(
            &prepared.file_a,
            BODY_V1,
            TEXT_CCSID,
            IfsWriteOptions::new(IfsWriteMode::CreateNew),
        )
        .await;
    if !matches!(created.open(), IfsWriteOpen::Acknowledged(_))
        || !matches!(created.end(), IfsWriteEnd::Complete)
        || created.acknowledged_bytes() != BODY_V1.len()
        || !matches!(created.cleanup(), IfsFileCleanup::Acknowledged)
    {
        return Err("write_failed");
    }
    *confirmed += 1;

    let mut cursor = file
        .list_directory(&prepared.workdir, prepared.list)
        .map_err(|_| "list_failed")?;
    let mut found_a = false;
    while let Some(page) = cursor.next_page().await.map_err(|_| "list_failed")? {
        for entry in &page.entries {
            if entry.name() == FILE_A {
                found_a = true;
            }
        }
    }
    if !found_a {
        return Err("list_missing");
    }
    *confirmed += 1;

    let read1 = file.read_text_file(&prepared.file_a, prepared.read_text).await;
    if !matches!(read1.file().end(), IfsReadEnd::Eof)
        || !matches!(read1.file().cleanup(), IfsFileCleanup::Acknowledged)
        || !matches!(read1.text(), Ok(text) if text.expose() == BODY_V1)
    {
        return Err("read_mismatch");
    }
    *confirmed += 1;

    let updated = file
        .write_text_file(
            &prepared.file_a,
            BODY_V2,
            TEXT_CCSID,
            IfsWriteOptions::new(IfsWriteMode::ReplaceExisting),
        )
        .await;
    if !matches!(updated.open(), IfsWriteOpen::Acknowledged(_))
        || !matches!(updated.end(), IfsWriteEnd::Complete)
        || updated.acknowledged_bytes() != BODY_V2.len()
        || !matches!(updated.cleanup(), IfsFileCleanup::Acknowledged)
    {
        return Err("update_failed");
    }
    *confirmed += 1;

    match file.rename(&prepared.file_a, &prepared.file_b).await {
        IfsMutationOutcome::Acknowledged => {}
        IfsMutationOutcome::Refused(_) => return Err("rename_refused"),
        IfsMutationOutcome::NotSent(_) => return Err("rename_not_sent"),
        IfsMutationOutcome::Unknown(_) => return Err("rename_unknown"),
    }
    *confirmed += 1;

    let read2 = file.read_text_file(&prepared.file_b, prepared.read_text).await;
    if !matches!(read2.file().end(), IfsReadEnd::Eof)
        || !matches!(read2.file().cleanup(), IfsFileCleanup::Acknowledged)
        || !matches!(read2.text(), Ok(text) if text.expose() == BODY_V2)
        || !matches!(
            file.stat(&prepared.file_a).await,
            Ok(IfsStat::Missing(IfsNotFound::Entry))
        )
    {
        return Err("renamed_mismatch");
    }
    *confirmed += 1;

    match file.delete_file(&prepared.file_b).await {
        IfsMutationOutcome::Acknowledged => {}
        IfsMutationOutcome::Refused(_) => return Err("delete_refused"),
        IfsMutationOutcome::NotSent(_) => return Err("delete_not_sent"),
        IfsMutationOutcome::Unknown(_) => return Err("delete_unknown"),
    }
    *confirmed += 1;

    match file.remove_directory(&prepared.workdir).await {
        IfsMutationOutcome::Acknowledged => {}
        IfsMutationOutcome::Refused(_) => return Err("rmdir_refused"),
        IfsMutationOutcome::NotSent(_) => return Err("rmdir_not_sent"),
        IfsMutationOutcome::Unknown(_) => return Err("rmdir_unknown"),
    }
    if !matches!(
        file.stat(&prepared.workdir).await,
        Ok(IfsStat::Missing(IfsNotFound::Entry))
    ) {
        return Err("rmdir_unconfirmed");
    }
    *confirmed += 1;

    file.close().await.map_err(|_| "local_close")?;
    *confirmed += 1;
    Ok(())
}

fn self_check() -> ExitCode {
    if Prepared::new("VERIFYUSER", Duration::from_secs(10)).is_err() {
        return ExitCode::from(2);
    }
    let out = json!({
        "version": 1,
        "scenario": "ifs_lifecycle",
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
