//! Fixed read-only verification uses one authenticated Command conversation; comparisons never enter the receipt.
//! Numeric call contracts: 20261116-native-hostserver-program research L1/L6 and child05 T2/D19.
use super::support;
use serde_json::{Value as Json, json};
use ts5250_hostserver::{
    client::{
        CommandClient, DefinitionPolicy, Delivery, OperationError, OperationReply, ReplyDisposition,
    },
    program::{
        HostCapabilities, Parameter,
        cl::ClArgument,
        error::{ErrorKind, Result},
        limits::{Budget, ProgramLimits},
        names::{
            CommandName, Library, ObjectName, ProcedureName, ProgramName, QualifiedObject,
            ServiceProgramName,
        },
        pcml::{self, CompiledSchema, InputValues, PcmlReply, PcmlSchema},
        service::{self, ServiceOptions, ServiceReply, ServiceReturn},
        values::{Padding, Value, ValueType},
        wire::{self, CallReply, MessageOption},
        xml::Document,
    },
    secret::SecretBytes,
};
use zeroize::Zeroizing;
#[path = "queue.rs"]
mod queue;
/// Queue admission is separate from the read-only schema and never creates an object.
pub(super) fn queue_preflight() -> Result<()> {
    queue::preflight()
}
/// Reserve the complete queue result, including independent cleanup and close failures.
pub(super) fn maximum_queue_receipt() -> Json {
    queue::maximum_receipt()
}
/// Opening failure cannot claim an attempted queue or cleanup.
pub(super) fn queue_early_failure(failure: Json) -> Json {
    queue::early_failure(failure)
}
/// The explicit queue scenario owns its finally cleanup on this same Command conversation.
pub(super) async fn run_queue(client: CommandClient) -> (Json, u8) {
    queue::run(client).await
}
const PCML:&str="<pcml version='4.0'>
 <program name='Job' path='/QSYS.LIB/QUSRJOBI.PGM'>
  <data name='R' type='byte' length='128' usage='output'/>
  <data name='L' type='int' length='4' usage='input' init='128'/>
  <data name='F' type='char' length='8' usage='input' init='JOBI0100'/>
  <data name='J' type='char' length='26' usage='input' init='*'/>
  <data name='I' type='char' length='16' usage='input' init=''/>
  <data name='E' type='byte' length='8' usage='inputoutput' init='0 0 0 8 0 0 0 0'/>
 </program>
 <program name='Pase' path='/QSYS.LIB/QP2USER.SRVPGM' entrypoint='Qp2paseCCSID' epccsid='37' returnvalue='integer'/>
 <program name='JobCcsid' path='/QSYS.LIB/QP2USER.SRVPGM' entrypoint='Qp2jobCCSID' epccsid='37' returnvalue='integer'/>
