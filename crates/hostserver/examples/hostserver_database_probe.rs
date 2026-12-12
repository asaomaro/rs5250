//! A closed native verification entry point. Input and output are admitted before runtime creation.
use serde::{
    Deserialize, Deserializer,
    de::{self, MapAccess, Visitor},
};
use serde_json::{Value, json};
use std::{
    fmt,
    io::{self, Read, Write},
    process::ExitCode,
    time::Duration,
};
use ts5250_hostserver::{
    auth::{AdditionalFactor, Credentials},
    client::{
        Client, ClientConfig,
        database::{Database, DatabaseFailure, DatabaseFailureCause, DatabaseOptions, Deadline},
    },
    database::{attributes::CommitmentControl, limits::DatabaseLimits},
    handshake::Service,
};

#[path = "hostserver_database_probe/cancel.rs"]
mod cancel;
#[path = "hostserver_database_probe/lob.rs"]
mod lob;
#[path = "hostserver_database_probe/plan.rs"]
mod plan;
#[path = "hostserver_database_probe/read_only.rs"]
mod read_only;
mod support;
#[path = "hostserver_database_probe/transaction.rs"]
mod transaction;
#[path = "hostserver_database_probe/workflow.rs"]
mod workflow;
use support::{Configuration, Sensitive, Unsigned, names};

names!(Field {
    Version=>"version", Config=>"config", Scenario=>"scenario", User=>"user",
    Password=>"password", Factor=>"factor", ControlFactor=>"control_factor", Timeout=>"operation_timeout_ms"
});
names!(Scenario {
    ReadOnly=>"read_only", Lob=>"lob", Transaction=>"transaction", Cancel=>"cancel",
    Workflow=>"workflow", Plan=>"plan"
});

impl Scenario {
    const ALL: [Self; 6] = [
        Self::ReadOnly,
        Self::Lob,
        Self::Transaction,
        Self::Cancel,
        Self::Workflow,
        Self::Plan,
    ];

    const fn name(self) -> &'static str {
        match self {
            Self::ReadOnly => "read_only",
            Self::Lob => "lob",
            Self::Transaction => "transaction",
            Self::Cancel => "cancel",
            Self::Workflow => "workflow",
            Self::Plan => "plan",
        }
    }
}

const IO_ERROR: &[u8] = b"hostserver_database_probe: local I/O failure\n";
const ARG_ERROR: &[u8] = b"hostserver_database_probe: invalid arguments\n";
const MAX_TIMEOUT_MS: u32 = 30_000;
const DEFAULT_CCSID: u16 = 1208;

struct Request {
    scenario: Scenario,
    config: Configuration,
    user: Sensitive<u16>,
    password: Sensitive<u16>,
    factor: Option<Sensitive<u16>>,
    control_factor: Option<Sensitive<u16>>,
    timeout_ms: u32,
}

impl<'de> Deserialize<'de> for Request {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct RequestVisitor;
        impl<'de> Visitor<'de> for RequestVisitor {
            type Value = Request;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a closed native SQL verification request")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Request, A::Error> {
                let (
                    mut version,
                    mut scenario,
                    mut config,
                    mut user,
                    mut password,
                    mut factor,
                    mut control_factor,
                    mut timeout,
                ) = (None, None, None, None, None, None, None, None);
                let mut seen = 0;
                while let Some(field) = map.next_key::<Field>()? {
                    support::mark_seen(&mut seen, field as u32)?;
                    match field {
                        Field::Version => version = Some(map.next_value::<Unsigned<u8>>()?.0),
                        Field::Scenario => scenario = Some(map.next_value::<Scenario>()?),
                        Field::Config => config = Some(map.next_value()?),
                        Field::User => user = Some(map.next_value()?),
                        Field::Password => password = Some(map.next_value()?),
                        Field::Factor => factor = Some(map.next_value()?),
                        Field::ControlFactor => control_factor = Some(map.next_value()?),
                        Field::Timeout => timeout = Some(map.next_value::<Unsigned<u32>>()?.0),
                    }
                }
                if support::required(version)? != 1 {
                    return Err(de::Error::custom("unsupported version"));
                }
                let timeout_ms = support::required(timeout)?;
                if !(1..=MAX_TIMEOUT_MS).contains(&timeout_ms) {
                    return Err(de::Error::custom("operation timeout bound"));
                }
                Ok(Request {
                    scenario: support::required(scenario)?,
                    config: support::required(config)?,
                    user: support::required(user)?,
                    password: support::required(password)?,
                    factor,
                    control_factor,
                    timeout_ms,
                })
            }
        }
        deserializer.deserialize_map(RequestVisitor)
    }
}

