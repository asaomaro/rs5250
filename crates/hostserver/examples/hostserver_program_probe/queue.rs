//! Explicit own-QTEMP verification, never a general queue API or automatic remote cleanup facility.
//! 20261116-native-hostserver-program child05 D8/D9/D10: creation receipt and job identity gate each deletion.
use super::*;
use std::time::Instant;
use ts5250_hostserver::program::{
    message_queue::{
        self, Action, KeySelection, MessageKey, Part, ReceiveOptions, ReturnedKey, Selector, Wait,
    },
    messages::MessageFormat,
    names::QueueName,
};
const CHECK: &str = "QSYS/CHKOBJ OBJ(QTEMP/VERIFYQ) OBJTYPE(*MSGQ)";
const CREATE: &str = "QSYS/CRTMSGQ MSGQ(QTEMP/VERIFYQ)";
const DELETE: &str = "QSYS/DLTMSGQ MSGQ(QTEMP/VERIFYQ)";
const LENGTHS: [usize; 3] = [3, 10, 40];
/// Fixed generic purpose names cannot select a caller's shared library or queue.
fn name() -> Result<QueueName> {
    Ok(QueueName::new(QualifiedObject::new(
        Library::Name(ObjectName::new("QTEMP")?),
        ObjectName::new("VERIFYQ")?,
    )))
}
/// Conversion65535 exposes raw Data; it does not ask this probe to decode message text or substitute fields.
fn options(
    selector: Selector,
    key: KeySelection,
    action: Action,
    wait: Wait,
) -> Result<ReceiveOptions> {
    ReceiveOptions::new(512, selector, key, wait, action)?.with_conversion_ccsid(65535)
}
/// Actual job-codec payload bytes stay under erasing ownership for the RAM-only comparison.
fn payload(ccsid: u32, n: usize, b: &mut Budget) -> Result<SecretBytes> {
    let value = Value::text("A".repeat(n));
    let Value::Text(text) = &value else {
        return Err(ErrorKind::InvalidValue.into());
    };
    let width = ts5250_ebcdic::strict::StrictCodec::new(ccsid)
        .map_err(|_| ErrorKind::UnsupportedCcsid)?
        .encoded_len(text)
        .map_err(|_| ErrorKind::InvalidValue)?;
    ValueType::Text {
        ccsid,
        width,
        padding: Padding::Exact,
    }
    .encode_owned(&value, b)
}
/// These ten parameters describe QMHSNDM, not the different QSNDSM sender.
fn send_parameters(ccsid: u32, n: usize, b: &mut Budget) -> Result<Vec<Parameter>> {
    let body = payload(ccsid, n, b)?;
    let length = i32::try_from(body.len()).map_err(|_| ErrorKind::Overflow)?;
    let kind = ValueType::Text {
        ccsid: 37,
        width: 10,
        padding: Padding::Space,
    }
    .encode_owned(&Value::text("*INFO".into()), b)?;
    let target = ValueType::Text {
        ccsid,
        width: 20,
        padding: Padding::Exact,
    }
    .encode_owned(&Value::text("VERIFYQ   QTEMP     ".into()), b)?;
    Ok(vec![
        Parameter::input(SecretBytes::new(vec![0x40; 7])),
        Parameter::input(SecretBytes::new(vec![0x40; 20])),
        Parameter::input(body),
        Parameter::input(SecretBytes::new(length.to_be_bytes().to_vec())),
        Parameter::input(kind),
        Parameter::input(target),
        Parameter::input(SecretBytes::new(1i32.to_be_bytes().to_vec())),
        Parameter::input(SecretBytes::new(vec![0x40; 20])),
        Parameter::output(4)?,
        Parameter::input_output(SecretBytes::new(vec![0; 4]), 8)?,
    ])
}
struct Send {
    parameters: Vec<Parameter>,
    expected: SecretBytes,
}
struct Inputs {
    sends: Vec<Send>,
    absence: SecretBytes,
}
/// Validate codec-dependent targets, every fixed producer and comparison before creation can be attempted.
fn inputs(caps: HostCapabilities) -> Result<Inputs> {
    let mut b = budget();
    let mut sends = Vec::new();
    sends
        .try_reserve_exact(3)
        .map_err(|_| ErrorKind::AllocationFailed)?;
    for n in LENGTHS {
        let parameters = send_parameters(caps.job_ccsid, n, &mut b)?;
        wire::prepare_program(
            ProgramName::new(object("QMHSNDM")?),
            parameters,
            caps,
            MessageOption::All,
            &mut b,
        )?;
        sends.push(Send {
            parameters: send_parameters(caps.job_ccsid, n, &mut b)?,
            expected: payload(caps.job_ccsid, n, &mut b)?,
        });
    }
    for command in [CHECK, CREATE, DELETE] {
        wire::prepare_command(command.into(), caps, MessageOption::All, &mut b)?;
    }
    for (selector, key, action, wait) in [
        (
            Selector::Any,
            KeySelection::Absent,
            Action::Same,
            Wait::NoWait,
        ),
        (
            Selector::Any,
            KeySelection::Absent,
            Action::Old,
            Wait::NoWait,
        ),
        (
            Selector::First,
            KeySelection::Absent,
            Action::Same,
            Wait::NoWait,
        ),
        (
            Selector::Any,
            KeySelection::Bytes(MessageKey::new([0; 4])),
            Action::Remove,
            Wait::NoWait,
        ),
        (
            Selector::Any,
            KeySelection::Absent,
            Action::Same,
            Wait::Seconds(1),
        ),
    ] {
        message_queue::prepare_receive(
            name()?,
            options(selector, key, action, wait)?,
            caps,
            &mut b,
        )?;
    }
    let codec = ts5250_ebcdic::strict::StrictCodec::new(caps.job_ccsid)
        .map_err(|_| ErrorKind::UnsupportedCcsid)?;
    let len = codec
        .encoded_len("CPF9801")
        .map_err(|_| ErrorKind::InvalidValue)?;
    let absence = ValueType::Text {
        ccsid: caps.job_ccsid,
        width: len,
        padding: Padding::Exact,
    }
    .encode_owned(&Value::text("CPF9801".into()), &mut b)?;
    Ok(Inputs { sends, absence })
}
/// Synthetic preflight has no DNS, credentials, objects or network side effects.
pub(super) fn preflight() -> Result<()> {
    inputs(caps()).map(drop)
}
/// Maximum receipt covers all 32 request results plus separate ownership, cleanup and local-close failures.
pub(super) fn maximum_receipt() -> Json {
    let mut row = super::maximum_receipt()["steps"][0].clone();
    row["step"] = json!("absence_before_create");
    row["cycle"] = Json::Null;
    row["empty"] = json!(false);
    row["partial"] = json!(false);
    row["key_usable"] = json!(false);
    row["elapsed_ms"] = json!(u64::MAX);
    json!({"version":1,"scenario":"queue","ok":false,"steps":vec![row;32],"ownership":{"creation":"unconfirmed","job":"unconfirmed","remote_unknown":false},
        "cleanup":{"attempted":false,"job_checked":false,"ok":false,"deleted":false,"absence_confirmed":false,"reason":"post_create_job_unconfirmed"},
        "close":{"attempted":false,"ok":false,"failure":support::maximum_failure()},"failure":support::maximum_failure()})
}
/// Every queue row has the same bounded schema, including failures before a receive result exists.
fn annotate(steps: &mut [Json], cycle: Option<usize>) {
    let row = steps.last_mut().expect("recorded step");
    row["cycle"] = json!(cycle);
    row["empty"] = Json::Null;
    row["partial"] = Json::Null;
    row["key_usable"] = Json::Null;
    row["elapsed_ms"] = Json::Null;
}
struct State {
    creation: &'static str,
    job: &'static str,
    post_verified: bool,
    cleanup: Json,
}
impl State {
    /// Initial state permits no deletion, even if an unrelated object already exists under the fixed name.
    fn new() -> Self {
        Self {
            creation: "not_created",
            job: "unconfirmed",
            post_verified: false,
            cleanup: json!({"attempted":false,"job_checked":false,"ok":false,"deleted":false,"absence_confirmed":false,"reason":"not_created"}),
        }
    }
    /// An unfinished owned-object outcome remains uncertain after local close, which has no remote acknowledgment.
    fn ownership(&self) -> Json {
        json!({"creation":self.creation,"job":self.job,"remote_unknown":self.creation=="unconfirmed"||(self.creation=="confirmed"&&self.cleanup["absence_confirmed"]!=true)})
    }
}
/// Serialize fixed facts only, never message bytes, keys, object spelling or job identity.
fn receipt(steps: Vec<Json>, state: &State, close: Json, failure: Json, ok: bool) -> Json {
    json!({"version":1,"scenario":"queue","ok":ok,"steps":steps,"ownership":state.ownership(),"cleanup":state.cleanup,"close":close,"failure":failure})
}
/// Failure before opening cannot claim queue ownership or a cleanup attempt.
pub(super) fn early_failure(failure: Json) -> Json {
    receipt(
        vec![],
        &State::new(),
        json!({"attempted":false,"ok":false,"failure":null}),
        failure,
        false,
    )
}
/// CPF9801 is compared under the command converter, not opaque textCCSID metadata from a diagnostic envelope.
fn absent(raw: &CallReply, disposition: ReplyDisposition, expected: &[u8]) -> bool {
    raw.return_code() != 0
        && disposition == ReplyDisposition::Ready
        && raw.interpretation() == wire::Interpretation::Supported
        && raw.messages().any(|m| {
            matches!(
                m.format(),
                MessageFormat::Legacy | MessageFormat::Fields7 | MessageFormat::Fields26
            ) && m.interpretation() == wire::Interpretation::Supported
                && m.expose_field(1) == Some(expected)
        })
}
/// An existence success is preexisting, not absence; unknown diagnostic IDs must never authorize creation.
async fn absence(
    client: &mut CommandClient,
    steps: &mut Vec<Json>,
    label: &str,
    expected: &[u8],
) -> std::result::Result<bool, ()> {
    let operation = match client.run_command(CHECK.into(), MessageOption::All).await {
        Ok(r) => r,
        Err(e) => {
            rejected(steps, label, e);
            annotate(steps, None);
            return Err(());
        }
    };
    let yes = absent(operation.reply(), operation.disposition(), expected);
    raw_step(
        steps,
        label,
        operation.reply(),
        operation.disposition(),
        operation.delivery(),
    );
    annotate(steps, None);
    let row = steps.last_mut().unwrap();
    row["ok"] = json!(yes);
    row["typed"] = json!(if yes {
        "absent_confirmed"
    } else if operation.reply().return_code() == 0 {
        "preexisting"
    } else {
        "absence_unconfirmed"
    });
    Ok(yes)
}
/// A send acknowledges only its API call and returned dimensions; its returned key is not a guessed receive key.
async fn send(
    client: &mut CommandClient,
    steps: &mut Vec<Json>,
    parameters: Vec<Parameter>,
    cycle: usize,
) -> std::result::Result<(), ()> {
    let result = client
        .call_program(
            ProgramName::new(object("QMHSNDM").map_err(|_| ())?),
            parameters,
            MessageOption::All,
        )
        .await;
    let raw = terminal(steps, "send", result);
    annotate(steps, Some(cycle));
    let raw = raw?;
    let (Some(key), Some(api)) = (raw.reply().output(0), raw.reply().output(1)) else {
        return fail(steps, "interpretation_rejected");
    };
    if key.argument_index() != 8
        || key.actual_len() != Some(4)
        || api.argument_index() != 9
        || api.actual_len() != Some(8)
    {
        return fail(steps, "interpretation_rejected");
    }
    let mut bytes = Zeroizing::new([0u8; 8]);
    if api.copy_into(&mut bytes[..]).is_err() {
        return fail(steps, "interpretation_rejected");
    }
    let provided = u32::from_be_bytes(bytes[..4].try_into().unwrap());
    let available = u32::from_be_bytes(bytes[4..].try_into().unwrap());
    api_counts(steps, provided, available);
    if available != 0 {
        return fail(steps, "api_refusal");
    }
    Ok(())
}
/// The action's expected key validity is explicit; Remove has no usable reference key to compare.
enum KeyExpectation<'a> {
    Usable(Option<&'a MessageKey>),
    Invalidated,
}
/// One receive checks raw Data and usable-key semantics in RAM; no Text fallback or Remove-key normalization is performed.
async fn receive(
    client: &mut CommandClient,
    steps: &mut Vec<Json>,
    label: &str,
    cycle: Option<usize>,
    receive: ReceiveOptions,
    expected: Option<&[u8]>,
    key: KeyExpectation<'_>,
) -> std::result::Result<Option<MessageKey>, ()> {
    let result = client
        .receive_message(name().map_err(|_| ())?, receive)
        .await;
    let reply = match result {
        Ok(r) => r,
        Err(e) => {
            rejected(steps, label, e);
            annotate(steps, cycle);
            return Err(());
        }
    };
    let valid = raw_step(
        steps,
        label,
        reply.reply().reply(),
        reply.disposition(),
        reply.delivery(),
    );
    annotate(steps, cycle);
    if !valid {
        return Err(());
    }
    if let Some(error) = reply.reply().api_error() {
        api_counts(steps, error.provided, error.available);
    }
    let value = match reply.reply().value_result() {
        Ok(Some(value)) => value,
        _ => {
            fail(steps, "interpretation_rejected")?;
            return Err(());
        }
    };
    if value.is_api_failure() {
        fail(steps, "api_refusal")?;
    }
    steps.last_mut().unwrap()["empty"] = json!(value.is_empty());
    let Some(expected) = expected else {
        if value.is_empty() {
            return Ok(None);
        }
        fail(steps, "comparison_mismatch")?;
        return Err(());
    };
    let Some(message) = value.message() else {
        fail(steps, "comparison_mismatch")?;
        return Err(());
    };
    steps.last_mut().unwrap()["partial"] = json!(message.partial());
    if message.partial() || message.expose_part(Part::Data) != expected {
        fail(steps, "comparison_mismatch")?;
    }
    match (message.key(), key) {
        (ReturnedKey::Usable(actual), KeyExpectation::Usable(expected)) => {
            steps.last_mut().unwrap()["key_usable"] = json!(true);
            if expected.is_some_and(|key| key.expose() != actual.expose()) {
                fail(steps, "comparison_mismatch")?;
            }
            Ok(Some(actual.to_owned()))
        }
        (ReturnedKey::Invalidated, KeyExpectation::Invalidated) => {
            steps.last_mut().unwrap()["key_usable"] = json!(false);
            Ok(None)
        }
        _ => {
            fail(steps, "comparison_mismatch")?;
            Err(())
        }
    }
}
/// Mark uncertain creation before awaiting; only a complete supported successful terminal upgrades ownership.
async fn create(
    client: &mut CommandClient,
    steps: &mut Vec<Json>,
    state: &mut State,
) -> std::result::Result<(), ()> {
    state.creation = "unconfirmed";
    state.cleanup["reason"] = json!("create_unconfirmed");
    let result = client.run_command(CREATE.into(), MessageOption::All).await;
    if matches!(result, Err(OperationError::Input(_)))
        || matches!(result,Err(OperationError::Conversation(e)) if e.delivery()==Delivery::NotSent)
    {
        state.creation = "not_created";
        state.cleanup["reason"] = json!("not_created");
    }
    let result = terminal(steps, "create", result);
    annotate(steps, None);
    result?;
    state.creation = "confirmed";
    Ok(())
}
/// Fixed 29 main requests end before finally cleanup; host wait remains bounded by the unchanged local operation deadline.
async fn main_steps(
    client: &mut CommandClient,
    steps: &mut Vec<Json>,
    state: &mut State,
    baseline: &mut Option<Zeroizing<[u8; 42]>>,
    sends: Vec<Send>,
    identifier: &[u8],
) -> std::result::Result<(), ()> {
    let first = job(client, steps, "job_before").await;
    annotate(steps, None);
    *baseline = Some(first?);
    if !absence(client, steps, "absence_before_create", identifier).await? {
        state.cleanup["reason"] = json!(if steps.last().unwrap()["typed"] == "preexisting" {
            "preexisting"
        } else {
            "absence_unconfirmed"
        });
        return Err(());
    }
    create(client, steps, state).await?;
    let after = job(client, steps, "post_create_job").await;
    annotate(steps, None);
    let after = match after {
        Ok(value) => value,
        Err(()) => {
            state.cleanup["reason"] = json!("post_create_job_unconfirmed");
            return Err(());
        }
    };
    if baseline.as_ref().unwrap()[..] != after[..] {
        state.job = "mismatch";
        state.cleanup["reason"] = json!("post_create_job_unconfirmed");
        fail(steps, "comparison_mismatch")?;
    }
    state.job = "matched";
    state.post_verified = true;
    for (
        cycle,
        Send {
            parameters,
            expected,
        },
    ) in sends.into_iter().enumerate()
    {
        send(client, steps, parameters, cycle).await?;
        let same = receive(
            client,
            steps,
            "same",
            Some(cycle),
            options(
                Selector::Any,
                KeySelection::Absent,
                Action::Same,
                Wait::NoWait,
            )
            .map_err(|_| ())?,
            Some(expected.expose()),
            KeyExpectation::Usable(None),
        )
        .await?
        .ok_or(())?;
        receive(
            client,
            steps,
            "same_again",
            Some(cycle),
            options(
                Selector::Any,
                KeySelection::Absent,
                Action::Same,
                Wait::NoWait,
            )
            .map_err(|_| ())?,
            Some(expected.expose()),
            KeyExpectation::Usable(Some(&same)),
        )
        .await?;
        receive(
            client,
            steps,
            "old",
            Some(cycle),
            options(
                Selector::Any,
                KeySelection::Absent,
                Action::Old,
                Wait::NoWait,
            )
            .map_err(|_| ())?,
            Some(expected.expose()),
            KeyExpectation::Usable(Some(&same)),
        )
        .await?;
        receive(
            client,
            steps,
            "any_empty",
            Some(cycle),
            options(
                Selector::Any,
                KeySelection::Absent,
                Action::Same,
                Wait::NoWait,
            )
            .map_err(|_| ())?,
            None,
            KeyExpectation::Usable(None),
        )
        .await?;
        receive(
            client,
            steps,
            "first_same",
            Some(cycle),
            options(
                Selector::First,
                KeySelection::Absent,
                Action::Same,
                Wait::NoWait,
            )
            .map_err(|_| ())?,
            Some(expected.expose()),
            KeyExpectation::Usable(Some(&same)),
        )
        .await?;
        receive(
            client,
            steps,
            "remove",
            Some(cycle),
            options(
                Selector::Any,
                KeySelection::Bytes(same),
                Action::Remove,
                Wait::NoWait,
            )
            .map_err(|_| ())?,
            Some(expected.expose()),
            KeyExpectation::Invalidated,
        )
        .await?;
        receive(
            client,
            steps,
            "empty_after_remove",
            Some(cycle),
            options(
                Selector::Any,
                KeySelection::Absent,
                Action::Same,
                Wait::NoWait,
            )
            .map_err(|_| ())?,
            None,
            KeyExpectation::Usable(None),
        )
        .await?;
    }
    let began = Instant::now();
    let result = receive(
        client,
        steps,
        "wait_empty",
        None,
        options(
            Selector::Any,
            KeySelection::Absent,
            Action::Same,
            Wait::Seconds(1),
        )
        .map_err(|_| ())?,
        None,
        KeyExpectation::Usable(None),
    )
    .await;
    let elapsed = began.elapsed().as_millis();
    steps.last_mut().unwrap()["elapsed_ms"] = json!(u64::try_from(elapsed).unwrap_or(u64::MAX));
    result?;
    if !(900..=6000).contains(&elapsed) {
        fail(steps, "comparison_mismatch")?;
    }
    Ok(())
}
/// Only a confirmed creation and two matching job observations permit one deletion on this same live conversation.
async fn cleanup(
    client: &mut CommandClient,
    steps: &mut Vec<Json>,
    state: &mut State,
    baseline: Option<&Zeroizing<[u8; 42]>>,
    identifier: &[u8],
) {
    if state.creation != "confirmed" {
        return;
    }
    if !state.post_verified {
        state.cleanup["reason"] = json!("post_create_job_unconfirmed");
        return;
    }
    if client.is_closed() {
        state.cleanup["reason"] = json!("conversation_closed");
        return;
    }
    state.cleanup["job_checked"] = json!(true);
    let current = job(client, steps, "pre_cleanup_job").await;
    annotate(steps, None);
    let good = matches!(current,Ok(ref value)if baseline.is_some_and(|base|base[..]==value[..]));
    if !good {
        state.job = if current.is_ok() {
            "mismatch"
        } else {
            "unconfirmed"
        };
        state.cleanup["reason"] = json!("pre_cleanup_job_unconfirmed");
        if current.is_ok() {
            let _ = fail(steps, "comparison_mismatch");
        }
        return;
    }
    state.cleanup["attempted"] = json!(true);
    state.cleanup["reason"] = json!("delete_unconfirmed");
    let result = client.run_command(DELETE.into(), MessageOption::All).await;
    let result = terminal(steps, "delete", result);
    annotate(steps, None);
    if result.is_err() {
        return;
    }
    state.cleanup["deleted"] = json!(true);
    match absence(client, steps, "absence_after_delete", identifier).await {
        Ok(true) => {
            state.cleanup["absence_confirmed"] = json!(true);
            state.cleanup["ok"] = json!(true);
            state.cleanup["reason"] = json!("completed");
        }
        _ => state.cleanup["reason"] = json!("absence_unconfirmed"),
    }
}
/// Handled main failure still reaches safe finally cleanup; broken/cancelled conversations never spawn a replacement cleanup owner.
pub(super) async fn run(mut client: CommandClient) -> (Json, u8) {
    let mut state = State::new();
    let mut steps = Vec::with_capacity(32);
    let mut baseline = None;
    let caps = client
        .metadata()
        .and_then(|m| m.attributes().capabilities(m.authenticated_version()));
    let prepared = caps
        .ok_or(ErrorKind::UnsupportedCcsid.into())
        .and_then(inputs);
    let (completed, identifier) = match prepared {
        Ok(Inputs { sends, absence }) => {
            let result = main_steps(
                &mut client,
                &mut steps,
                &mut state,
                &mut baseline,
                sends,
                absence.expose(),
            )
            .await;
            (result.is_ok(), Some(absence))
        }
        Err(_) => {
            let _ = local(&mut steps, "admission");
            annotate(&mut steps, None);
            (false, None)
        }
    };
    if let Some(identifier) = identifier {
        cleanup(
            &mut client,
            &mut steps,
            &mut state,
            baseline.as_ref(),
            identifier.expose(),
        )
        .await;
    }
    let (close, closed) = if client.is_closed() {
        (json!({"attempted":false,"ok":false,"failure":null}), false)
    } else {
        match client.close().await {
            Ok(()) => (json!({"attempted":true,"ok":true,"failure":null}), true),
            Err(e) => (
                json!({"attempted":true,"ok":false,"failure":support::failure(e)}),
                false,
            ),
        }
    };
    let ok = completed && state.cleanup["ok"] == true && closed;
    (
        receipt(steps, &state, close, Json::Null, ok),
        if ok { 0 } else { 1 },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn queue_output_reservation_covers_all_steps_nullable_fields_and_cleanup_states() {
        let maximum = maximum_receipt();
        let size = support::count(&maximum).unwrap();
        assert_eq!(maximum["steps"].as_array().unwrap().len(), 32);
        assert!(size <= support::OUTPUT_LIMIT);
        let bound = support::count(&maximum["steps"][0]).unwrap();
        for label in [
            "job_before",
            "absence_before_create",
            "create",
            "post_create_job",
            "send",
            "same",
            "same_again",
            "old",
            "any_empty",
            "first_same",
            "remove",
            "empty_after_remove",
            "wait_empty",
            "pre_cleanup_job",
            "delete",
            "absence_after_delete",
        ] {
            for cycle in [None, Some(0), Some(2)] {
                let mut rows = vec![step_row(label)];
                annotate(&mut rows, cycle);
                let row = &mut rows[0];
                row["wire_return_code"] = json!(u16::MAX);
                row["typed"] = json!("interpretation_rejected");
                row["disposition"] = json!("closed");
                row["delivery"] = json!("reply_received");
                row["api_provided"] = json!(u32::MAX);
                row["api_available"] = json!(u32::MAX);
                row["empty"] = json!(false);
                row["partial"] = json!(false);
                row["key_usable"] = json!(false);
                row["elapsed_ms"] = json!(u64::MAX);
                row["failure"] = support::maximum_failure();
                assert!(support::count(row).unwrap() <= bound);
            }
        }
        for reason in [
            "not_created",
            "preexisting",
            "absence_unconfirmed",
            "create_unconfirmed",
            "post_create_job_unconfirmed",
            "conversation_closed",
            "pre_cleanup_job_unconfirmed",
            "delete_unconfirmed",
            "completed",
        ] {
            let mut cleanup = State::new().cleanup;
            cleanup["reason"] = json!(reason);
            assert!(
                support::count(&cleanup).unwrap() <= support::count(&maximum["cleanup"]).unwrap()
            );
        }
        let output = support::reserve_output(size).unwrap();
        assert_eq!(support::encode(&maximum, output).unwrap().len(), size);
    }
}