</pcml>";
const STEPS: [&str; 11] = [
    "job_before",
    "existence",
    "job_after",
    "pcml_job",
    "service_first",
    "service_second",
    "pcml_first",
    "pcml_second",
    "definition",
    "defined_command",
    "job_final",
];
const GETTERS: [&str; 2] = ["Qp2paseCCSID", "Qp2jobCCSID"];
const COMMAND: &str = "QSYS/CHKOBJ OBJ(QSYS/QUSRJOBI) OBJTYPE(*PGM)";
pub(super) struct Fixtures {
    schema: CompiledSchema,
    arguments: Vec<ClArgument>,
}
/// Fixed identifiers still use the public native validators; no environment or file lookup is involved.
fn object(name: &str) -> Result<QualifiedObject> {
    Ok(QualifiedObject::new(
        Library::Name(ObjectName::new("QSYS")?),
        ObjectName::new(name)?,
    ))
}
/// Construction budgets belong to fixed synthetic values; each library operation owns its separate full conversation budget.
fn budget() -> Budget {
    Budget::new(ProgramLimits::default())
}
/// Synthetic capabilities are used exclusively by pre-network self-check, never as fallback for negotiated capabilities.
fn caps() -> HostCapabilities {
    HostCapabilities {
        version: 0x70500,
        data_stream_level: 11,
        job_ccsid: 37,
    }
}
/// The errno value remains independent from the integer getter result and is not a success predicate.
fn service_options() -> ServiceOptions {
    ServiceOptions {
        returns: ServiceReturn::IntegerWithErrno,
        align: false,
        messages: MessageOption::All,
    }
}
impl Fixtures {
    /// Compile all three independently written declarations and admit fixed native values before any runtime exists.
    pub(super) fn new() -> Result<Self> {
        let mut b = budget();
        let doc = Document::parse(SecretBytes::new(PCML.as_bytes().to_vec()), &mut b)?;
        let schema = CompiledSchema::compile(PcmlSchema::parse(doc, &mut b)?, &mut b)?;
        // D19: the acquired definition is still built/validated by the library; this control supplies no arguments.
        let _ = CommandName::new(object("RTVJOBA")?);
        let arguments = Vec::new();
        Ok(Self { schema, arguments })
    }
    /// Exercise every fixed pure producer under synthetic capabilities, without entropy, DNS or sockets.
    pub(super) fn self_check(&self) -> Result<usize> {
        let mut count = 0;
        for (index, program) in self.schema.programs().enumerate() {
            let mut b = budget();
            let inputs = InputValues::new(program, vec![], &mut b)?;
            let prepared = pcml::prepare(
                self.schema
                    .programs()
                    .nth(index)
                    .ok_or(ErrorKind::InvalidValue)?,
                inputs,
                caps(),
                MessageOption::All,
                &mut b,
            )?;
            if prepared.frame_len() < 20 {
                return Err(ErrorKind::InvalidValue.into());
            }
            count += 1;
        }
        let mut b = budget();
        wire::prepare_program(
            ProgramName::new(object("QUSRJOBI")?),
            job_parameters(37, &mut b)?,
            caps(),
            MessageOption::All,
            &mut b,
        )?;
        wire::prepare_command(COMMAND.into(), caps(), MessageOption::All, &mut b)?;
        wire::prepare_command("QSYS/RTVJOBA".into(), caps(), MessageOption::All, &mut b)?;
        control_identifier(37, &mut b)?;
        for getter in GETTERS {
            service::prepare_service(
                ServiceProgramName::new(object("QP2USER")?),
                ProcedureName::new(getter, 37, &mut b)?,
                vec![],
                &[],
                caps(),
                service_options(),
                &mut b,
            )?;
        }
        Ok(count)
    }
}
/// Diagnostic IDs use the negotiated command converter, independently from a diagnostic's textCCSID.
fn control_identifier(ccsid: u32, b: &mut Budget) -> Result<SecretBytes> {
    let codec =
        ts5250_ebcdic::strict::StrictCodec::new(ccsid).map_err(|_| ErrorKind::UnsupportedCcsid)?;
    let width = codec
        .encoded_len("CPD0031")
        .map_err(|_| ErrorKind::InvalidText)?;
    ValueType::Text {
        ccsid,
        width,
        padding: Padding::Exact,
    }
    .encode_owned(&Value::text("CPD0031".into()), b)
}
/// D19 is one explicit negative control, not permission to accept arbitrary host refusal or unknown metadata.
fn expected_definition_refusal(
    raw: &CallReply,
    state: ReplyDisposition,
    identifier: &[u8],
) -> bool {
    use ts5250_hostserver::program::messages::MessageFormat;
    raw.return_code() != 0
        && state == ReplyDisposition::Ready
        && raw.interpretation() == wire::Interpretation::Supported
        && raw.messages().any(|message| {
            matches!(
                message.format(),
                MessageFormat::Legacy | MessageFormat::Fields7 | MessageFormat::Fields26
            ) && message.interpretation() == wire::Interpretation::Supported
                && message.expose_field(1) == Some(identifier)
        })
}
/// Use the actual negotiated job codec for all AS400Text parameters; width16 is spaces, not a zero binary identifier.
fn job_parameters(ccsid: u32, b: &mut Budget) -> Result<Vec<Parameter>> {
    let text = |s: &str, width, b: &mut Budget| {
        ValueType::Text {
            ccsid,
            width,
            padding: Padding::Space,
        }
        .encode_owned(&Value::text(s.into()), b)
    };
    Ok(vec![
        Parameter::output(128)?,
        Parameter::input(SecretBytes::new(128i32.to_be_bytes().to_vec())),
        Parameter::input(text("JOBI0100", 8, b)?),
        Parameter::input(text("*", 26, b)?),
        Parameter::input(text("", 16, b)?),
        Parameter::input_output(SecretBytes::new(8i32.to_be_bytes().to_vec()), 8)?,
    ])
}
/// Compare only the established job identity range after validating the receiver header and independent API error output.
fn job_raw(raw: &CallReply, steps: &mut [Json]) -> std::result::Result<Zeroizing<[u8; 42]>, ()> {
    let (Some(receiver), Some(error)) = (raw.output(0), raw.output(1)) else {
        fail(steps, "interpretation_rejected")?;
        return Err(());
    };
    if receiver.argument_index() != 0
        || receiver.requested_capacity() != 128
        || error.argument_index() != 5
        || error.actual_len() != Some(8)
    {
        fail(steps, "interpretation_rejected")?;
    }
    let mut api = Zeroizing::new([0u8; 8]);
    if error.copy_into(&mut api[..]).is_err() {
        fail(steps, "interpretation_rejected")?;
    }
    let provided = u32::from_be_bytes(api[..4].try_into().unwrap());
    let available = u32::from_be_bytes(api[4..].try_into().unwrap());
    api_counts(steps, provided, available);
    if available != 0 {
        fail(steps, "api_refusal")?;
    }
    let mut header = Zeroizing::new([0u8; 8]);
    if receiver.copy_range_into(0..8, &mut header[..]).is_err() {
        fail(steps, "interpretation_rejected")?;
    }
    let returned = i32::from_be_bytes(header[..4].try_into().unwrap());
    if !(86..=128).contains(&returned)
        || receiver
            .actual_len()
            .is_none_or(|n| n < returned as usize || n > 128)
    {
        fail(steps, "interpretation_rejected")?;
    }
    let mut identity = Zeroizing::new([0u8; 42]);
    if receiver.copy_range_into(8..50, &mut identity[..]).is_err() {
        fail(steps, "interpretation_rejected")?;
    }
    Ok(identity)
}
/// The complete conservative receipt is counted/reserved before networking, independently of which step will fail.
pub(super) fn maximum_receipt() -> Json {
    let steps=STEPS.iter().map(|name|json!({"step":name,"ok":false,"wire_return_code":u16::MAX,"typed":"interpretation_rejected","disposition":"closed","delivery":"reply_received","api_provided":u32::MAX,"api_available":u32::MAX,"errno":i32::MIN,"cached":false,"failure":support::maximum_failure()})).collect::<Vec<_>>();
    json!({"version":1,"scenario":"read_only","ok":false,"steps":steps,"comparisons":{"job_equal":false,"getters_equal":false},"close":{"attempted":false,"ok":false,"failure":support::maximum_failure()},"failure":support::maximum_failure()})
}
/// Serialize only fields chosen by this closed scenario; no raw/native reply implements automatic JSON output.
fn receipt(
    steps: Vec<Json>,
    job: bool,
    getters: bool,
    close: Json,
    failure: Json,
    ok: bool,
) -> Json {
    json!({"version":1,"scenario":"read_only","ok":ok,"steps":steps,"comparisons":{"job_equal":job,"getters_equal":getters},"close":close,"failure":failure})
}
/// An opening failure has no business step or invented local close result.
pub(super) fn early_failure(failure: Json) -> Json {
    receipt(
        vec![],
        false,
        false,
        json!({"attempted":false,"ok":false,"failure":null}),
        failure,
        false,
    )
}
/// Only the native fixed state vocabulary can leave the process.
fn disposition(d: ReplyDisposition) -> &'static str {
    match d {
        ReplyDisposition::Ready => "ready",
        ReplyDisposition::Closed => "closed",
    }
}
/// Initialize an unsent step without inventing a remote reply or numeric outcome.
fn step_row(name: &str) -> Json {
    json!({"step":name,"ok":false,"wire_return_code":null,"typed":"not_interpreted","disposition":"ready","delivery":"not_sent","api_provided":null,"api_available":null,"errno":null,"cached":false,"failure":null})
}
/// Operation errors never serialize their Debug/source; host terminals remain a separate raw/typed result path.
fn rejected(steps: &mut Vec<Json>, name: &str, error: OperationError) {
    let mut entry = step_row(name);
    match error {
        OperationError::Input(error) => {
            entry["typed"] = json!("input_rejected");
            entry["failure"] = json!({"error":error.kind().code()});
        }
        OperationError::Conversation(error) => {
            entry["typed"] = json!("conversation_failed");
            entry["disposition"] = json!("closed");
            entry["delivery"] = json!(support::delivery_name(error.delivery()));
            entry["failure"] = support::failure(error);
        }
    }
    steps.push(entry);
}
/// A local fixed-value conversion cannot be reported as a received host refusal.
fn local(steps: &mut Vec<Json>, name: &str) -> std::result::Result<(), ()> {
    let mut entry = step_row(name);
    entry["typed"] = json!("input_rejected");
    steps.push(entry);
    Err(())
}
/// Keep wire return code, connection reuse and delivery independent from subsequent typed interpretation.
fn raw_step(
    steps: &mut Vec<Json>,
    name: &str,
    raw: &CallReply,
    d: ReplyDisposition,
    delivery: Delivery,
) -> bool {
    let mut entry = step_row(name);
    entry["wire_return_code"] = json!(raw.return_code());
    entry["disposition"] = json!(disposition(d));
    entry["delivery"] = json!(support::delivery_name(delivery));
    let ok = raw.return_code() == 0 && d == ReplyDisposition::Ready;
    entry["ok"] = json!(ok);
    entry["typed"] = json!(if raw.return_code() != 0 {
        "host_refusal"
    } else if ok {
        "ok"
    } else {
        "interpretation_rejected"
    });
    steps.push(entry);
    ok
}
/// Record a terminal exactly once and stop this suite if the envelope cannot support its next read-only step.
fn terminal(
    steps: &mut Vec<Json>,
    name: &str,
    result: std::result::Result<OperationReply, OperationError>,
) -> std::result::Result<OperationReply, ()> {
    let reply = match result {
        Ok(reply) => reply,
        Err(error) => {
            rejected(steps, name, error);
            return Err(());
        }
    };
    if raw_step(
        steps,
        name,
        reply.reply(),
        reply.disposition(),
        reply.delivery(),
    ) {
        Ok(reply)
    } else {
        Err(())
    }
}
/// Typed or comparison failure changes the already recorded step, preserving its delivery and wire metadata.
fn fail(steps: &mut [Json], kind: &str) -> std::result::Result<(), ()> {
    let last = steps.last_mut().expect("recorded terminal");
    last["ok"] = json!(false);
    last["typed"] = json!(kind);
    Err(())
}
/// Report the two API counts without asserting an unestablished equality for bytesProvided.
fn api_counts(steps: &mut [Json], provided: u32, available: u32) {
    let last = steps.last_mut().expect("recorded terminal");
    last["api_provided"] = json!(provided);
    last["api_available"] = json!(available);
}
/// JOBI0100 identity is compared as opaque bytes; no job identifier or converted text leaves RAM.
fn job_bytes(receiver: &[u8]) -> Option<Zeroizing<[u8; 42]>> {
    let returned = usize::try_from(u32::from_be_bytes(receiver.get(..4)?.try_into().ok()?)).ok()?;
    if !(86..=128).contains(&returned) || returned > receiver.len() {
        return None;
    }
    let mut key = Zeroizing::new([0; 42]);
    key.copy_from_slice(receiver.get(8..50)?);
    Some(key)
}
/// Obtain one current-job identity through the ordinary public program consumer.
async fn job(
    client: &mut CommandClient,
    steps: &mut Vec<Json>,
    name: &str,
) -> std::result::Result<Zeroizing<[u8; 42]>, ()> {
    let ccsid = client.metadata().and_then(|m| m.attributes().job_ccsid());
    let params = ccsid
        .ok_or(())
        .and_then(|ccsid| job_parameters(ccsid, &mut budget()).map_err(|_| ()));
    let params = match params {
        Ok(p) => p,
        Err(()) => {
            local(steps, name)?;
            return Err(());
        }
    };
    let target = ProgramName::new(object("QUSRJOBI").map_err(|_| ())?);
    let result = client
        .call_program(target, params, MessageOption::All)
        .await;
    let reply = terminal(steps, name, result)?;
    job_raw(reply.reply(), steps)
}
/// Interpret API and integer/errno fields independently, admitting zero as an ordinary getter result.
fn getter(reply: &ServiceReply, steps: &mut [Json]) -> std::result::Result<i32, ()> {
    let values = match reply.value_result() {
        Ok(Some(values)) => values,
        _ => {
            fail(steps, "interpretation_rejected")?;
            return Err(());
        }
    };
    api_counts(
        steps,
        values.api_bytes_provided(),
        values.api_bytes_available(),
    );
    if values.api_rejected() {
        fail(steps, "api_refusal")?;
    }
    let value = values.returned().and_then(|v| v.integer());
    steps.last_mut().unwrap()["errno"] = json!(values.returned().and_then(|v| v.errno()));
    match value {
        Some(value) if (0..=65535).contains(&value) => Ok(value),
        _ => {
            fail(steps, "interpretation_rejected")?;
            Err(())
        }
    }
}
/// Use the public service wrapper on this same socket with no user arguments or alignment padding.
async fn service(
    client: &mut CommandClient,
    steps: &mut Vec<Json>,
    index: usize,
) -> std::result::Result<i32, ()> {
    let name = STEPS[4 + index];
    let procedure = ProcedureName::new(GETTERS[index], 37, &mut budget()).map_err(|_| ())?;
    let result = client
        .call_service(
            ServiceProgramName::new(object("QP2USER").map_err(|_| ())?),
            procedure,
            vec![],
            &[],
            service_options(),
        )
        .await;
    let reply = match result {
        Ok(reply) => reply,
        Err(e) => {
            rejected(steps, name, e);
            return Err(());
        }
    };
    if !raw_step(
        steps,
        name,
        reply.reply().reply(),
        reply.disposition(),
        reply.delivery(),
    ) {
        return Err(());
    }
    getter(reply.reply(), steps)
}
/// Reborrow the immutable program view for affinity; the consumed inputs do not survive into the reply wait.
async fn pcml<'s>(
    client: &mut CommandClient,
    steps: &mut Vec<Json>,
    name: &str,
    schema: &'s CompiledSchema,
    index: usize,
) -> std::result::Result<PcmlReply<'s>, ()> {
    let inputs = InputValues::new(
        schema.programs().nth(index).ok_or(())?,
        vec![],
        &mut budget(),
    )
    .map_err(|_| ())?;
    let result = client
        .execute_pcml(
            schema.programs().nth(index).ok_or(())?,
            inputs,
            MessageOption::All,
        )
        .await;
    let reply = match result {
        Ok(reply) => reply,
        Err(e) => {
            rejected(steps, name, e);
            return Err(());
        }
    };
    if !raw_step(
        steps,
        name,
        reply.reply().reply(),
        reply.disposition(),
        reply.delivery(),
    ) {
        return Err(());
    }
    let (reply, _) = reply.into_parts();
    Ok(reply)
}
/// Stop on the first failed comparison/API/typed result; there is no replay, fresh authentication or hidden cleanup command.
async fn suite(
    client: &mut CommandClient,
    fixtures: Fixtures,
    steps: &mut Vec<Json>,
    job_equal: &mut bool,
    getters_equal: &mut bool,
) -> std::result::Result<(), ()> {
    let baseline = job(client, steps, STEPS[0]).await?;
    let command = client.run_command(COMMAND.into(), MessageOption::All).await;
    terminal(steps, STEPS[1], command)?;
    let second = job(client, steps, STEPS[2]).await?;
    if baseline[..] != second[..] {
        fail(steps, "comparison_mismatch")?;
    }
    {
        let reply = pcml(client, steps, STEPS[3], &fixtures.schema, 0).await?;
        let values = match reply.value_result() {
            Ok(Some(v)) => v,
            _ => {
                fail(steps, "interpretation_rejected")?;
                return Err(());
            }
        };
        let mut outputs = values.roots();
        let receiver = outputs.next().and_then(|v| v.value());
        let error = outputs.next().and_then(|v| v.value());
        let (Some(Value::Raw(receiver)), Some(Value::Raw(error))) = (receiver, error) else {
            fail(steps, "interpretation_rejected")?;
            return Err(());
        };
        if error.len() != 8 {
            fail(steps, "interpretation_rejected")?;
        }
        let provided = u32::from_be_bytes(error.expose()[..4].try_into().unwrap());
        let available = u32::from_be_bytes(error.expose()[4..].try_into().unwrap());
        api_counts(steps, provided, available);
        if available != 0 {
            fail(steps, "api_refusal")?;
        }
        if job_bytes(receiver.expose()).is_none_or(|value| value[..] != baseline[..]) {
            fail(steps, "comparison_mismatch")?;
        }
    }
    *job_equal = true;
    let mut getters = Zeroizing::new([0i32; 2]);
    for (index, value) in getters.iter_mut().enumerate() {
        *value = service(client, steps, index).await?;
    }
    for index in 0..2 {
        let reply = pcml(client, steps, STEPS[6 + index], &fixtures.schema, index + 1).await?;
        if reply.value_result().is_err() {
            fail(steps, "interpretation_rejected")?;
        }
        let Some(service) = reply.service_reply() else {
            fail(steps, "interpretation_rejected")?;
            return Err(());
        };
        let value = Zeroizing::new(getter(service, steps)?);
        if *value != getters[index] {
            fail(steps, "comparison_mismatch")?;
        }
    }
    *getters_equal = true;
    let identifier = client
        .metadata()
        .and_then(|m| m.attributes().job_ccsid())
        .ok_or_else(|| ErrorKind::UnsupportedCcsid.into())
        .and_then(|ccsid| control_identifier(ccsid, &mut budget()));
    let identifier = match identifier {
        Ok(identifier) => identifier,
        Err(error) => {
            rejected(steps, STEPS[8], OperationError::Input(error));
            return Err(());
        }
    };
    let target = || object("RTVJOBA").map(CommandName::new).map_err(|_| ());
    let retrieval = client.retrieve_definition(target()?).await;
    let retrieval = match retrieval {
        Ok(r) => r,
        Err(e) => {
            rejected(steps, STEPS[8], e);
            return Err(());
        }
    };
    let mut row = step_row(STEPS[8]);
    row["delivery"] = json!(support::delivery_name(retrieval.delivery()));
    row["disposition"] = json!(disposition(retrieval.disposition()));
    row["cached"] = json!(retrieval.cached());
    if let Some(raw) = retrieval.full_reply().or(retrieval.size_reply()) {
        row["wire_return_code"] = json!(raw.return_code());
    }
    let success = matches!(retrieval.snapshot(), Ok(Some(_)))
        && retrieval.disposition() == ReplyDisposition::Ready;
    row["ok"] = json!(success);
    row["typed"] = json!(
        if row["wire_return_code"].as_u64().is_some_and(|rc| rc != 0) {
            "host_refusal"
        } else if success {
            "ok"
        } else {
            "interpretation_rejected"
        }
    );
    steps.push(row);
    if !success {
        return Err(());
    }
    drop(retrieval);
    let result = client
        .run_defined_with_policy(
            target()?,
            fixtures.arguments,
            MessageOption::All,
            DefinitionPolicy::ReuseSnapshot,
        )
        .await;
    let result = match result {
        Ok(r) => r,
        Err(e) => {
            rejected(steps, STEPS[9], e);
            return Err(());
        }
    };
    let Some(execution) = result.execution() else {
        let mut row = step_row(STEPS[9]);
        row["typed"] = json!("interpretation_rejected");
        row["delivery"] = json!(support::delivery_name(result.delivery()));
        row["disposition"] = json!(disposition(result.disposition()));
        steps.push(row);
        return Err(());
    };
    let success = expected_definition_refusal(
        execution.reply(),
        execution.disposition(),
        identifier.expose(),
    );
    raw_step(
        steps,
        STEPS[9],
        execution.reply(),
        execution.disposition(),
        execution.delivery(),
    );
    steps.last_mut().unwrap()["cached"] = json!(result.retrieval().cached());
    if !success {
        if execution.reply().return_code() == 0 {
            fail(steps, "comparison_mismatch")?;
        }
        return Err(());
    }
    if !result.retrieval().cached() {
        fail(steps, "comparison_mismatch")?;
    }
    let row = steps.last_mut().unwrap();
    row["ok"] = json!(true);
    row["typed"] = json!("expected_host_refusal");
    drop(result);
    let final_job = job(client, steps, STEPS[10]).await?;
    *job_equal = baseline[..] == final_job[..];
    if !*job_equal {
        fail(steps, "comparison_mismatch")?;
    }
    Ok(())
}
/// Close is a separate local operation with no remote acknowledgment; a close failure cannot be hidden by earlier replies.
pub(super) async fn run(mut client: CommandClient, fixtures: Fixtures) -> (Json, u8) {
    let mut steps = Vec::with_capacity(STEPS.len());
    let (mut job_equal, mut getters_equal) = (false, false);
    let completed = suite(
        &mut client,
        fixtures,
        &mut steps,
        &mut job_equal,
        &mut getters_equal,
    )
    .await
    .is_ok();
    let (close, closed) = if client.is_closed() {
        (json!({"attempted":false,"ok":false,"failure":null}), false)
    } else {
        match client.close().await {
            Ok(()) => (json!({"attempted":true,"ok":true,"failure":null}), true),
            Err(error) => (
                json!({"attempted":true,"ok":false,"failure":support::failure(error)}),
                false,
            ),
        }
    };
    let ok = completed && closed;
    (
        receipt(steps, job_equal, getters_equal, close, Json::Null, ok),
        if ok { 0 } else { 1 },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn output_reservation_bounds_nullable_signed_and_fixed_classification_fields() {
        let maximum = maximum_receipt();
        let size = support::count(&maximum).unwrap();
        assert!(size < support::OUTPUT_LIMIT);
        for (index, name) in STEPS.into_iter().enumerate() {
            let bound = support::count(&maximum["steps"][index]).unwrap();
            for delivery in [
                Delivery::NotSent,
                Delivery::PossiblySent,
                Delivery::ReplyReceived,
            ] {
                for typed in [
                    "ok",
                    "not_interpreted",
                    "host_refusal",
                    "expected_host_refusal",
                    "input_rejected",
                    "conversation_failed",
                    "api_refusal",
                    "interpretation_rejected",
                    "comparison_mismatch",
                ] {
                    let mut actual = step_row(name);
                    actual["typed"] = json!(typed);
                    actual["delivery"] = json!(support::delivery_name(delivery));
                    actual["failure"] = support::maximum_failure();
                    actual["errno"] = json!(i32::MIN);
                    actual["wire_return_code"] = json!(u16::MAX);
                    actual["api_provided"] = json!(u32::MAX);
                    actual["api_available"] = json!(u32::MAX);
                    assert!(support::count(&actual).unwrap() <= bound);
                }
            }
        }
        let storage = support::reserve_output(size).unwrap();
        assert_eq!(support::encode(&maximum, storage).unwrap().len(), size);
    }
}