#[allow(
    clippy::large_enum_variant,
    reason = "hold the bounded fixture inline until its scenario runs"
)]
enum PreparedScenario {
    ReadOnly(read_only::Fixtures),
    Lob(lob::Fixtures),
    Transaction(transaction::Fixtures),
    Cancel(cancel::Fixtures, (Credentials, Option<AdditionalFactor>)),
    Workflow(workflow::Fixtures),
    Plan(plan::Fixtures),
}

impl PreparedScenario {
    fn new(
        scenario: Scenario,
        control: Option<(Credentials, Option<AdditionalFactor>)>,
    ) -> Result<Self, ()> {
        match scenario {
            Scenario::ReadOnly => read_only::Fixtures::new().map(Self::ReadOnly),
            Scenario::Lob => lob::Fixtures::new().map(Self::Lob),
            Scenario::Transaction => transaction::Fixtures::new().map(Self::Transaction),
            Scenario::Cancel => Ok(Self::Cancel(cancel::Fixtures::new()?, control.ok_or(())?)),
            Scenario::Workflow => workflow::Fixtures::new().map(Self::Workflow),
            Scenario::Plan => plan::Fixtures::new().map(Self::Plan),
        }
    }

    fn kind(&self) -> Scenario {
        match self {
            Self::ReadOnly(_) => Scenario::ReadOnly,
            Self::Lob(_) => Scenario::Lob,
            Self::Transaction(_) => Scenario::Transaction,
            Self::Cancel(..) => Scenario::Cancel,
            Self::Workflow(_) => Scenario::Workflow,
            Self::Plan(_) => Scenario::Plan,
        }
    }
}

struct Admitted {
    scenario: PreparedScenario,
    config: ClientConfig,
    credentials: Credentials,
    factor: Option<AdditionalFactor>,
    options: DatabaseOptions,
    timeout: Duration,
    output: Vec<u8>,
}

/// Complete the native policy, credentials and output reservations before any resolver is available.
fn admit(bytes: &[u8]) -> Result<Admitted, ()> {
    if bytes.len() > support::INPUT_LIMIT {
        return Err(());
    }
    let request: Request = serde_json::from_slice(bytes).map_err(|_| ())?;
    let config = request.config.admit()?;
    let control = if matches!(request.scenario, Scenario::Cancel) {
        Some(support::admit_credentials_from_units(
            &request.user.0,
            &request.password.0,
            request
                .control_factor
                .as_ref()
                .map(|factor| factor.0.as_slice()),
        )?)
    } else {
        if request.control_factor.is_some() {
            return Err(());
        }
        None
    };
    let (credentials, factor) =
        support::admit_credentials(request.user, request.password, request.factor)?;
    let options = verification_options()?;
    let options = match request.scenario {
        Scenario::Lob => options
            .with_lob_threshold(lob::LOCATOR_THRESHOLD)
            .map_err(|_| ())?,
        Scenario::Transaction => options.with_transaction(false, CommitmentControl::ReadCommitted),
        _ => options,
    };
    let scenario = PreparedScenario::new(request.scenario, control)?;
    let maximum = maximum_receipt(request.scenario);
    let output = support::reserve_output(support::count(&maximum)?)?;
    Ok(Admitted {
        scenario,
        config,
        credentials,
        factor,
        options,
        timeout: Duration::from_millis(u64::from(request.timeout_ms)),
        output,
    })
}

