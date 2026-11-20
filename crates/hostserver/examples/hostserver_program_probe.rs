//! Closed native verification scenarios; all JSON, credentials, fixed schema and output admission precede a runtime.
//! 20261116-native-hostserver-program child05 T2/T3 uses library owners; only explicit queue mode creates own-QTEMP objects.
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
    client::{Client, ClientConfig, CommandClient, CommandOptions, DdmOptions},
    handshake::Service,
};
#[path = "hostserver_program_probe/data_queue.rs"]
mod data_queue;
#[path = "hostserver_program_probe/ddm.rs"]
mod ddm;
#[path = "hostserver_program_probe/ifs.rs"]
mod ifs;
#[path = "hostserver_program_probe/lists.rs"]
mod lists;
#[path = "hostserver_program_probe/scenario.rs"]
mod scenario;
#[path = "hostserver_program_probe/spool.rs"]
mod spool;
mod support;
use support::{Configuration, Sensitive, Unsigned, names};
names!(Field {Version=>"version",Config=>"config",Scenario=>"scenario",User=>"user",Password=>"password",Factor=>"factor",Timeout=>"operation_timeout_ms",IfsFixture=>"ifs_fixture",IfsCcsid=>"ifs_ccsid",DataQueueName=>"data_queue_name",DataQueueCcsid=>"data_queue_ccsid",DdmCcsid=>"ddm_ccsid"});
names!(Scenario {ReadOnly=>"read_only",Queue=>"queue",Lists=>"lists",Spool=>"spool",Ifs=>"ifs",DataQueue=>"data_queue",Ddm=>"ddm"});
const IO_ERROR: &[u8] = b"hostserver_program_probe: local I/O failure\n";
const ARG_ERROR: &[u8] = b"hostserver_program_probe: invalid arguments\n";
struct Request {
    scenario: Scenario,
    config: Configuration,
    user: Sensitive<u16>,
    password: Sensitive<u16>,
    factor: Option<Sensitive<u16>>,
    timeout: u32,
    ifs_fixture: Option<Sensitive<u8>>,
    ifs_ccsid: Option<u16>,
    data_queue_name: Option<Sensitive<u8>>,
    data_queue_ccsid: Option<u16>,
    ddm_ccsid: Option<u16>,
}
impl<'de> Deserialize<'de> for Request {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct RequestVisitor;
        impl<'de> Visitor<'de> for RequestVisitor {
            type Value = Request;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a closed native program verification request")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Request, A::Error> {
                let (
                    mut version,
                    mut config,
                    mut scenario,
                    mut user,
                    mut password,
                    mut factor,
                    mut timeout,
                    mut ifs_fixture,
                    mut ifs_ccsid,
                    mut data_queue_name,
                    mut data_queue_ccsid,
                    mut ddm_ccsid,
                ) = (
                    None, None, None, None, None, None, None, None, None, None, None, None,
                );
                let mut bits = 0;
                while let Some(field) = map.next_key::<Field>()? {
                    support::mark_seen(&mut bits, field as u32)?;
                    match field {
                        Field::Version => version = Some(map.next_value::<Unsigned<u8>>()?.0),
                        Field::Config => config = Some(map.next_value()?),
                        Field::Scenario => scenario = Some(map.next_value::<Scenario>()?),
                        Field::User => user = Some(map.next_value()?),
                        Field::Password => password = Some(map.next_value()?),
                        Field::Factor => factor = Some(map.next_value()?),
                        Field::Timeout => timeout = Some(map.next_value::<Unsigned<u32>>()?.0),
                        Field::IfsFixture => ifs_fixture = Some(map.next_value()?),
                        Field::IfsCcsid => ifs_ccsid = Some(map.next_value::<Unsigned<u16>>()?.0),
                        Field::DataQueueName => data_queue_name = Some(map.next_value()?),
                        Field::DataQueueCcsid => {
                            data_queue_ccsid = Some(map.next_value::<Unsigned<u16>>()?.0)
                        }
                        Field::DdmCcsid => ddm_ccsid = Some(map.next_value::<Unsigned<u16>>()?.0),
                    }
                }
                if support::required(version)? != 1 {
                    return Err(de::Error::custom("unsupported version"));
                }
                let scenario = support::required(scenario)?;
                let timeout = support::required(timeout)?;
                if !(1..=30000).contains(&timeout) {
                    return Err(de::Error::custom("operation timeout bound"));
                }
                if matches!(scenario, Scenario::Ifs) {
                    if ifs_fixture.is_none() || ifs_ccsid.is_none() {
                        return Err(de::Error::custom("incomplete fixture"));
                    }
                } else if ifs_fixture.is_some() || ifs_ccsid.is_some() {
                    return Err(de::Error::custom("unexpected fixture"));
                }
                if matches!(scenario, Scenario::DataQueue) {
                    if data_queue_name.is_none() || data_queue_ccsid.is_none() {
                        return Err(de::Error::custom("incomplete data queue target"));
                    }
                } else if data_queue_name.is_some() || data_queue_ccsid.is_some() {
                    return Err(de::Error::custom("unexpected data queue target"));
                }
                if matches!(scenario, Scenario::Ddm) != ddm_ccsid.is_some() {
                    return Err(de::Error::custom("unexpected DDM system CCSID scope"));
                }
                Ok(Request {
                    scenario,
                    config: support::required(config)?,
                    user: support::required(user)?,
                    password: support::required(password)?,
                    factor,
                    timeout,
                    ifs_fixture,
                    ifs_ccsid,
                    data_queue_name,
                    data_queue_ccsid,
                    ddm_ccsid,
                })
            }
        }
        d.deserialize_map(RequestVisitor)
    }
}
enum Plan {
    ReadOnly(scenario::Fixtures),
    Queue,
    Lists(lists::Requests),
    Spool(spool::Requests),
    Ifs(ifs::Requests),
    DataQueue(data_queue::Requests),
    Ddm(DdmOptions),
}
struct Admitted {
    scenario: Scenario,
    config: ClientConfig,
    credentials: Credentials,
    factor: Option<AdditionalFactor>,
    options: CommandOptions,
    plan: Plan,
    output: Vec<u8>,
}
/// This owner is complete before any DNS/RNG/runtime activity, including malformed late fields and fixed PCML compilation.
fn admit(bytes: &[u8]) -> Result<Admitted, ()> {
    if bytes.len() > support::INPUT_LIMIT {
        return Err(());
    }
    let request: Request = serde_json::from_slice(bytes).map_err(|_| ())?;
    let config = request.config.admit()?;
    let print_credentials = if matches!(request.scenario, Scenario::Spool) {
        Some(support::admit_credentials_from_units(
            &request.user.0,
            &request.password.0,
            request.factor.as_ref().map(|factor| factor.0.as_slice()),
        )?)
    } else {
        None
    };
    let (credentials, factor) =
        support::admit_credentials(request.user, request.password, request.factor)?;
    let timeout = Duration::from_millis(u64::from(request.timeout));
    let options = CommandOptions::default()
        .with_timeout(timeout)
        .map_err(|_| ())?;
    let fixtures = scenario::Fixtures::new().map_err(|_| ())?;
    if fixtures.self_check().map_err(|_| ())? != 3 {
        return Err(());
    }
    let profile = credentials.user_id().expose_normalized();
    let (plan, maximum) = match request.scenario {
        Scenario::ReadOnly => (
            Plan::ReadOnly(fixtures),
            support::count(&scenario::maximum_receipt())?,
        ),
        Scenario::Queue => {
            scenario::queue_preflight().map_err(|_| ())?;
            (
                Plan::Queue,
                support::count(&scenario::maximum_queue_receipt())?,
            )
        }
        Scenario::Lists => (
            Plan::Lists(lists::Requests::new(profile).map_err(|_| ())?),
            lists::RECEIPT_CAP,
        ),
        Scenario::Spool => (
            Plan::Spool(
                spool::Requests::new(profile, timeout, print_credentials.ok_or(())?)
                    .map_err(|_| ())?,
            ),
            spool::RECEIPT_CAP,
        ),
        Scenario::Ifs => (
            Plan::Ifs(ifs::Requests::new(
                profile,
                &request.ifs_fixture.ok_or(())?.0,
                request.ifs_ccsid.ok_or(())?,
                timeout,
            )?),
            ifs::RECEIPT_CAP,
        ),
        Scenario::DataQueue => (
            Plan::DataQueue(data_queue::Requests::new(
                &request.data_queue_name.ok_or(())?.0,
                request.data_queue_ccsid.ok_or(())?,
                timeout,
            )?),
            data_queue::RECEIPT_CAP,
        ),
        Scenario::Ddm => (
            Plan::Ddm(ddm::options(request.ddm_ccsid.ok_or(())?, timeout)?),
            ddm::RECEIPT_CAP,
        ),
    };
    let output = support::reserve_output(maximum)?;
    Ok(Admitted {
        scenario: request.scenario,
        config,
        credentials,
        factor,
        options,
        plan,
        output,
    })
}
/// Opening failures retain only fixed classifications; a successful socket is used by the entire closed suite.
async fn execute(
    scenario: Scenario,
    config: ClientConfig,
    credentials: Credentials,
    factor: Option<AdditionalFactor>,
    options: CommandOptions,
    plan: Plan,
) -> (Value, u8) {
    let client = match Client::prepare(config) {
        Ok(client) => client,
        Err(error) => return (early_failure(scenario, support::failure(error)), 1),
    };
    if let Plan::Ifs(requests) = plan {
        return ifs::run(client, credentials, factor, requests).await;
    }
    if let Plan::DataQueue(requests) = plan {
        return data_queue::run(client, credentials, factor, requests).await;
    }
    if let Plan::Ddm(options) = plan {
        return ddm::run(client, credentials, factor, options).await;
    }
    let connection = match client.connect(Service::Command, credentials, factor).await {
        Ok(connection) => connection,
        Err(error) => return (early_failure(scenario, support::failure(error)), 1),
    };
    let command = match CommandClient::open(connection, options).await {
        Ok(command) => command,
        Err(error) => return (early_failure(scenario, support::failure(error.error())), 1),
    };
    match plan {
        Plan::ReadOnly(fixtures) => scenario::run(command, fixtures).await,
        Plan::Queue => scenario::run_queue(command).await,
        Plan::Lists(requests) => lists::run(command, requests).await,
        Plan::Spool(requests) => spool::run(client, command, requests).await,
        Plan::Ifs(_) | Plan::DataQueue(_) | Plan::Ddm(_) => {
            unreachable!("these scenarios use dedicated services")
        }
    }
}
/// Opening failures use the selected closed scenario, without pretending any object was created.
fn early_failure(scenario: Scenario, failure: Value) -> Value {
    match scenario {
        Scenario::ReadOnly => scenario::early_failure(failure),
        Scenario::Queue => scenario::queue_early_failure(failure),
        Scenario::Lists => lists::early_failure(failure),
        Scenario::Spool => spool::early_failure(),
        Scenario::Ifs => ifs::early_failure(),
        Scenario::DataQueue => data_queue::early_failure(),
        Scenario::Ddm => ddm::early_failure(),
    }
}
/// Only admitted requests may construct the caller-owned runtime; no intermediate receipt is published.
fn exchange(reader: impl Read, writer: impl Write, mut diagnostic: impl Write) -> u8 {
    let input = match support::read_input(reader) {
        Ok(input) => input,
        Err(_) => {
            let _ = diagnostic.write_all(IO_ERROR);
            return 3;
        }
    };
    let admitted = match admit(&input) {
        Ok(admitted) => admitted,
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
        plan,
        output,
    } = admitted;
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
    let (document, code) = runtime.block_on(execute(
        scenario,
        config,
        credentials,
        factor,
        options,
        plan,
    ));
    match support::encode(&document, output) {
        Ok(output) if support::publish(writer, &output).is_ok() => code,
        _ => {
            let _ = diagnostic.write_all(IO_ERROR);
            3
        }
    }
}
/// The self-check never reads stdin, creates a runtime or probes entropy/network configuration.
fn self_check(writer: impl Write, mut diagnostic: impl Write) -> u8 {
    let result = scenario::Fixtures::new().and_then(|fixtures| {
        scenario::queue_preflight()?;
        lists::Requests::new("VERIFYUSER")?;
        spool::Policy::new(Duration::from_secs(10))
            .map_err(|_| ts5250_hostserver::program::error::ErrorKind::InvalidLimit)?;
        ifs::Requests::new(
            "VERIFYUSER",
            b"fixtures/sample.txt",
            1208,
            Duration::from_secs(10),
        )
        .map_err(|_| ts5250_hostserver::program::error::ErrorKind::InvalidLimit)?;
        data_queue::Requests::new(b"VERIFYDQ", 273, Duration::from_secs(10))
            .map_err(|_| ts5250_hostserver::program::error::ErrorKind::InvalidLimit)?;
        ddm::options(37, Duration::from_secs(10))
            .map_err(|_| ts5250_hostserver::program::error::ErrorKind::InvalidLimit)?;
        fixtures.self_check()
    });
    let document = match result {
        Ok(count) => {
            json!({"version":1,"scenario":"self_check","ok":true,"network":false,"pcml_programs":count})
        }
        Err(_) => {
            json!({"version":1,"scenario":"self_check","ok":false,"network":false,"pcml_programs":0})
        }
    };
    let code = if document["ok"] == true { 0 } else { 1 };
    let output = support::count(&document)
        .and_then(support::reserve_output)
        .and_then(|storage| support::encode(&document, storage));
    match output {
        Ok(output) if support::publish(writer, &output).is_ok() => code,
        _ => {
            let _ = diagnostic.write_all(IO_ERROR);
            3
        }
    }
}
/// Returning normally drops every erasing owner before ExitCode is handed to the process.
fn run() -> u8 {
    let mut args = std::env::args_os().skip(1);
    match (args.next(), args.next()) {
        (None, None) => exchange(io::stdin().lock(), io::stdout().lock(), io::stderr().lock()),
        (Some(arg), None) if arg == "--self-check" => {
            self_check(io::stdout().lock(), io::stderr().lock())
        }
        _ => {
            let _ = io::stderr().write_all(ARG_ERROR);
            2
        }
    }
}
fn main() -> ExitCode {
    ExitCode::from(run())
}
