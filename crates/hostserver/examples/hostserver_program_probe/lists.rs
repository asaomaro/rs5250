//! The fixed QGY verification exposes only stage outcomes and counts. Credentials identify the sole profile query.
use super::support;
use serde_json::{Value, json};
use ts5250_hostserver::{
    client::{
        CommandClient, ListCleanup, ListCompletion, ListFailure, ListFailureKind, ListResult,
    },
    lists::{
        JobInformation, JobQuery, ListOptions, NameSelection, ObjectLibraries, ObjectQuery,
        UserQuery, UserSelection,
    },
    program::{error::Result, names::ObjectName},
};

pub(super) const RECEIPT_CAP: usize = 4096;
const LIBRARY: &str = "QSYS";
const KIND: &str = "PGM";
const EXACT_OBJECT: &str = "QGYCLST";
const PREFIX: &str = "QGY";
const ABSENT_OBJECT: &str = "ZZQGYZTEST";

pub(super) struct Requests {
    exact: ObjectQuery,
    prefix: ObjectQuery,
    absent: ObjectQuery,
    own_profile: ObjectName,
    expected_profile: ObjectName,
    one: ListOptions,
    two_pages: ListOptions,
}
impl Requests {
    /// All names and caps are admitted before opening or authenticating a socket.
    pub(super) fn new(profile: &str) -> Result<Self> {
        Ok(Self {
            exact: object(NameSelection::Exact(ObjectName::new(EXACT_OBJECT)?))?,
            prefix: object(NameSelection::Prefix(ObjectName::new(PREFIX)?))?,
            absent: object(NameSelection::Exact(ObjectName::new(ABSENT_OBJECT)?))?,
            own_profile: ObjectName::new(profile)?,
            expected_profile: ObjectName::new(profile)?,
            one: ListOptions::new(1, 1)?,
            two_pages: ListOptions::new(2, 1)?,
        })
    }
}

fn object(name: NameSelection) -> Result<ObjectQuery> {
    Ok(ObjectQuery {
        name,
        libraries: ObjectLibraries::Named(ObjectName::new(LIBRARY)?),
        object_type: Some(ObjectName::new(KIND)?),
    })
}

pub(super) fn early_failure(error: Value) -> Value {
    report(Vec::new(), None, error)
}

fn report(steps: Vec<Value>, close: Option<bool>, failure: Value) -> Value {
    let ok = close == Some(true);
    json!({"version": 1, "scenario": "lists", "ok": ok, "steps": steps, "close": close, "failure": failure})
}

fn terminal(failure: &ListFailure) -> Value {
    let kind = match failure.kind() {
        ListFailureKind::Operation(_) => "operation",
        ListFailureKind::ProgramRefused { .. } => "program_refused",
        ListFailureKind::ApiRefused => "api_refused",
        ListFailureKind::InvalidResponse(_) => "invalid_response",
        ListFailureKind::WorkLimit => "work_limit",
    };
    json!({
        "kind": kind,
        "delivery": support::delivery_name(failure.delivery()),
        "wire_return_code": failure.reply().map(|reply| reply.return_code()),
    })
}

fn step<T>(label: &str, list: &ListResult<T>, valid: bool, ready: bool) -> Value {
    let (completion, failure) = match &list.completion {
        ListCompletion::Complete => ("complete", Value::Null),
        ListCompletion::MaxEntries { .. } => ("max_entries", Value::Null),
        ListCompletion::Failed(failure) => ("failed", terminal(failure)),
    };
    let cleanup = match &list.cleanup {
        ListCleanup::NoList => "no_list",
        ListCleanup::Acknowledged => "acknowledged",
        ListCleanup::Failed(_) => "failed",
        ListCleanup::Unknown(_) => "unknown",
    };
    let ok = valid && ready && cleanup == "acknowledged" && completion != "failed";
    json!({
        "step": label, "ok": ok, "entries": list.entries.len(),
        "completion": completion, "cleanup": cleanup, "ready": ready, "failure": failure,
    })
}

fn append(steps: &mut Vec<Value>, row: Value) -> bool {
    let ok = row["ok"] == true;
    steps.push(row);
    ok
}

/// One authenticated conversation verifies the named object, two pages, own profile and job, and an empty list.
pub(super) async fn run(mut client: CommandClient, requests: Requests) -> (Value, u8) {
    let mut steps = Vec::with_capacity(5);
    let list = client.list_objects(requests.exact, requests.one).await;
    let valid = matches!(list.completion, ListCompletion::Complete)
        && matches!(list.entries.as_slice(), [entry]
            if entry.name.expose() == EXACT_OBJECT
                && entry.library.expose() == LIBRARY
                && entry.object_type.expose() == KIND);
    if !append(
        &mut steps,
        step("object", &list, valid, !client.is_closed()),
    ) {
        return (report(steps, None, Value::Null), 1);
    }

    let list = client
        .list_objects(requests.prefix, requests.two_pages)
        .await;
    let valid = matches!(list.entries.as_slice(), [first, second]
        if first.name.expose() != second.name.expose()
            && [first, second].iter().all(|entry|
                entry.name.expose().starts_with(PREFIX)
                    && entry.library.expose() == LIBRARY
                    && entry.object_type.expose() == KIND));
    if !append(&mut steps, step("pages", &list, valid, !client.is_closed())) {
        return (report(steps, None, Value::Null), 1);
    }

    let query = UserQuery {
        name: NameSelection::Exact(requests.own_profile),
        selection: UserSelection::All,
    };
    let list = client.list_users(query, requests.one).await;
    let valid = matches!(list.completion, ListCompletion::Complete)
        && matches!(list.entries.as_slice(), [entry]
            if entry.name().expose() == requests.expected_profile.expose());
    if !append(
        &mut steps,
        step("profile", &list, valid, !client.is_closed()),
    ) {
        return (report(steps, None, Value::Null), 1);
    }

    let list = client.list_jobs(JobQuery::Current, requests.one).await;
    let valid = matches!(list.completion, ListCompletion::Complete)
        && matches!(list.entries.as_slice(), [entry]
            if matches!(entry.information, JobInformation::Available { status: Some(_), .. }));
    if !append(
        &mut steps,
        step("current_job", &list, valid, !client.is_closed()),
    ) {
        return (report(steps, None, Value::Null), 1);
    }

    let list = client.list_objects(requests.absent, requests.one).await;
    let valid = matches!(list.completion, ListCompletion::Complete) && list.entries.is_empty();
    if !append(&mut steps, step("empty", &list, valid, !client.is_closed())) {
        return (report(steps, None, Value::Null), 1);
    }

    match client.close().await {
        Ok(()) => (report(steps, Some(true), Value::Null), 0),
        Err(error) => (report(steps, Some(false), support::failure(error)), 1),
    }
}