fn verification_options() -> Result<DatabaseOptions, ()> {
    DatabaseOptions::new(
        DEFAULT_CCSID,
        DatabaseLimits::default(),
        CommitmentControl::ReadCommitted,
    )
    .map_err(|_| ())
}

fn operation_deadline(timeout: Duration) -> Result<Deadline, Value> {
    Deadline::after(timeout)
        .map_err(|error| fixed_failure(error.kind().code(), "database_exchange"))
}

fn receipt(scenario: Scenario, ok: bool, failure: Value, completed: u8) -> Value {
    json!({"version":1,"scenario":scenario.name(),"ok":ok,"failure":failure,"sql_operations":completed})
}

fn maximum_receipt(scenario: Scenario) -> Value {
    let mut document = receipt(scenario, false, support::maximum_failure(), u8::MAX);
    match scenario {
        Scenario::Transaction => {
            document["transaction"] = transaction::Evidence::default().document()
        }
        Scenario::Cancel => document["cancel"] = cancel::Evidence::maximum(),
        Scenario::Workflow => document["workflow"] = workflow::Evidence::maximum(),
        Scenario::Plan => document["plan"] = plan::Evidence::maximum(),
        _ => {}
    }
    document
}

fn fixed_failure(error: &str, phase: &str) -> Value {
    json!({"error":error,"phase":phase})
}

/// Server-provided text and SQL evidence remain in the library owners.
fn database_failure(error: &DatabaseFailure) -> Value {
    let kind = match error.cause() {
        DatabaseFailureCause::Local(kind) => kind.code(),
        DatabaseFailureCause::Transport(kind) => support::error_kind(kind),
        DatabaseFailureCause::SqlRejected => "sql_rejected",
        DatabaseFailureCause::UnsupportedNegotiation => "unsupported_negotiation",
        DatabaseFailureCause::UnclassifiedSql => "unclassified_sql",
    };
    json!({
        "error":kind,
        "phase":support::phase_name(error.phase()),
        "delivery":support::delivery_name(error.delivery()),
        "closed":error.cleanup().local_closed(),
    })
}

async fn open(
    client: &Client,
    credentials: Credentials,
    factor: Option<AdditionalFactor>,
    options: DatabaseOptions,
    timeout: Duration,
) -> Result<Database, Value> {
    let connection = client
        .connect(Service::Database, credentials, factor)
        .await
        .map_err(support::failure)?;
    let deadline = Deadline::after(timeout)
        .map_err(|kind| json!({"error":kind.kind().code(),"phase":"database_open"}))?;
    Database::open(connection, options, deadline)
        .await
        .map_err(|error| database_failure(&error))
}

fn publish(
    writer: impl Write,
    mut diagnostic: impl Write,
    document: &Value,
    output: Vec<u8>,
    code: u8,
) -> u8 {
    match support::encode(document, output) {
        Ok(output) if support::publish(writer, &output).is_ok() => code,
        _ => {
            let _ = diagnostic.write_all(IO_ERROR);
            3
        }
    }
}

