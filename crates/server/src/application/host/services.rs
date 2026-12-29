//! Authenticated IBM i Host Server service endpoints (`/api/host/{command,lists,sql,ifs,spool,dtaq}/*`).
use super::{
    Api, ApiError, HostApiError, base64, execute_host_op,
    ops::{HostCredentials, PortOverrides, build_client, resolve_timeout},
    settings,
};
use crate::{application::access::Access, settings::Identifier};
use axum::{
    Extension,
    extract::{Request, State},
    http::StatusCode,
    response::Response,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::num::NonZeroU32;
use ts5250_hostserver::{
    client::{
        CommandClient, CommandOptions, DataQueueClient, DataQueueMutationOutcome, DataQueueOptions,
        IfsClient, IfsContentTag, IfsOptions, IfsReadEnd, ListCleanup, ListCompletion, PrintClient,
        PrintOptions, ReplyDisposition, SpoolCleanup, SpoolTransferEnd,
        database::{
            Database, DatabaseOptions, Deadline, ExecutionOutcome, FetchState, LobTokenRef,
            OutputLobToken, ResultCell, UpdateCount,
        },
    },
    data_queue::{
        DataQueueKey, DataQueueName, DataQueueOrder, DataQueueRead, DataQueueSearch,
        DataQueueSelector, DataQueueWait,
    },
    database::{
        attributes::CommitmentControl,
        cell::CellRef,
        format::MetadataRecordRef,
        limits::{DatabaseLimits, RetainedLedger, WorkBudget},
        lob::{LobLength, LobOffset, LobRange, LobUnit},
        request::{SqlText, StatementKind, TextMode},
        value::ValueRef,
    },
    handshake::Service,
    ifs::{IfsListOptions, IfsObjectKind, IfsPageEnd, IfsPath, IfsReadOptions, IfsTextOptions},
    lists::{
        JobFilter, JobInformation, JobNumber, JobQuery, JobStatus, JobType, ListOptions,
        Membership, NameSelection, ObjectLibraries, ObjectQuery, ProfileKind, UserQuery,
        UserSelection,
    },
    program::{
        limits::{Budget, ProgramLimits},
        names::ObjectName,
        values::{Padding, Value as ProgramValue, ValueType},
        wire::MessageOption,
    },
    secret::SecretBytes,
    spool::{
        SpoolCreatedAt, SpoolForm, SpoolId, SpoolQuery, SpoolQueue, SpoolReadOptions, SpoolStatus,
        SpoolText, SpoolUsers,
    },
};

const DEFAULT_LIST_MAX_ENTRIES: usize = 200;
const MAX_LIST_ENTRIES: usize = 1000;
const DEFAULT_LIST_PAGE_SIZE: usize = 100;
const MAX_LIST_PAGE_SIZE: usize = 128;
const DEFAULT_SQL_MAX_ROWS: usize = 200;
const MAX_SQL_ROWS: usize = 1000;
const DEFAULT_SQL_CCSID: u16 = 1208;
const DEFAULT_READ_MAX_BYTES: usize = 64 * 1024;
const MAX_READ_BYTES: usize = 256 * 1024;
const MAX_DTAQ_WAIT_SECONDS: u32 = 60;
const MAX_LOB_READ_BYTES: usize = 256 * 1024;
const SQL_EXTENDED_TEXT_THRESHOLD: usize = 2000;
const MAX_DTAQ_ENTRY_BYTES: usize = 64 * 1024;
const MAX_DTAQ_KEY_BYTES: usize = 256;
const DEFAULT_DTAQ_CCSID: u32 = 37;

// ---------------------------------------------------------------------------
// 3. POST /api/host/command
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CommandRequest {
    system: Identifier,
    #[serde(default, deserialize_with = "crate::settings::deserialize_object")]
    selection: settings::Selection,
    #[serde(default)]
    ports: Option<PortOverrides>,
    timeout_ms: Option<u64>,
    credentials: HostCredentials,
    command: String,
    #[serde(default)]
    message_option: Option<CommandMessageOption>,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum CommandMessageOption {
    None,
    Last,
    All,
}

#[derive(Serialize)]
struct CommandMessageView {
    code_point: u16,
    severity: Option<u32>,
    field_count: usize,
    fields_base64: Vec<String>,
}

#[derive(Serialize)]
struct CommandResponse {
    return_code: u16,
    disposition: &'static str,
    messages: Vec<CommandMessageView>,
}

pub(in crate::application) async fn command(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    request: Request,
) -> Response {
    execute_host_op(
        api,
        access,
        request,
        |req: &CommandRequest| {
            let _ = resolve_timeout(req.timeout_ms)?;
            if req.command.is_empty() {
                return Err(ApiError::BadRequest.into());
            }
            let use_stored = req.credentials.validate()?;
            Ok((req.system.clone(), req.selection.clone(), use_stored))
        },
        |req, target| async move {
            let timeout = resolve_timeout(req.timeout_ms)?;
            let client =
                build_client(&target, req.ports.as_ref(), Some(Service::Command), timeout)?;
            let credentials = req.credentials.into_credentials(target.stored_password)?;
            let conn = client.connect(Service::Command, credentials, None).await?;
            let options = CommandOptions::default()
                .with_timeout(timeout)
                .map_err(|_| ApiError::BadRequest)?;
            let mut cmd = CommandClient::open(conn, options).await?;
            let msg_opt = match req.message_option {
                None | Some(CommandMessageOption::All) => MessageOption::All,
                Some(CommandMessageOption::None) => MessageOption::None,
                Some(CommandMessageOption::Last) => MessageOption::Last,
            };
            let reply = cmd.run_command(req.command, msg_opt).await?;
            let disposition = match reply.disposition() {
                ReplyDisposition::Ready => "ready",
                ReplyDisposition::Closed => "closed",
            };
            let return_code = reply.reply().return_code();
            let messages = reply
                .reply()
                .messages()
                .map(|m| {
                    let fields_base64 = (0..m.field_count())
                        .filter_map(|i| m.expose_field(i))
                        .map(base64::encode)
                        .collect();
                    CommandMessageView {
                        code_point: m.code_point(),
                        severity: m.severity(),
                        field_count: m.field_count(),
                        fields_base64,
                    }
                })
                .collect();
            if !cmd.is_closed() {
                let _ = cmd.close().await;
            }
            Ok(CommandResponse {
                return_code,
                disposition,
                messages,
            })
        },
    )
    .await
}

// ---------------------------------------------------------------------------
// 4–7. POST /api/host/lists/{objects,users,jobs,spools}
// ---------------------------------------------------------------------------

fn parse_list_options(
    max_entries: Option<usize>,
    page_size: Option<usize>,
) -> Result<ListOptions, HostApiError> {
    let max_entries = max_entries.unwrap_or(DEFAULT_LIST_MAX_ENTRIES);
    let page_size = page_size.unwrap_or(DEFAULT_LIST_PAGE_SIZE);
    if max_entries == 0
        || max_entries > MAX_LIST_ENTRIES
        || page_size == 0
        || page_size > MAX_LIST_PAGE_SIZE
    {
        return Err(ApiError::BadRequest.into());
    }
    ListOptions::new(max_entries, page_size).map_err(|_| ApiError::BadRequest.into())
}

fn parse_name_selection(value: Option<&str>) -> Result<NameSelection, HostApiError> {
    match value {
        None | Some("*ALL") => Ok(NameSelection::All),
        Some(raw) if raw.ends_with('*') && raw.len() > 1 => {
            let prefix = &raw[..raw.len() - 1];
            Ok(NameSelection::Prefix(
                ObjectName::new(prefix).map_err(|_| ApiError::BadRequest)?,
            ))
        }
        Some(raw) => Ok(NameSelection::Exact(
            ObjectName::new(raw).map_err(|_| ApiError::BadRequest)?,
        )),
    }
}

fn list_completion_label(
    completion: ListCompletion,
) -> Result<(&'static str, Option<usize>), HostApiError> {
    match completion {
        ListCompletion::Complete => Ok(("complete", None)),
        ListCompletion::MaxEntries { host_total } => Ok(("max_entries", Some(host_total))),
        ListCompletion::Failed(failure) => Err(HostApiError::from(failure)),
    }
}

fn list_cleanup_label(cleanup: &ListCleanup) -> &'static str {
    match cleanup {
        ListCleanup::NoList => "no_list",
        ListCleanup::Acknowledged => "acknowledged",
        ListCleanup::Failed(_) => "failed",
        ListCleanup::Unknown(_) => "unknown",
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListObjectsRequest {
    system: Identifier,
    #[serde(default, deserialize_with = "crate::settings::deserialize_object")]
    selection: settings::Selection,
    #[serde(default)]
    ports: Option<PortOverrides>,
    timeout_ms: Option<u64>,
    credentials: HostCredentials,
    library: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    object_type: Option<String>,
    #[serde(default)]
    max_entries: Option<usize>,
    #[serde(default)]
    page_size: Option<usize>,
}

#[derive(Serialize)]
struct ObjectEntryView {
    name: String,
    library: String,
    object_type: String,
}

#[derive(Serialize)]
struct ListResponse<T> {
    entries: Vec<T>,
    completion: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    host_total: Option<usize>,
    cleanup: &'static str,
}

pub(in crate::application) async fn list_objects(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    request: Request,
) -> Response {
    execute_host_op(
        api,
        access,
        request,
        |req: &ListObjectsRequest| {
            let _ = resolve_timeout(req.timeout_ms)?;
            let _ = parse_list_options(req.max_entries, req.page_size)?;
            let _ = parse_name_selection(req.name.as_deref())?;
            if req.library != "*LIBL" {
                ObjectName::new(&req.library).map_err(|_| ApiError::BadRequest)?;
            }
            if let Some(ty) = req.object_type.as_deref() {
                let cleaned = ty.strip_prefix('*').unwrap_or(ty);
                if cleaned != "ALL" {
                    ObjectName::new(cleaned).map_err(|_| ApiError::BadRequest)?;
                }
            }
            let use_stored = req.credentials.validate()?;
            Ok((req.system.clone(), req.selection.clone(), use_stored))
        },
        |req, target| async move {
            let timeout = resolve_timeout(req.timeout_ms)?;
            let list_opts = parse_list_options(req.max_entries, req.page_size)?;
            let libraries = if req.library == "*LIBL" {
                ObjectLibraries::LibraryList
            } else {
                ObjectLibraries::Named(
                    ObjectName::new(&req.library).map_err(|_| ApiError::BadRequest)?,
                )
            };
            let object_type = match req.object_type.as_deref() {
                None => None,
                Some(ty) => {
                    let cleaned = ty.strip_prefix('*').unwrap_or(ty);
                    if cleaned == "ALL" {
                        None
                    } else {
                        Some(ObjectName::new(cleaned).map_err(|_| ApiError::BadRequest)?)
                    }
                }
            };
            let query = ObjectQuery {
                name: parse_name_selection(req.name.as_deref())?,
                libraries,
                object_type,
            };
            let client =
                build_client(&target, req.ports.as_ref(), Some(Service::Command), timeout)?;
            let credentials = req.credentials.into_credentials(target.stored_password)?;
            let conn = client.connect(Service::Command, credentials, None).await?;
            let options = CommandOptions::default()
                .with_timeout(timeout)
                .map_err(|_| ApiError::BadRequest)?;
            let mut cmd = CommandClient::open(conn, options).await?;
            let result = cmd.list_objects(query, list_opts).await;
            if !cmd.is_closed() {
                let _ = cmd.close().await;
            }
            let cleanup = list_cleanup_label(&result.cleanup);
            let (completion, host_total) = list_completion_label(result.completion)?;
            let entries = result
                .entries
                .into_iter()
                .map(|e| ObjectEntryView {
                    name: e.name.expose().to_owned(),
                    library: e.library.expose().to_owned(),
                    object_type: e.object_type.expose().to_owned(),
                })
                .collect();
            Ok(ListResponse {
                entries,
                completion,
                host_total,
                cleanup,
            })
        },
    )
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListUsersRequest {
    system: Identifier,
    #[serde(default, deserialize_with = "crate::settings::deserialize_object")]
    selection: settings::Selection,
    #[serde(default)]
    ports: Option<PortOverrides>,
    timeout_ms: Option<u64>,
    credentials: HostCredentials,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    kind: Option<UserSelectionKind>,
    #[serde(default)]
    group: Option<String>,
    #[serde(default)]
    max_entries: Option<usize>,
    #[serde(default)]
    page_size: Option<usize>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum UserSelectionKind {
    All,
    Users,
    Groups,
    Members,
    NoGroup,
}

#[derive(Serialize)]
struct UserEntryView {
    profile: String,
    kind: &'static str,
    has_members: bool,
    description: String,
    groups: Vec<String>,
}

fn build_user_selection(
    kind: Option<UserSelectionKind>,
    group: Option<&str>,
) -> Result<UserSelection, HostApiError> {
    match (kind.unwrap_or(UserSelectionKind::All), group) {
        (UserSelectionKind::All, None) => Ok(UserSelection::All),
        (UserSelectionKind::Users, None) => Ok(UserSelection::Users),
        (UserSelectionKind::Groups, None) => Ok(UserSelection::Groups),
        (UserSelectionKind::NoGroup, None) => Ok(UserSelection::Members(Membership::NoGroup)),
        (UserSelectionKind::Members, Some(grp)) => Ok(UserSelection::Members(Membership::Group(
            ObjectName::new(grp).map_err(|_| ApiError::BadRequest)?,
        ))),
        _ => Err(ApiError::BadRequest.into()),
    }
}

pub(in crate::application) async fn list_users(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    request: Request,
) -> Response {
    execute_host_op(
        api,
        access,
        request,
        |req: &ListUsersRequest| {
            let _ = resolve_timeout(req.timeout_ms)?;
            let _ = parse_list_options(req.max_entries, req.page_size)?;
            let _ = parse_name_selection(req.name.as_deref())?;
            let _ = build_user_selection(req.kind, req.group.as_deref())?;
            let use_stored = req.credentials.validate()?;
            Ok((req.system.clone(), req.selection.clone(), use_stored))
        },
        |req, target| async move {
            let timeout = resolve_timeout(req.timeout_ms)?;
            let list_opts = parse_list_options(req.max_entries, req.page_size)?;
            let query = UserQuery {
                name: parse_name_selection(req.name.as_deref())?,
                selection: build_user_selection(req.kind, req.group.as_deref())?,
            };
            let client =
                build_client(&target, req.ports.as_ref(), Some(Service::Command), timeout)?;
            let credentials = req.credentials.into_credentials(target.stored_password)?;
            let conn = client.connect(Service::Command, credentials, None).await?;
            let options = CommandOptions::default()
                .with_timeout(timeout)
                .map_err(|_| ApiError::BadRequest)?;
            let mut cmd = CommandClient::open(conn, options).await?;
            let result = cmd.list_users(query, list_opts).await;
            if !cmd.is_closed() {
                let _ = cmd.close().await;
            }
            let cleanup = list_cleanup_label(&result.cleanup);
            let (completion, host_total) = list_completion_label(result.completion)?;
            let entries = result
                .entries
                .into_iter()
                .map(|e| UserEntryView {
                    profile: e.name().expose().to_owned(),
                    kind: match e.kind() {
                        ProfileKind::User => "user",
                        ProfileKind::Group => "group",
                    },
                    has_members: e.has_members(),
                    description: e.description().to_owned(),
                    groups: e.groups().iter().map(|g| g.expose().to_owned()).collect(),
                })
                .collect();
            Ok(ListResponse {
                entries,
                completion,
                host_total,
                cleanup,
            })
        },
    )
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListJobsRequest {
    system: Identifier,
    #[serde(default, deserialize_with = "crate::settings::deserialize_object")]
    selection: settings::Selection,
    #[serde(default)]
    ports: Option<PortOverrides>,
    timeout_ms: Option<u64>,
    credentials: HostCredentials,
    #[serde(default)]
    current: bool,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    user: Option<String>,
    #[serde(default)]
    number: Option<String>,
    #[serde(default)]
    job_type: Option<JobTypeParam>,
    #[serde(default)]
    max_entries: Option<usize>,
    #[serde(default)]
    page_size: Option<usize>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum JobTypeParam {
    Autostart,
    Batch,
    Interactive,
    SubsystemMonitor,
    SpooledReader,
    System,
    SpooledWriter,
    StartControlProgram,
}

impl From<JobTypeParam> for JobType {
    fn from(value: JobTypeParam) -> Self {
        match value {
            JobTypeParam::Autostart => Self::Autostart,
            JobTypeParam::Batch => Self::Batch,
            JobTypeParam::Interactive => Self::Interactive,
            JobTypeParam::SubsystemMonitor => Self::SubsystemMonitor,
            JobTypeParam::SpooledReader => Self::SpooledReader,
            JobTypeParam::System => Self::System,
            JobTypeParam::SpooledWriter => Self::SpooledWriter,
            JobTypeParam::StartControlProgram => Self::StartControlProgram,
        }
    }
}

#[derive(Serialize)]
struct JobEntryView {
    name: String,
    user: String,
    number: String,
    status: Option<&'static str>,
    job_type: Option<&'static str>,
    subtype: Option<String>,
}

fn build_job_query(req: &ListJobsRequest) -> Result<JobQuery, HostApiError> {
    if req.current {
        if req.name.is_some()
            || req.user.is_some()
            || req.number.is_some()
            || req.job_type.is_some()
        {
            return Err(ApiError::BadRequest.into());
        }
        return Ok(JobQuery::Current);
    }
    let number = match req.number.as_deref() {
        None => None,
        Some(n) => Some(JobNumber::new(n).map_err(|_| ApiError::BadRequest)?),
    };
    Ok(JobQuery::Matching(JobFilter {
        name: parse_name_selection(req.name.as_deref())?,
        user: parse_name_selection(req.user.as_deref())?,
        number,
        job_type: req.job_type.map(JobType::from),
    }))
}

pub(in crate::application) async fn list_jobs(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    request: Request,
) -> Response {
    execute_host_op(
        api,
        access,
        request,
        |req: &ListJobsRequest| {
            let _ = resolve_timeout(req.timeout_ms)?;
            let _ = parse_list_options(req.max_entries, req.page_size)?;
            let _ = build_job_query(req)?;
            let use_stored = req.credentials.validate()?;
            Ok((req.system.clone(), req.selection.clone(), use_stored))
        },
        |req, target| async move {
            let timeout = resolve_timeout(req.timeout_ms)?;
            let list_opts = parse_list_options(req.max_entries, req.page_size)?;
            let query = build_job_query(&req)?;
            let client =
                build_client(&target, req.ports.as_ref(), Some(Service::Command), timeout)?;
            let credentials = req.credentials.into_credentials(target.stored_password)?;
            let conn = client.connect(Service::Command, credentials, None).await?;
            let options = CommandOptions::default()
                .with_timeout(timeout)
                .map_err(|_| ApiError::BadRequest)?;
            let mut cmd = CommandClient::open(conn, options).await?;
            let result = cmd.list_jobs(query, list_opts).await;
            if !cmd.is_closed() {
                let _ = cmd.close().await;
            }
            let cleanup = list_cleanup_label(&result.cleanup);
            let (completion, host_total) = list_completion_label(result.completion)?;
            let entries = result
                .entries
                .into_iter()
                .map(|e| {
                    let (status, job_type, subtype) = match e.information {
                        JobInformation::Unavailable => (None, None, None),
                        JobInformation::Available {
                            status,
                            job_type,
                            subtype,
                        } => (
                            status.map(|s| match s {
                                JobStatus::Active => "active",
                                JobStatus::JobQueue => "job_queue",
                                JobStatus::OutputQueue => "output_queue",
                            }),
                            job_type.map(|t| match t {
                                JobType::Autostart => "autostart",
                                JobType::Batch => "batch",
                                JobType::Interactive => "interactive",
                                JobType::SubsystemMonitor => "subsystem_monitor",
                                JobType::SpooledReader => "spooled_reader",
                                JobType::System => "system",
                                JobType::SpooledWriter => "spooled_writer",
                                JobType::StartControlProgram => "start_control_program",
                            }),
                            subtype.map(|c| c.to_string()),
                        ),
                    };
                    JobEntryView {
                        name: e.name.expose().to_owned(),
                        user: e.user.expose().to_owned(),
                        number: e.number.expose().to_owned(),
                        status,
                        job_type,
                        subtype,
                    }
                })
                .collect();
            Ok(ListResponse {
                entries,
                completion,
                host_total,
                cleanup,
            })
        },
    )
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListSpoolsRequest {
    system: Identifier,
    #[serde(default, deserialize_with = "crate::settings::deserialize_object")]
    selection: settings::Selection,
    #[serde(default)]
    ports: Option<PortOverrides>,
    timeout_ms: Option<u64>,
    credentials: HostCredentials,
    #[serde(default)]
    user: Option<String>,
    #[serde(default)]
    output_queue: Option<String>,
    #[serde(default)]
    output_queue_library: Option<String>,
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    form_type: Option<String>,
    #[serde(default)]
    user_data: Option<String>,
    #[serde(default)]
    max_entries: Option<usize>,
    #[serde(default)]
    page_size: Option<usize>,
}

#[derive(Serialize)]
struct SpoolEntryView {
    name: String,
    spool_number: i32,
    job_name: String,
    job_user: String,
    job_number: String,
    system_name: String,
    created_date: String,
    created_time: String,
    status: String,
    total_pages: i32,
    size_bytes: u64,
    output_queue: String,
    output_queue_library: String,
    user_data: String,
    form_type: String,
}

fn parse_spool_status_filter(value: Option<&str>) -> Result<Option<SpoolStatus>, HostApiError> {
    let Some(raw) = value.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let normalized = raw.strip_prefix('*').unwrap_or(raw).to_ascii_lowercase();
    match normalized.as_str() {
        "all" => Ok(None),
        "ready" | "rdy" => Ok(Some(SpoolStatus::Ready)),
        "open" | "opn" => Ok(Some(SpoolStatus::Open)),
        "closed" | "clo" => Ok(Some(SpoolStatus::Closed)),
        "saved" | "sav" => Ok(Some(SpoolStatus::Saved)),
        "writing" | "wtr" => Ok(Some(SpoolStatus::Writing)),
        "held" | "hld" => Ok(Some(SpoolStatus::Held)),
        "message" | "message_waiting" | "msgw" => Ok(Some(SpoolStatus::MessageWaiting)),
        "pending" | "pnd" => Ok(Some(SpoolStatus::Pending)),
        "printer" | "printing" | "prt" => Ok(Some(SpoolStatus::Printing)),
        "finished" | "fin" => Ok(Some(SpoolStatus::Finished)),
        "sending" | "snd" => Ok(Some(SpoolStatus::Sending)),
        "deferred" | "dfr" => Ok(Some(SpoolStatus::Deferred)),
        _ => Err(ApiError::BadRequest.into()),
    }
}

fn build_spool_query(req: &ListSpoolsRequest) -> Result<SpoolQuery, HostApiError> {
    let users = match req.user.as_deref() {
        None | Some("*CURRENT") => SpoolUsers::Current,
        Some("*ALL") => SpoolUsers::All,
        Some(name) => SpoolUsers::Named(ObjectName::new(name).map_err(|_| ApiError::BadRequest)?),
    };
    let queue = match (
        req.output_queue.as_deref(),
        req.output_queue_library.as_deref(),
    ) {
        (None, None) => None,
        (Some(q), Some(lib)) => Some(SpoolQueue {
            name: ObjectName::new(q).map_err(|_| ApiError::BadRequest)?,
            library: ObjectName::new(lib).map_err(|_| ApiError::BadRequest)?,
        }),
        _ => return Err(ApiError::BadRequest.into()),
    };
    let status = parse_spool_status_filter(req.status.as_deref())?;
    let form = match req.form_type.as_deref() {
        None | Some("*ALL") => SpoolForm::All,
        Some("*STD") => SpoolForm::Standard,
        Some(f) => SpoolForm::Exact(SpoolText::new(f).map_err(|_| ApiError::BadRequest)?),
    };
    let user_data = match req.user_data.as_deref() {
        None => None,
        Some(u) => Some(SpoolText::new(u).map_err(|_| ApiError::BadRequest)?),
    };
    Ok(SpoolQuery {
        users,
        queue,
        status,
        form,
        user_data,
    })
}

fn spool_status_name(status: SpoolStatus) -> String {
    match status {
        SpoolStatus::Ready => "ready".to_owned(),
        SpoolStatus::Open => "open".to_owned(),
        SpoolStatus::Closed => "closed".to_owned(),
        SpoolStatus::Saved => "saved".to_owned(),
        SpoolStatus::Writing => "writing".to_owned(),
        SpoolStatus::Held => "held".to_owned(),
        SpoolStatus::MessageWaiting => "message_waiting".to_owned(),
        SpoolStatus::Pending => "pending".to_owned(),
        SpoolStatus::Printing => "printing".to_owned(),
        SpoolStatus::Finished => "finished".to_owned(),
        SpoolStatus::Sending => "sending".to_owned(),
        SpoolStatus::Deferred => "deferred".to_owned(),
        SpoolStatus::Unknown(code) => format!("unknown({code})"),
    }
}

pub(in crate::application) async fn list_spools(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    request: Request,
) -> Response {
    execute_host_op(
        api,
        access,
        request,
        |req: &ListSpoolsRequest| {
            let _ = resolve_timeout(req.timeout_ms)?;
            let _ = parse_list_options(req.max_entries, req.page_size)?;
            let _ = build_spool_query(req)?;
            let use_stored = req.credentials.validate()?;
            Ok((req.system.clone(), req.selection.clone(), use_stored))
        },
        |req, target| async move {
            let timeout = resolve_timeout(req.timeout_ms)?;
            let list_opts = parse_list_options(req.max_entries, req.page_size)?;
            let query = build_spool_query(&req)?;
            let client =
                build_client(&target, req.ports.as_ref(), Some(Service::Command), timeout)?;
            let credentials = req.credentials.into_credentials(target.stored_password)?;
            let conn = client.connect(Service::Command, credentials, None).await?;
            let options = CommandOptions::default()
                .with_timeout(timeout)
                .map_err(|_| ApiError::BadRequest)?;
            let mut cmd = CommandClient::open(conn, options).await?;
            let result = cmd.list_spooled_files(query, list_opts).await;
            if !cmd.is_closed() {
                let _ = cmd.close().await;
            }
            let cleanup = list_cleanup_label(&result.cleanup);
            let (completion, host_total) = list_completion_label(result.completion)?;
            let entries = result
                .entries
                .into_iter()
                .map(|e| SpoolEntryView {
                    name: e.id.file().expose().to_owned(),
                    spool_number: e.id.number(),
                    job_name: e.id.job_name().expose().to_owned(),
                    job_user: e.id.job_user().expose().to_owned(),
                    job_number: e.id.job_number().expose().to_owned(),
                    system_name: e.id.system().expose().to_owned(),
                    created_date: e.id.created().date().to_owned(),
                    created_time: e.id.created().time().to_owned(),
                    status: spool_status_name(e.status),
                    total_pages: e.total_pages,
                    size_bytes: e.size_bytes,
                    output_queue: e.queue.name.expose().to_owned(),
                    output_queue_library: e.queue.library.expose().to_owned(),
                    user_data: e.user_data.expose().to_owned(),
                    form_type: e.form.expose().to_owned(),
                })
                .collect();
            Ok(ListResponse {
                entries,
                completion,
                host_total,
                cleanup,
            })
        },
    )
    .await
}

// ---------------------------------------------------------------------------
// 8. POST /api/host/sql/query
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SqlQueryRequest {
    system: Identifier,
    #[serde(default, deserialize_with = "crate::settings::deserialize_object")]
    selection: settings::Selection,
    #[serde(default)]
    ports: Option<PortOverrides>,
    timeout_ms: Option<u64>,
    credentials: HostCredentials,
    sql: String,
    #[serde(default)]
    max_rows: Option<usize>,
    #[serde(default)]
    offset: Option<usize>,
    #[serde(default)]
    ccsid: Option<u16>,
    #[serde(default)]
    pub fetch_lob: bool,
}

#[derive(Serialize)]
struct SqlColumnView {
    name: String,
    type_code: u16,
}

#[derive(Serialize)]
struct SqlQueryResponse {
    columns: Vec<SqlColumnView>,
    rows: Vec<Vec<Value>>,
    truncated: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    next_offset: Option<usize>,
    update_count: Option<u64>,
    pub statement_kind: &'static str,
}

fn cell_to_json(cell: ResultCell<'_>) -> Value {
    match cell {
        ResultCell::Scalar(scalar) => match scalar.expose() {
            CellRef::Null { .. } | CellRef::MappingError { .. } | CellRef::Unsupported { .. } => {
                Value::Null
            }
            CellRef::Value { value: val, .. } => match val.expose() {
                ValueRef::Null => Value::Null,
                ValueRef::I16 { unscaled, scale } => {
                    if scale == 0 {
                        Value::from(*unscaled)
                    } else {
                        Value::String(format_scaled(i128::from(*unscaled), scale))
                    }
                }
                ValueRef::I32 { unscaled, scale } => {
                    if scale == 0 {
                        Value::from(*unscaled)
                    } else {
                        Value::String(format_scaled(i128::from(*unscaled), scale))
                    }
                }
                ValueRef::I64 { unscaled, scale } => {
                    if scale == 0 {
                        Value::from(*unscaled)
                    } else {
                        Value::String(format_scaled(i128::from(*unscaled), scale))
                    }
                }
                ValueRef::F32Bits(bits) => {
                    let v = f32::from_bits(*bits);
                    serde_json::Number::from_f64(f64::from(v))
                        .map(Value::Number)
                        .unwrap_or(Value::Null)
                }
                ValueRef::F64Bits(bits) => {
                    let v = f64::from_bits(*bits);
                    serde_json::Number::from_f64(v)
                        .map(Value::Number)
                        .unwrap_or(Value::Null)
                }
                ValueRef::Decimal(d) => Value::String(d.to_string()),
                ValueRef::Text(s) | ValueRef::Clob(s) | ValueRef::Dbclob(s) => {
                    Value::String(s.to_owned())
                }
                ValueRef::Binary(b) | ValueRef::Blob(b) => Value::String(base64::encode(b)),
                ValueRef::Boolean(b) => Value::Bool(*b),
                ValueRef::Date(d) => {
                    let [y, m, day] = *d.components();
                    Value::String(format!("{y:04}-{m:02}-{day:02}"))
                }
                ValueRef::Time(t) => {
                    let [h, m, s] = *t.components();
                    Value::String(format!("{h:02}:{m:02}:{s:02}"))
                }
                ValueRef::Timestamp(ts) => {
                    let [y, mo, day] = *ts.date().components();
                    let [h, mi, s] = *ts.time().components();
                    Value::String(format!("{y:04}-{mo:02}-{day:02}T{h:02}:{mi:02}:{s:02}"))
                }
            },
        },
        ResultCell::Lob(_) | ResultCell::UnavailableLocator(_) => Value::Null,
    }
}

fn format_scaled(unscaled: i128, scale: i16) -> String {
    if scale <= 0 {
        return unscaled.to_string();
    }
    let negative = unscaled < 0;
    let digits = unscaled.unsigned_abs().to_string();
    let scale = usize::try_from(scale).unwrap_or(0);
    let body = if digits.len() <= scale {
        format!("0.{}{digits}", "0".repeat(scale - digits.len()))
    } else {
        let split = digits.len() - scale;
        format!("{}.{}", &digits[..split], &digits[split..])
    };
    if negative { format!("-{body}") } else { body }
}

/// Classify SQL statement text into Query, Call, or Change after skipping leading
/// whitespace, `--` line comments, `/* ... */` block comments, and leading `(`.
pub(super) fn classify_sql_statement(sql: &str) -> StatementKind {
    let bytes = sql.as_bytes();
    let mut i = 0usize;
    loop {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i + 1 < bytes.len() && bytes[i] == b'-' && bytes[i + 1] == b'-' {
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            if i + 1 < bytes.len() {
                i += 2;
            } else {
                i = bytes.len();
            }
            continue;
        }
        if i < bytes.len() && bytes[i] == b'(' {
            i += 1;
            continue;
        }
        break;
    }
    let start = i;
    while i < bytes.len() && bytes[i].is_ascii_alphabetic() {
        i += 1;
    }
    let keyword = sql[start..i].to_ascii_uppercase();
    match keyword.as_str() {
        "SELECT" | "WITH" | "VALUES" | "TABLE" | "EXPLAIN" => StatementKind::Query,
        "CALL" => StatementKind::Call,
        _ => StatementKind::Change,
    }
}

/// Read a LOB locator cell up to `MAX_LOB_READ_BYTES`, returning UTF-8 text or base64.
async fn read_lob_cell_to_json(
    db: &mut Database,
    token: &OutputLobToken,
    deadline: Deadline,
) -> Value {
    let Ok(len_res) = db.lob_length(LobTokenRef::Output(token), deadline).await else {
        return Value::Null;
    };
    let total = len_res.length();
    let unit = total.unit();
    let total_units = total.units();
    if total_units == 0 {
        return Value::String(String::new());
    }
    let max_units = match unit {
        LobUnit::Bytes => MAX_LOB_READ_BYTES as u64,
        LobUnit::GraphicUnits => (MAX_LOB_READ_BYTES / 2) as u64,
    };
    let target_units = total_units.min(max_units);
    let chunk_cap = match unit {
        LobUnit::Bytes => 32 * 1024u64,
        LobUnit::GraphicUnits => 16 * 1024u64,
    };
    let mut buf = Vec::new();
    let mut offset_units = 0u64;
    while offset_units < target_units && buf.len() < MAX_LOB_READ_BYTES {
        let want = (target_units - offset_units).min(chunk_cap);
        let Ok(offset) = LobOffset::new(unit, offset_units) else {
            break;
        };
        let Ok(count) = LobLength::new(unit, want) else {
            break;
        };
        let Ok(range) = LobRange::new(offset, count) else {
            break;
        };
        let Ok(chunk) = db
            .read_lob_chunk(LobTokenRef::Output(token), range, deadline)
            .await
        else {
            break;
        };
        let bytes = chunk.bytes();
        let remaining = MAX_LOB_READ_BYTES.saturating_sub(buf.len());
        buf.extend_from_slice(&bytes[..bytes.len().min(remaining)]);
        if chunk.end()
            || chunk.length().units() == 0
            || chunk.next_position().units() <= offset_units
        {
            break;
        }
        offset_units = chunk.next_position().units();
    }
    if buf.is_empty() && total_units > 0 {
        return Value::Null;
    }
    match std::str::from_utf8(&buf) {
        Ok(text) => Value::String(text.to_owned()),
        Err(_) => Value::String(base64::encode(&buf)),
    }
}

pub(in crate::application) async fn sql_query(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    request: Request,
) -> Response {
    execute_host_op(
        api,
        access,
        request,
        |req: &SqlQueryRequest| {
            let _ = resolve_timeout(req.timeout_ms)?;
            if req.sql.trim().is_empty() {
                return Err(ApiError::BadRequest.into());
            }
            let max_rows = req.max_rows.unwrap_or(DEFAULT_SQL_MAX_ROWS);
            if max_rows == 0 || max_rows > MAX_SQL_ROWS {
                return Err(ApiError::BadRequest.into());
            }
            if req.offset.unwrap_or(0) > 100_000 {
                return Err(ApiError::BadRequest.into());
            }
            let use_stored = req.credentials.validate()?;
            Ok((req.system.clone(), req.selection.clone(), use_stored))
        },
        |req, target| async move {
            let timeout = resolve_timeout(req.timeout_ms)?;
            let max_rows = req.max_rows.unwrap_or(DEFAULT_SQL_MAX_ROWS);
            let ccsid = req.ccsid.unwrap_or(DEFAULT_SQL_CCSID);
            let limits = DatabaseLimits::default();
            let ledger = RetainedLedger::new(&limits);
            let mut session = WorkBudget::new(limits);
            let mut execution_budget = session.execution();
            let mut work = execution_budget
                .operation(&mut session)
                .map_err(|_| ApiError::Unavailable)?;
            let text_mode = if req.sql.len() > SQL_EXTENDED_TEXT_THRESHOLD {
                TextMode::Extended
            } else {
                TextMode::Short
            };
            let stmt_kind = classify_sql_statement(&req.sql);
            let sql_text = SqlText::new(&req.sql, ccsid, text_mode, &ledger, &mut work)
                .map_err(|_| ApiError::BadRequest)?;
            drop(work);
            drop(execution_budget);

            let client = build_client(
                &target,
                req.ports.as_ref(),
                Some(Service::Database),
                timeout,
            )?;
            let credentials = req.credentials.into_credentials(target.stored_password)?;
            let conn = client.connect(Service::Database, credentials, None).await?;
            let deadline = Deadline::after(timeout).map_err(|_| ApiError::BadRequest)?;
            let db_opts =
                DatabaseOptions::new(ccsid, DatabaseLimits::default(), CommitmentControl::None)
                    .map_err(|_| ApiError::BadRequest)?;
            let mut db = Database::open(conn, db_opts, deadline).await?;
            let statement = db.prepare(sql_text, stmt_kind, deadline).await?;
            let pending = db.start_execute(&statement, &[])?;
            let exec = pending
                .run(deadline)
                .await
                .map_err(|e| HostApiError::from(e.failure()))?;
            let update_count = match exec.outcome() {
                ExecutionOutcome::Update(UpdateCount::Known(rows)) => Some(rows),
                _ => None,
            };

            let mut columns = Vec::new();
            let mut rows = Vec::new();
            let mut truncated = false;

            if let Some(meta) = exec.evidence().metadata() {
                let mut col_budget = WorkBudget::new(DatabaseLimits::default());
                let mut col_exec = col_budget.execution();
                let mut col_work = col_exec.operation(&mut col_budget).ok();
                for rec_idx in 0..meta.record_count() {
                    if let Some(MetadataRecordRef::Descriptors(set)) = meta.record(rec_idx) {
                        for idx in 0..set.len() {
                            if let Some(col) = set.field(idx) {
                                let mut name = None;
                                if let (Some(work), Some(count)) =
                                    (col_work.as_mut(), set.text_record_count(idx))
                                {
                                    for ti in 0..count {
                                        if let Some(tr) = set.text_record(idx, ti)
                                            && let Ok(len) = tr.decoded_len(work)
                                            && len > 0
                                            && len <= 256
                                        {
                                            let mut buf = vec![0u8; len];
                                            if let Ok(written) = tr.decode_into(&mut buf, work)
                                                && let Ok(s) = std::str::from_utf8(&buf[..written])
                                            {
                                                let trimmed = s.trim();
                                                if !trimmed.is_empty() {
                                                    name = Some(trimmed.to_owned());
                                                    break;
                                                }
                                            }
                                        }
                                    }
                                }
                                columns.push(SqlColumnView {
                                    name: name.unwrap_or_else(|| format!("COL{}", idx + 1)),
                                    type_code: col.native().sql_type(),
                                });
                            }
                        }
                        break;
                    }
                }
            }

            let offset = req.offset.unwrap_or(0);
            let mut skipped = 0usize;
            if let Some(result) = exec.current_result() {
                loop {
                    let need_skip = offset.saturating_sub(skipped);
                    let remaining = max_rows.saturating_sub(rows.len());
                    if need_skip == 0 && remaining == 0 {
                        truncated = true;
                        break;
                    }
                    let want = if need_skip > 0 {
                        need_skip.min(128)
                    } else {
                        remaining.min(128)
                    };
                    let fetch_count = NonZeroU32::new(u32::try_from(want).unwrap_or(1))
                        .unwrap_or(NonZeroU32::MIN);
                    let fetch = db.start_fetch(result, fetch_count)?;
                    let batch = fetch
                        .run(deadline)
                        .await
                        .map_err(|e| HostApiError::from(e.failure()))?;
                    let col_count = columns.len();
                    for r in 0..batch.row_count() {
                        if skipped < offset {
                            skipped += 1;
                            continue;
                        }
                        if rows.len() >= max_rows {
                            truncated = true;
                            break;
                        }
                        let width = if col_count > 0 {
                            col_count
                        } else {
                            batch
                                .rows()
                                .and_then(|rb| rb.row(r))
                                .map(|row| row.len())
                                .unwrap_or(0)
                        };
                        let mut row_vals = Vec::with_capacity(width);
                        for c in 0..width {
                            let val = match batch.cell(r, c) {
                                Some(ResultCell::Lob(token)) => {
                                    if req.fetch_lob {
                                        read_lob_cell_to_json(&mut db, token, deadline).await
                                    } else {
                                        Value::String("[LOB]".to_owned())
                                    }
                                }
                                Some(cell) => cell_to_json(cell),
                                None => Value::Null,
                            };
                            row_vals.push(val);
                        }
                        rows.push(row_vals);
                    }
                    if batch.state() != FetchState::More {
                        break;
                    }
                    if skipped >= offset && rows.len() >= max_rows {
                        truncated = true;
                        break;
                    }
                }
                let _ = db.close_result(result, deadline).await;
            }
            let _ = db.close_statement(&statement, deadline).await;
            let _ = db.close(deadline).await;
            let next_offset = if truncated {
                Some(offset.saturating_add(rows.len()))
            } else {
                None
            };
            let statement_kind = match stmt_kind {
                StatementKind::Query => "query",
                StatementKind::Call => "call",
                StatementKind::Change => "change",
            };
            Ok(SqlQueryResponse {
                columns,
                rows,
                truncated,
                next_offset,
                update_count,
                statement_kind,
            })
        },
    )
    .await
}

// ---------------------------------------------------------------------------
// 9–10. POST /api/host/ifs/{list,read}
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct IfsListRequest {
    system: Identifier,
    #[serde(default, deserialize_with = "crate::settings::deserialize_object")]
    selection: settings::Selection,
    #[serde(default)]
    ports: Option<PortOverrides>,
    timeout_ms: Option<u64>,
    credentials: HostCredentials,
    path: String,
    #[serde(default)]
    max_entries: Option<usize>,
}

#[derive(Serialize)]
struct IfsEntryView {
    name: String,
    kind: &'static str,
    size_bytes: u64,
}

#[derive(Serialize)]
struct IfsListResponse {
    entries: Vec<IfsEntryView>,
    truncated: bool,
}

fn ifs_kind_name(kind: IfsObjectKind) -> &'static str {
    match kind {
        IfsObjectKind::File => "file",
        IfsObjectKind::Directory => "directory",
        IfsObjectKind::SymbolicLink => "symlink",
        IfsObjectKind::SystemObject => "system_object",
        IfsObjectKind::Fifo => "fifo",
        IfsObjectKind::CharacterDevice => "char_device",
        IfsObjectKind::BlockDevice => "block_device",
        IfsObjectKind::Socket => "socket",
        IfsObjectKind::Unknown(_) => "unknown",
    }
}

pub(in crate::application) async fn ifs_list(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    request: Request,
) -> Response {
    execute_host_op(
        api,
        access,
        request,
        |req: &IfsListRequest| {
            let _ = resolve_timeout(req.timeout_ms)?;
            IfsPath::new(&req.path).map_err(|_| ApiError::BadRequest)?;
            let max_entries = req.max_entries.unwrap_or(DEFAULT_LIST_MAX_ENTRIES);
            if max_entries == 0 || max_entries > MAX_LIST_ENTRIES {
                return Err(ApiError::BadRequest.into());
            }
            let use_stored = req.credentials.validate()?;
            Ok((req.system.clone(), req.selection.clone(), use_stored))
        },
        |req, target| async move {
            let timeout = resolve_timeout(req.timeout_ms)?;
            let max_entries = req.max_entries.unwrap_or(DEFAULT_LIST_MAX_ENTRIES);
            let path = IfsPath::new(&req.path).map_err(|_| ApiError::BadRequest)?;
            let client = build_client(&target, req.ports.as_ref(), Some(Service::File), timeout)?;
            let credentials = req.credentials.into_credentials(target.stored_password)?;
            let conn = client.connect(Service::File, credentials, None).await?;
            let ifs_timeout = timeout.min(std::time::Duration::from_secs(30));
            let options = IfsOptions::default()
                .with_timeout(ifs_timeout)
                .map_err(|_| ApiError::BadRequest)?;
            let mut ifs = IfsClient::open(conn, options).await?;
            let list_opts = IfsListOptions::default();
            let mut entries = Vec::new();
            let mut truncated = false;
            {
                let mut cursor = ifs.list_directory(&path, list_opts)?;
                while let Some(page) = cursor.next_page().await? {
                    for entry in page.entries {
                        if entries.len() >= max_entries {
                            truncated = true;
                            break;
                        }
                        entries.push(IfsEntryView {
                            name: entry.name().to_owned(),
                            kind: ifs_kind_name(entry.kind),
                            size_bytes: entry.size_bytes,
                        });
                    }
                    match page.end {
                        IfsPageEnd::Complete => break,
                        IfsPageEnd::PageLimit => {
                            truncated = true;
                            break;
                        }
                        IfsPageEnd::Missing(_) => {
                            return Err(HostApiError::Host {
                                status: StatusCode::UNPROCESSABLE_ENTITY,
                                code: "HOST_REJECTED",
                                message: "指定されたIFSパスが見つかりません",
                                kind: "not_found",
                                phase: "ifs_list",
                                delivery: "reply_received",
                                host_return_code: None,
                            });
                        }
                        IfsPageEnd::More => {
                            if entries.len() >= max_entries {
                                truncated = true;
                                break;
                            }
                        }
                    }
                }
            }
            if ifs.is_open() {
                let _ = ifs.close().await;
            }
            Ok(IfsListResponse { entries, truncated })
        },
    )
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct IfsReadRequest {
    system: Identifier,
    #[serde(default, deserialize_with = "crate::settings::deserialize_object")]
    selection: settings::Selection,
    #[serde(default)]
    ports: Option<PortOverrides>,
    timeout_ms: Option<u64>,
    credentials: HostCredentials,
    path: String,
    #[serde(default)]
    mode: Option<IfsReadMode>,
    #[serde(default)]
    ccsid: Option<u16>,
    #[serde(default)]
    max_bytes: Option<usize>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum IfsReadMode {
    Text,
    Bytes,
}

#[derive(Serialize)]
struct IfsReadResponse {
    mode: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    bytes_base64: Option<String>,
    bytes_read: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    ccsid: Option<u16>,
    eof: bool,
}

pub(in crate::application) async fn ifs_read(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    request: Request,
) -> Response {
    execute_host_op(
        api,
        access,
        request,
        |req: &IfsReadRequest| {
            let _ = resolve_timeout(req.timeout_ms)?;
            IfsPath::new(&req.path).map_err(|_| ApiError::BadRequest)?;
            let max_bytes = req.max_bytes.unwrap_or(DEFAULT_READ_MAX_BYTES);
            if max_bytes == 0 || max_bytes > MAX_READ_BYTES {
                return Err(ApiError::BadRequest.into());
            }
            let use_stored = req.credentials.validate()?;
            Ok((req.system.clone(), req.selection.clone(), use_stored))
        },
        |req, target| async move {
            let timeout = resolve_timeout(req.timeout_ms)?;
            let max_bytes = req.max_bytes.unwrap_or(DEFAULT_READ_MAX_BYTES);
            let mode = req.mode.unwrap_or(IfsReadMode::Text);
            let path = IfsPath::new(&req.path).map_err(|_| ApiError::BadRequest)?;
            let client = build_client(&target, req.ports.as_ref(), Some(Service::File), timeout)?;
            let credentials = req.credentials.into_credentials(target.stored_password)?;
            let conn = client.connect(Service::File, credentials, None).await?;
            let ifs_timeout = timeout.min(std::time::Duration::from_secs(30));
            let options = IfsOptions::default()
                .with_timeout(ifs_timeout)
                .map_err(|_| ApiError::BadRequest)?;
            let mut ifs = IfsClient::open(conn, options).await?;
            let read_opts = IfsReadOptions::default()
                .with_limits(
                    max_bytes,
                    16 * 1024,
                    64,
                    max_bytes.saturating_mul(2).max(65536),
                )
                .map_err(|_| ApiError::BadRequest)?;

            let response = match mode {
                IfsReadMode::Bytes => {
                    let result = ifs.read_file(&path, read_opts).await;
                    if let IfsReadEnd::Failed(failure) = result.end() {
                        if ifs.is_open() {
                            let _ = ifs.close().await;
                        }
                        return Err(HostApiError::from(failure));
                    }
                    let raw = result.body().expose();
                    IfsReadResponse {
                        mode: "bytes",
                        text: None,
                        bytes_base64: Some(base64::encode(raw)),
                        bytes_read: raw.len(),
                        ccsid: None,
                        eof: matches!(result.end(), IfsReadEnd::Eof),
                    }
                }
                IfsReadMode::Text => {
                    let mut text_opts = IfsTextOptions::default()
                        .with_read_limits(read_opts)
                        .map_err(|_| ApiError::BadRequest)?
                        .with_output_limit(max_bytes.saturating_mul(4))
                        .map_err(|_| ApiError::BadRequest)?;
                    if let Some(ccsid) = req.ccsid {
                        text_opts = text_opts.with_ccsid(ccsid);
                    }
                    let result = ifs.read_text_file(&path, text_opts).await;
                    if let IfsReadEnd::Failed(failure) = result.file().end() {
                        if ifs.is_open() {
                            let _ = ifs.close().await;
                        }
                        return Err(HostApiError::from(failure));
                    }
                    let ccsid = match result.tag() {
                        Some(IfsContentTag::Present(c)) => Some(*c),
                        _ => req.ccsid,
                    };
                    if !matches!(result.file().end(), IfsReadEnd::Eof) {
                        IfsReadResponse {
                            mode: "text",
                            text: None,
                            bytes_base64: None,
                            bytes_read: result.file().body().len(),
                            ccsid,
                            eof: false,
                        }
                    } else {
                        let decoded = match result.text() {
                            Ok(decoded) => decoded,
                            Err(_) => {
                                if ifs.is_open() {
                                    let _ = ifs.close().await;
                                }
                                return Err(HostApiError::Host {
                                    status: StatusCode::BAD_GATEWAY,
                                    code: "HOST_ERROR",
                                    message: "IFSテキストの文字変換に失敗しました",
                                    kind: "text_encoding",
                                    phase: "ifs_read",
                                    delivery: "reply_received",
                                    host_return_code: None,
                                });
                            }
                        };
                        IfsReadResponse {
                            mode: "text",
                            text: Some(decoded.expose().to_owned()),
                            bytes_base64: None,
                            bytes_read: result.file().body().len(),
                            ccsid,
                            eof: true,
                        }
                    }
                }
            };
            if ifs.is_open() {
                let _ = ifs.close().await;
            }
            Ok(response)
        },
    )
    .await
}

// ---------------------------------------------------------------------------
// 11. POST /api/host/spool/read
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SpoolReadRequest {
    system: Identifier,
    #[serde(default, deserialize_with = "crate::settings::deserialize_object")]
    selection: settings::Selection,
    #[serde(default)]
    ports: Option<PortOverrides>,
    timeout_ms: Option<u64>,
    credentials: HostCredentials,
    spool_name: String,
    spool_number: i32,
    job_name: String,
    job_user: String,
    job_number: String,
    system_name: String,
    created_date: String,
    created_time: String,
    #[serde(default)]
    max_bytes: Option<usize>,
}

#[derive(Serialize)]
struct SpoolReadResponse {
    bytes_base64: String,
    bytes_read: usize,
    eof: bool,
    cleanup: &'static str,
}

fn build_spool_id(req: &SpoolReadRequest) -> Result<SpoolId, HostApiError> {
    let file = ObjectName::new(&req.spool_name).map_err(|_| ApiError::BadRequest)?;
    let job_name = ObjectName::new(&req.job_name).map_err(|_| ApiError::BadRequest)?;
    let job_user = ObjectName::new(&req.job_user).map_err(|_| ApiError::BadRequest)?;
    let job_number = JobNumber::new(&req.job_number).map_err(|_| ApiError::BadRequest)?;
    let system = ObjectName::new(&req.system_name).map_err(|_| ApiError::BadRequest)?;
    let created = SpoolCreatedAt::new(&req.created_date, &req.created_time)
        .map_err(|_| ApiError::BadRequest)?;
    SpoolId::new(
        file,
        req.spool_number,
        job_name,
        job_user,
        job_number,
        system,
        created,
    )
    .map_err(|_| ApiError::BadRequest.into())
}

pub(in crate::application) async fn spool_read(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    request: Request,
) -> Response {
    execute_host_op(
        api,
        access,
        request,
        |req: &SpoolReadRequest| {
            let _ = resolve_timeout(req.timeout_ms)?;
            let _ = build_spool_id(req)?;
            let max_bytes = req.max_bytes.unwrap_or(DEFAULT_READ_MAX_BYTES);
            if max_bytes == 0 || max_bytes > MAX_READ_BYTES {
                return Err(ApiError::BadRequest.into());
            }
            let use_stored = req.credentials.validate()?;
            Ok((req.system.clone(), req.selection.clone(), use_stored))
        },
        |req, target| async move {
            let timeout = resolve_timeout(req.timeout_ms)?;
            let max_bytes = req.max_bytes.unwrap_or(DEFAULT_READ_MAX_BYTES);
            let id = build_spool_id(&req)?;
            let client = build_client(&target, req.ports.as_ref(), Some(Service::Print), timeout)?;
            let credentials = req.credentials.into_credentials(target.stored_password)?;
            let conn = client.connect(Service::Print, credentials, None).await?;
            let print_opts = PrintOptions::default()
                .with_timeout(timeout)
                .map_err(|_| ApiError::BadRequest)?;
            let mut print = PrintClient::open(conn, print_opts).await?;
            let read_opts = SpoolReadOptions::new(max_bytes, 4096, 128)
                .and_then(|o| o.with_wire_bytes(max_bytes.saturating_mul(2).max(65536)))
                .map_err(|_| ApiError::BadRequest)?;
            let result = print.read_spooled_file(&id, read_opts).await;
            let _ = print.close().await;
            if let SpoolTransferEnd::Failed(failure) = result.end() {
                return Err(HostApiError::from(failure));
            }
            let cleanup = match result.cleanup() {
                SpoolCleanup::NotOpened => "not_opened",
                SpoolCleanup::Acknowledged => "acknowledged",
                SpoolCleanup::Failed(_) => "failed",
                SpoolCleanup::Unknown(_) => "unknown",
            };
            let raw = result.body();
            Ok(SpoolReadResponse {
                bytes_base64: base64::encode(raw),
                bytes_read: raw.len(),
                eof: matches!(result.end(), SpoolTransferEnd::Eof),
                cleanup,
            })
        },
    )
    .await
}

// ---------------------------------------------------------------------------
// 12–14. POST /api/host/dtaq/{attributes,send,receive}
// ---------------------------------------------------------------------------

fn build_dtaq_name(library: &str, name: &str) -> Result<DataQueueName, HostApiError> {
    let lib = ObjectName::new(library).map_err(|_| ApiError::BadRequest)?;
    let queue = ObjectName::new(name).map_err(|_| ApiError::BadRequest)?;
    Ok(DataQueueName::new(lib, queue))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DtaqAttributesRequest {
    system: Identifier,
    #[serde(default, deserialize_with = "crate::settings::deserialize_object")]
    selection: settings::Selection,
    #[serde(default)]
    ports: Option<PortOverrides>,
    timeout_ms: Option<u64>,
    credentials: HostCredentials,
    library: String,
    name: String,
    #[serde(default)]
    ccsid: Option<u32>,
}

#[derive(Serialize)]
struct DtaqAttributesResponse {
    max_entry_length: u32,
    keyed: bool,
    key_length: u16,
    sender_id: bool,
    force_storage: bool,
    sequence: &'static str,
    description_base64: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<String>,
}

pub(in crate::application) async fn dtaq_attributes(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    request: Request,
) -> Response {
    execute_host_op(
        api,
        access,
        request,
        |req: &DtaqAttributesRequest| {
            let _ = resolve_timeout(req.timeout_ms)?;
            let _ = build_dtaq_name(&req.library, &req.name)?;
            let _ = DataQueueOptions::new(req.ccsid.unwrap_or(DEFAULT_DTAQ_CCSID))
                .map_err(|_| ApiError::BadRequest)?;
            let use_stored = req.credentials.validate()?;
            Ok((req.system.clone(), req.selection.clone(), use_stored))
        },
        |req, target| async move {
            let timeout = resolve_timeout(req.timeout_ms)?;
            let queue = build_dtaq_name(&req.library, &req.name)?;
            let opts = DataQueueOptions::new(req.ccsid.unwrap_or(DEFAULT_DTAQ_CCSID))
                .and_then(|o| o.with_timeout(timeout))
                .map_err(|_| ApiError::BadRequest)?;
            let client = build_client(
                &target,
                req.ports.as_ref(),
                Some(Service::DataQueue),
                timeout,
            )?;
            let credentials = req.credentials.into_credentials(target.stored_password)?;
            let conn = client
                .connect(Service::DataQueue, credentials, None)
                .await?;
            let mut dtaq = DataQueueClient::open(conn, opts).await?;
            let attrs = dtaq.attributes(&queue).await?;
            let _ = dtaq.close().await;
            let (sequence, keyed, key_length) = match attrs.order() {
                DataQueueOrder::Fifo => ("fifo", false, 0),
                DataQueueOrder::Lifo => ("lifo", false, 0),
                DataQueueOrder::Keyed { key_bytes } => ("keyed", true, key_bytes),
            };
            let ccsid = req.ccsid.unwrap_or(DEFAULT_DTAQ_CCSID);
            let raw_desc = attrs.expose_description();
            let description = decode_ebcdic_text(raw_desc, ccsid).map(|s| s.trim_end().to_owned());
            Ok(DtaqAttributesResponse {
                max_entry_length: attrs.maximum_entry_bytes(),
                keyed,
                key_length,
                sender_id: attrs.saves_sender(),
                force_storage: attrs.forces_storage(),
                sequence,
                description_base64: base64::encode(raw_desc),
                description,
            })
        },
    )
    .await
}

pub(super) fn encode_ebcdic_text(
    text: &str,
    ccsid: u32,
    max_bytes: usize,
) -> Result<Vec<u8>, ApiError> {
    if text.len() > max_bytes {
        return Err(ApiError::BadRequest);
    }
    let val = ProgramValue::text(text.to_owned());
    let limits = ProgramLimits::default();
    let max_width = text.len().saturating_mul(4).clamp(1, max_bytes);
    // Find exact encoded byte length via StrictCodec-backed ValueType::Text with Padding::Exact.
    // Try exact width using binary search or direct UTF-8 when ccsid == 1208.
    if ccsid == 1208 {
        return Ok(text.as_bytes().to_vec());
    }
    let mut budget = Budget::new(limits);
    // Compute exact encoded length by probing with ValueType::Text { padding: Padding::Space }
    // or encoding with space padding up to max_width and trimming? Better: encode with Exact width.
    // Since `encoded_len` checks `width == codec.encoded_len(text)` for Padding::Exact, probe exact length:
    // Fast path: ASCII-only single-byte EBCDIC has encoded_len == text.len().
    if text.is_ascii() {
        let vt = ValueType::Text {
            ccsid,
            width: text.len(),
            padding: Padding::Exact,
        };
        if let Ok(encoded) = vt.encode_owned(&val, &mut budget) {
            return Ok(encoded.expose().to_vec());
        }
    }
    // General DBCS/MBCS path: encode into a padded buffer of max_width with Zero padding and trim trailing 0x00 bytes
    // (EBCDIC/DBCS encoded text without NUL never contains 0x00 bytes; reject NUL in input text).
    if text.contains('\0') {
        return Err(ApiError::BadRequest);
    }
    let vt = ValueType::Text {
        ccsid,
        width: max_width,
        padding: Padding::Zero,
    };
    let encoded = vt
        .encode_owned(&val, &mut budget)
        .map_err(|_| ApiError::BadRequest)?;
    let bytes = encoded.expose();
    let end = bytes.iter().rposition(|&b| b != 0).map_or(0, |i| i + 1);
    Ok(bytes[..end].to_vec())
}

fn decode_ebcdic_text(bytes: &[u8], ccsid: u32) -> Option<String> {
    if bytes.is_empty() {
        return Some(String::new());
    }
    if ccsid == 1208 {
        return String::from_utf8(bytes.to_vec()).ok();
    }
    let mut budget = Budget::new(ProgramLimits::default());
    let vt = ValueType::Text {
        ccsid,
        width: bytes.len(),
        padding: Padding::Exact,
    };
    match vt.decode(bytes, &mut budget).ok()? {
        ProgramValue::Text(ref s) => Some(s.to_string()),
        _ => None,
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DtaqSendRequest {
    system: Identifier,
    #[serde(default, deserialize_with = "crate::settings::deserialize_object")]
    selection: settings::Selection,
    #[serde(default)]
    ports: Option<PortOverrides>,
    timeout_ms: Option<u64>,
    credentials: HostCredentials,
    library: String,
    name: String,
    #[serde(default)]
    ccsid: Option<u32>,
    #[serde(default)]
    data_base64: Option<String>,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    text_ccsid: Option<u32>,
    #[serde(default)]
    key_base64: Option<String>,
    #[serde(default)]
    key_text: Option<String>,
}

#[derive(Serialize)]
struct DtaqSendResponse {
    outcome: &'static str,
}

fn resolve_dtaq_send_key(req: &DtaqSendRequest) -> Result<Option<DataQueueKey>, HostApiError> {
    match (req.key_base64.as_deref(), req.key_text.as_deref()) {
        (None, None) => Ok(None),
        (Some(k), None) => {
            let bytes = base64::decode(k, MAX_DTAQ_KEY_BYTES).ok_or(ApiError::BadRequest)?;
            Ok(Some(
                DataQueueKey::new(SecretBytes::new(bytes)).map_err(|_| ApiError::BadRequest)?,
            ))
        }
        (None, Some(text)) => {
            let ccsid = req.text_ccsid.or(req.ccsid).unwrap_or(DEFAULT_DTAQ_CCSID);
            let bytes = encode_ebcdic_text(text, ccsid, MAX_DTAQ_KEY_BYTES)?;
            Ok(Some(
                DataQueueKey::new(SecretBytes::new(bytes)).map_err(|_| ApiError::BadRequest)?,
            ))
        }
        (Some(_), Some(_)) => Err(ApiError::BadRequest.into()),
    }
}

fn resolve_dtaq_send_body(req: &DtaqSendRequest) -> Result<Vec<u8>, HostApiError> {
    match (req.data_base64.as_deref(), req.text.as_deref()) {
        (Some(b64), None) => {
            base64::decode(b64, MAX_DTAQ_ENTRY_BYTES).ok_or_else(|| ApiError::BadRequest.into())
        }
        (None, Some(text)) => {
            let ccsid = req.text_ccsid.or(req.ccsid).unwrap_or(DEFAULT_DTAQ_CCSID);
            encode_ebcdic_text(text, ccsid, MAX_DTAQ_ENTRY_BYTES).map_err(Into::into)
        }
        _ => Err(ApiError::BadRequest.into()),
    }
}

pub(in crate::application) async fn dtaq_send(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    request: Request,
) -> Response {
    execute_host_op(
        api,
        access,
        request,
        |req: &DtaqSendRequest| {
            let _ = resolve_timeout(req.timeout_ms)?;
            let _ = build_dtaq_name(&req.library, &req.name)?;
            let _ = DataQueueOptions::new(req.ccsid.unwrap_or(DEFAULT_DTAQ_CCSID))
                .map_err(|_| ApiError::BadRequest)?;
            let _ = resolve_dtaq_send_body(req)?;
            let _ = resolve_dtaq_send_key(req)?;
            let use_stored = req.credentials.validate()?;
            Ok((req.system.clone(), req.selection.clone(), use_stored))
        },
        |req, target| async move {
            let timeout = resolve_timeout(req.timeout_ms)?;
            let queue = build_dtaq_name(&req.library, &req.name)?;
            let opts = DataQueueOptions::new(req.ccsid.unwrap_or(DEFAULT_DTAQ_CCSID))
                .and_then(|o| o.with_timeout(timeout))
                .map_err(|_| ApiError::BadRequest)?;
            let body = resolve_dtaq_send_body(&req)?;
            let key = resolve_dtaq_send_key(&req)?;
            let client = build_client(
                &target,
                req.ports.as_ref(),
                Some(Service::DataQueue),
                timeout,
            )?;
            let credentials = req.credentials.into_credentials(target.stored_password)?;
            let conn = client
                .connect(Service::DataQueue, credentials, None)
                .await?;
            let mut dtaq = DataQueueClient::open(conn, opts).await?;
            let outcome = dtaq.send(&queue, &body, key.as_ref()).await;
            let _ = dtaq.close().await;
            match outcome {
                DataQueueMutationOutcome::Acknowledged => Ok(DtaqSendResponse {
                    outcome: "acknowledged",
                }),
                DataQueueMutationOutcome::NotSent(err)
                | DataQueueMutationOutcome::Refused(err)
                | DataQueueMutationOutcome::Unknown(err) => Err(HostApiError::from(err)),
            }
        },
    )
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DtaqReceiveRequest {
    system: Identifier,
    #[serde(default, deserialize_with = "crate::settings::deserialize_object")]
    selection: settings::Selection,
    #[serde(default)]
    ports: Option<PortOverrides>,
    timeout_ms: Option<u64>,
    credentials: HostCredentials,
    library: String,
    name: String,
    #[serde(default)]
    ccsid: Option<u32>,
    #[serde(default)]
    peek: bool,
    #[serde(default)]
    wait_seconds: Option<u32>,
    #[serde(default)]
    key_order: Option<DtaqKeyOrder>,
    #[serde(default)]
    key_base64: Option<String>,
    #[serde(default)]
    pub key_text: Option<String>,
    #[serde(default)]
    decode_ccsid: Option<u32>,
}

fn resolve_dtaq_receive_key(
    req: &DtaqReceiveRequest,
) -> Result<Option<DataQueueKey>, HostApiError> {
    match (req.key_base64.as_deref(), req.key_text.as_deref()) {
        (None, None) => Ok(None),
        (Some(k), None) => {
            let bytes = base64::decode(k, MAX_DTAQ_KEY_BYTES).ok_or(ApiError::BadRequest)?;
            Ok(Some(
                DataQueueKey::new(SecretBytes::new(bytes)).map_err(|_| ApiError::BadRequest)?,
            ))
        }
        (None, Some(text)) => {
            let ccsid = req.decode_ccsid.or(req.ccsid).unwrap_or(DEFAULT_DTAQ_CCSID);
            let bytes = encode_ebcdic_text(text, ccsid, MAX_DTAQ_KEY_BYTES)?;
            Ok(Some(
                DataQueueKey::new(SecretBytes::new(bytes)).map_err(|_| ApiError::BadRequest)?,
            ))
        }
        (Some(_), Some(_)) => Err(ApiError::BadRequest.into()),
    }
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum DtaqKeyOrder {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

impl From<DtaqKeyOrder> for DataQueueSearch {
    fn from(order: DtaqKeyOrder) -> Self {
        match order {
            DtaqKeyOrder::Eq => Self::Equal,
            DtaqKeyOrder::Ne => Self::NotEqual,
            DtaqKeyOrder::Lt => Self::LessThan,
            DtaqKeyOrder::Le => Self::LessOrEqual,
            DtaqKeyOrder::Gt => Self::GreaterThan,
            DtaqKeyOrder::Ge => Self::GreaterOrEqual,
        }
    }
}

#[derive(Serialize)]
struct DtaqReceiveResponse {
    status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    data_base64: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    key_base64: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sender_id_base64: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sender_id: Option<String>,
}

pub(in crate::application) async fn dtaq_receive(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    request: Request,
) -> Response {
    execute_host_op(
        api,
        access,
        request,
        |req: &DtaqReceiveRequest| {
            let _ = resolve_timeout(req.timeout_ms)?;
            let _ = build_dtaq_name(&req.library, &req.name)?;
            let _ = DataQueueOptions::new(req.ccsid.unwrap_or(DEFAULT_DTAQ_CCSID))
                .map_err(|_| ApiError::BadRequest)?;
            if req.wait_seconds.is_some_and(|s| s > MAX_DTAQ_WAIT_SECONDS) {
                return Err(ApiError::BadRequest.into());
            }
            let key = resolve_dtaq_receive_key(req)?;
            match (req.key_order, key) {
                (None, None) | (Some(_), Some(_)) => {}
                _ => return Err(ApiError::BadRequest.into()),
            }
            let use_stored = req.credentials.validate()?;
            Ok((req.system.clone(), req.selection.clone(), use_stored))
        },
        |req, target| async move {
            let base_timeout = resolve_timeout(req.timeout_ms)?;
            let wait_secs = req.wait_seconds.unwrap_or(0);
            let effective_timeout = if wait_secs > 0 {
                let wait_with_grace = std::time::Duration::from_millis(
                    u64::from(wait_secs).saturating_mul(1000).saturating_add(10_000),
                );
                base_timeout.max(wait_with_grace)
            } else {
                base_timeout
            };
            let queue = build_dtaq_name(&req.library, &req.name)?;
            let opts = DataQueueOptions::new(req.ccsid.unwrap_or(DEFAULT_DTAQ_CCSID))
                .and_then(|o| o.with_timeout(effective_timeout))
                .map_err(|_| ApiError::BadRequest)?;
            let wait = match req.wait_seconds {
                None | Some(0) => DataQueueWait::IMMEDIATE,
                Some(sec) => DataQueueWait::seconds(sec).map_err(|_| ApiError::BadRequest)?,
            };
            let key = resolve_dtaq_receive_key(&req)?;
            let selector = match (req.key_order, key.as_ref()) {
                (Some(order), Some(key)) => DataQueueSelector::Keyed {
                    search: order.into(),
                    key,
                },
                (None, None) => DataQueueSelector::Unkeyed,
                _ => return Err(ApiError::BadRequest.into()),
            };
            let client = build_client(
                &target,
                req.ports.as_ref(),
                Some(Service::DataQueue),
                effective_timeout,
            )?;
            let credentials = req.credentials.into_credentials(target.stored_password)?;
            let conn = client
                .connect(Service::DataQueue, credentials, None)
                .await?;
            let mut dtaq = DataQueueClient::open(conn, opts).await?;
            let read = if req.peek {
                dtaq.peek(&queue, selector, wait).await?
            } else {
                dtaq.receive(&queue, selector, wait).await?
            };
            let _ = dtaq.close().await;
            match read {
                DataQueueRead::Empty => Ok(DtaqReceiveResponse {
                    status: "empty",
                    data_base64: None,
                    text: None,
                    key_base64: None,
                    sender_id_base64: None,
                    sender_id: None,
                }),
                DataQueueRead::Entry(entry) => {
                    let body = entry.expose_body();
                    let text = req
                        .decode_ccsid
                        .and_then(|ccsid| decode_ebcdic_text(body, ccsid));
                    let sender_ccsid = req.ccsid.unwrap_or(DEFAULT_DTAQ_CCSID);
                    let sender_id = entry.expose_sender().and_then(|raw| {
                        decode_ebcdic_text(raw, sender_ccsid)
                            .or_else(|| {
                                (sender_ccsid != DEFAULT_DTAQ_CCSID)
                                    .then(|| decode_ebcdic_text(raw, DEFAULT_DTAQ_CCSID))
                                    .flatten()
                            })
                            .map(|s| s.trim().to_owned())
                    });
                    Ok(DtaqReceiveResponse {
                        status: "entry",
                        data_base64: Some(base64::encode(body)),
                        text,
                        key_base64: entry.expose_key().map(base64::encode),
                        sender_id_base64: entry.expose_sender().map(|s| base64::encode(s)),
                        sender_id,
                    })
                }
            }
        },
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_spool_status_filter_accepts_ibmi_and_ui_values() {
        assert_eq!(parse_spool_status_filter(None).ok(), Some(None));
        assert_eq!(parse_spool_status_filter(Some("*ALL")).ok(), Some(None));
        assert_eq!(parse_spool_status_filter(Some("all")).ok(), Some(None));
        assert_eq!(
            parse_spool_status_filter(Some("*PRINTER")).ok(),
            Some(Some(SpoolStatus::Printing))
        );
        assert_eq!(
            parse_spool_status_filter(Some("printing")).ok(),
            Some(Some(SpoolStatus::Printing))
        );
        assert_eq!(
            parse_spool_status_filter(Some("*PRT")).ok(),
            Some(Some(SpoolStatus::Printing))
        );
        assert_eq!(
            parse_spool_status_filter(Some("*MESSAGE")).ok(),
            Some(Some(SpoolStatus::MessageWaiting))
        );
        assert_eq!(
            parse_spool_status_filter(Some("msgw")).ok(),
            Some(Some(SpoolStatus::MessageWaiting))
        );
        assert_eq!(
            parse_spool_status_filter(Some("message_waiting")).ok(),
            Some(Some(SpoolStatus::MessageWaiting))
        );
        assert_eq!(
            parse_spool_status_filter(Some("*READY")).ok(),
            Some(Some(SpoolStatus::Ready))
        );
        assert_eq!(
            parse_spool_status_filter(Some("*HELD")).ok(),
            Some(Some(SpoolStatus::Held))
        );
        assert_eq!(
            parse_spool_status_filter(Some("*SAVED")).ok(),
            Some(Some(SpoolStatus::Saved))
        );
        assert_eq!(
            parse_spool_status_filter(Some("*OPEN")).ok(),
            Some(Some(SpoolStatus::Open))
        );
        assert_eq!(
            parse_spool_status_filter(Some("*CLOSED")).ok(),
            Some(Some(SpoolStatus::Closed))
        );
        assert_eq!(
            parse_spool_status_filter(Some("*PENDING")).ok(),
            Some(Some(SpoolStatus::Pending))
        );
        assert_eq!(
            parse_spool_status_filter(Some("*DEFERRED")).ok(),
            Some(Some(SpoolStatus::Deferred))
        );
        assert_eq!(
            parse_spool_status_filter(Some("*SENDING")).ok(),
            Some(Some(SpoolStatus::Sending))
        );
        assert_eq!(
            parse_spool_status_filter(Some("*WRITING")).ok(),
            Some(Some(SpoolStatus::Writing))
        );
        assert!(parse_spool_status_filter(Some("*INVALID")).is_err());
    }

    #[test]
    fn dtaq_receive_key_text_encodes_ebcdic_using_decode_or_ccsid() {
        let req: DtaqReceiveRequest = serde_json::from_value(serde_json::json!({
            "system": "sys1",
            "credentials": { "user": "USER1", "use_stored_credential": true },
            "library": "QGPL",
            "name": "MYDTAQ",
            "key_order": "eq",
            "key_text": "ABC"
        }))
        .unwrap();
        let key = resolve_dtaq_receive_key(&req).ok().flatten().unwrap();
        assert_eq!(key.expose(), &[0xC1, 0xC2, 0xC3]);

        let utf8_req: DtaqReceiveRequest = serde_json::from_value(serde_json::json!({
            "system": "sys1",
            "credentials": { "user": "USER1", "use_stored_credential": true },
            "library": "QGPL",
            "name": "MYDTAQ",
            "decode_ccsid": 1208,
            "key_order": "eq",
            "key_text": "ABC"
        }))
        .unwrap();
        let utf8_key = resolve_dtaq_receive_key(&utf8_req).ok().flatten().unwrap();
        assert_eq!(utf8_key.expose(), b"ABC");
    }
}