fn exchange(reader: impl Read, writer: impl Write, mut diagnostic: impl Write) -> u8 {
    let input = match support::read_input(reader) {
        Ok(input) => input,
        Err(_) => {
            let _ = diagnostic.write_all(IO_ERROR);
            return 3;
        }
    };
    let admitted = match admit(&input) {
        Ok(value) => value,
        Err(()) => {
            return if support::publish(writer, support::INVALID).is_ok() {
                2
            } else {
                let _ = diagnostic.write_all(IO_ERROR);
                3
            };
        }
    };
    drop(input);
    let Admitted {
        scenario,
        config,
        credentials,
        factor,
        options,
        timeout,
        output,
    } = admitted;
    let name = scenario.kind();
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(_) => {
            let _ = diagnostic.write_all(IO_ERROR);
            return 3;
        }
    };
    let mut completed = 0;
    let mut transaction = transaction::Evidence::default();
    let mut cancellation = cancel::Evidence::default();
    let mut wf_evidence = workflow::Evidence::default();
    let mut plan_evidence = plan::Evidence::default();
    let result = runtime.block_on(async {
        let client = Client::prepare(config).map_err(support::failure)?;
        let mut db = open(&client, credentials, factor, options, timeout).await?;
        match scenario {
            PreparedScenario::ReadOnly(fixtures) => {
                read_only::run(&mut db, fixtures, timeout, &mut completed).await?
            }
            PreparedScenario::Lob(fixtures) => {
                lob::run(&mut db, fixtures, timeout, &mut completed).await?
            }
            PreparedScenario::Transaction(fixtures) => {
                transaction::run(&mut db, fixtures, timeout, &mut completed, &mut transaction)
                    .await?
            }
            PreparedScenario::Cancel(fixtures, control) => {
                cancel::run(
                    &mut db,
                    &client,
                    control,
                    fixtures,
                    timeout,
                    &mut completed,
                    &mut cancellation,
                )
                .await?
            }
            PreparedScenario::Workflow(fixtures) => {
                workflow::run(&mut db, fixtures, timeout, &mut completed, &mut wf_evidence).await?
            }
            PreparedScenario::Plan(fixtures) => {
                plan::run(
                    &mut db,
                    fixtures,
                    timeout,
                    &mut completed,
                    &mut plan_evidence,
                )
                .await?
            }
        }
        let deadline = Deadline::after(timeout)
            .map_err(|error| fixed_failure(error.kind().code(), "close"))?;
        if let Err(error) = db.close(deadline).await {
            let already_closed_unauth = matches!(name, Scenario::Plan)
                && plan_evidence.availability == "unavailable"
                && error.cleanup().local_closed();
            if !already_closed_unauth {
                return Err(database_failure(&error));
            }
        }
        Ok::<_, Value>(())
    });
    let (ok, failure, code) = match result {
        Ok(()) => (true, Value::Null, 0),
        Err(failure) => (false, failure, 1),
    };
    let mut document = receipt(name, ok, failure, completed);
    match name {
        Scenario::Transaction => document["transaction"] = transaction.document(),
        Scenario::Cancel => document["cancel"] = cancellation.document(),
        Scenario::Workflow => document["workflow"] = wf_evidence.document(),
        Scenario::Plan => document["plan"] = plan_evidence.document(),
        _ => {}
    }
    publish(writer, diagnostic, &document, output, code)
}

/// Exercise the closed scenario vocabulary and local defaults without reading stdin.
fn self_check(writer: impl Write, mut diagnostic: impl Write) -> u8 {
    let ok = verification_options().is_ok()
        && read_only::Fixtures::new().is_ok()
        && lob::Fixtures::new().is_ok()
        && transaction::Fixtures::new().is_ok()
        && cancel::Fixtures::new().is_ok()
        && workflow::Fixtures::new().is_ok()
        && plan::Fixtures::new().is_ok();
    let document = json!({
        "version":1,"scenario":"self_check","ok":ok,"network":false,
        "scenarios":Scenario::ALL.map(Scenario::name)
    });
    match support::count(&document).and_then(support::reserve_output) {
        Ok(output) => publish(
            writer,
            diagnostic,
            &document,
            output,
            if ok { 0 } else { 1 },
        ),
        Err(()) => {
            let _ = diagnostic.write_all(IO_ERROR);
            3
        }
    }
}

fn main() -> ExitCode {
    let mut arguments = std::env::args_os().skip(1);
    let code = match (arguments.next(), arguments.next()) {
        (None, None) => exchange(io::stdin().lock(), io::stdout().lock(), io::stderr().lock()),
        (Some(arg), None) if arg == "--self-check" => {
            self_check(io::stdout().lock(), io::stderr().lock())
        }
        _ => {
            let _ = io::stderr().write_all(ARG_ERROR);
            2
        }
    };
    ExitCode::from(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> Value {
        json!({
            "version":1, "scenario":"read_only", "user":[85, 83, 69, 82],
            "password":[65, 66, 67, 49], "operation_timeout_ms":1,
            "config":{"host":[49, 50, 55, 46, 48, 46, 48, 46, 49],"security":"plaintext","ca":[]}
        })
    }

    #[test]
    fn fixed_scenarios_and_timeout_boundaries_admit_validated_native_owners() {
        for scenario in Scenario::ALL {
            for millis in [1, MAX_TIMEOUT_MS] {
                let mut input = request();
                input["scenario"] = json!(scenario.name());
                input["operation_timeout_ms"] = json!(millis);
                let admitted = admit(&serde_json::to_vec(&input).unwrap()).unwrap();
                assert_eq!(admitted.scenario.kind().name(), scenario.name());
                assert_eq!(admitted.timeout.as_millis(), u128::from(millis));
                let maximum = maximum_receipt(scenario);
                assert!(admitted.output.capacity() >= support::count(&maximum).unwrap());
                let sql_failure = json!({
                    "error":"cancel_already_requested","phase":"database_attributes",
                    "delivery":"reply_received","closed":true
                });
                let failure = receipt(scenario, false, sql_failure, 3);
                assert!(support::encode(&failure, admitted.output).is_ok());
            }
        }
    }

    #[test]
    fn bad_late_fields_and_shapes_fail_before_runtime_and_publish_only_the_fixed_error() {
        for (field, value) in [
            ("version", json!(2)),
            ("scenario", json!("raw_sql")),
            ("operation_timeout_ms", json!(0)),
            ("operation_timeout_ms", json!(MAX_TIMEOUT_MS + 1)),
            ("operation_timeout_ms", json!(1.0)),
            ("password", json!([0xd800])),
            ("factor", Value::Null),
            ("control_factor", json!([65])),
            ("sql", json!("VALUES 1")),
        ] {
            let mut input = request();
            input[field] = value;
            let bytes = serde_json::to_vec(&input).unwrap();
            assert!(admit(&bytes).is_err());
            let mut stdout = Vec::new();
            let mut stderr = Vec::new();
            assert_eq!(exchange(bytes.as_slice(), &mut stdout, &mut stderr), 2);
            assert_eq!(stdout, support::INVALID);
            assert!(stderr.is_empty());
        }
    }

    #[test]
    fn cancel_admits_separate_factor_owners_before_opening_either_connection() {
        let mut input = request();
        input["scenario"] = json!("cancel");
        input["factor"] = json!([65]);
        input["control_factor"] = json!([66]);
        let accepted = admit(&serde_json::to_vec(&input).unwrap()).unwrap();
        assert!(accepted.factor.is_some());
        assert!(matches!(
            accepted.scenario,
            PreparedScenario::Cancel(_, (_, Some(_)))
        ));
        input["control_factor"] = Value::Null;
        assert!(admit(&serde_json::to_vec(&input).unwrap()).is_err());
    }

    #[test]
    fn duplicated_fields_and_oversized_input_fail_closed() {
        let mut duplicated = serde_json::to_string(&request()).unwrap();
        duplicated.pop();
        duplicated.push_str(",\"scenario\":\"read_only\"}");
        assert!(admit(duplicated.as_bytes()).is_err());
        let mut padded = serde_json::to_vec(&request()).unwrap();
        padded.resize(support::INPUT_LIMIT, b' ');
        assert!(admit(&padded).is_ok());
        padded.push(b' ');
        assert!(admit(&padded).is_err());
    }

    #[test]
    fn self_check_writes_the_closed_list_without_using_stdin() {
        let mut output = Vec::new();
        let mut diagnostic = Vec::new();
        assert_eq!(self_check(&mut output, &mut diagnostic), 0);
        assert!(diagnostic.is_empty());
        let document: Value = serde_json::from_slice(&output).unwrap();
        assert_eq!(document["network"], false);
        assert_eq!(
            document["scenarios"],
            json!([
                "read_only",
                "lob",
                "transaction",
                "cancel",
                "workflow",
                "plan"
            ])
        );
    }
}
