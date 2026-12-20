//! Extended IBM i Host Server HTTP endpoints (DTAQ mutations, IFS mutations/limits,
//! Spool HTML/PDF/delete, Job/Spool actions, Program/PCML call & parse, SQL explain/plans,
//! and source/physical file member listing).
use super::{
    Api, ApiError, HostApiError, MAX_HOST_BODY, base64, decode_with_limit, execute_host_op, json,
    no_store,
    ops::{HostCredentials, PortOverrides, build_client, resolve_timeout},
    settings,
};
use crate::{
    application::access::Access,
    printer::pdf::render_scs_pdf,
    settings::{Identifier, SCS_LIMITS},
};
use axum::{
    Extension,
    extract::{Request, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value as JsonValue};
use std::num::NonZeroU32;
use ts5250_hostserver::{
    client::{
        CommandClient, CommandOptions, DataQueueClient, DataQueueMutationOutcome, DataQueueOptions,
        IfsClient, IfsMutationOutcome, IfsOptions, IfsRenamePolicy, IfsWriteEnd, IfsWriteOpen,
        PrintClient, PrintOptions, ReplyDisposition, SpoolMutationOutcome, SpoolTransferEnd,
        database::{
            Database, DatabaseOptions, Deadline, FetchState, PlanCacheOutcome, PlanDetail,
            PlanSummary, ResultCell, capture_self_plan, list_plan_cache,
        },
    },
    data_queue::{
        DataQueueAuthority, DataQueueCreateOptions, DataQueueKey, DataQueueName, DataQueueOrder,
    },
    database::{
        attributes::CommitmentControl,
        cell::CellRef,
        limits::{DatabaseLimits, RetainedLedger, WorkBudget},
        request::{SqlText, StatementKind, TextMode},
        value::ValueRef,
    },
    handshake::Service,
    ifs::{IfsPath, IfsWriteMode, IfsWriteOptions},
    lists::JobNumber,
    numeric::Decimal,
    program::{
        Parameter,
        limits::{Budget, ProgramLimits},
        names::{Library, ObjectName, ProgramName, QualifiedObject},
        pcml::{
            Binding, CompiledNode, CompiledProgram, CompiledSchema, DataType, DimensionKind,
            ElementKind, InputValue, InputValues, OutputKind, OutputNode, PcmlSchema, Usage,
        },
        values::Value as ProgramValue,
        wire::MessageOption,
        xml::Document,
    },
    secret::SecretBytes,
    spool::{SpoolCreatedAt, SpoolId},
};
use ts5250_scs::{
    ScsDecoder,
    spool_html::{SpoolHtmlMeta, SpoolHtmlStyle, render_spool_html_with_limits},
};

const DEFAULT_DTAQ_CCSID: u32 = 37;
const MAX_DTAQ_ENTRY_BYTES: u32 = 64 * 1024;
const MAX_DTAQ_KEY_BYTES: usize = 256;
const DEFAULT_IFS_WRITE_MAX_BYTES: usize = 256 * 1024;
const MAX_IFS_WRITE_BYTES: usize = 512 * 1024;
const DEFAULT_SPOOL_RENDER_MAX_BYTES: usize = 256 * 1024;
const MAX_SPOOL_RENDER_BYTES: usize = 512 * 1024;
const DEFAULT_SPOOL_CCSID: u32 = 939;
const MAX_PROGRAM_ARG_BYTES: usize = 64 * 1024;
const MAX_SQL_CCSID: u16 = 1208;
const MAX_PLAN_ROWS: usize = 200;
const MAX_MEMBER_ROWS: usize = 500;

fn build_dtaq_name(library: &str, name: &str) -> Result<DataQueueName, HostApiError> {
    let lib = ObjectName::new(library).map_err(|_| ApiError::BadRequest)?;
    let queue = ObjectName::new(name).map_err(|_| ApiError::BadRequest)?;
    Ok(DataQueueName::new(lib, queue))
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum MsgOpt {
    None,
    Last,
    All,
}

fn into_message_option(value: Option<MsgOpt>) -> MessageOption {
    match value {
        None | Some(MsgOpt::All) => MessageOption::All,
        Some(MsgOpt::None) => MessageOption::None,
        Some(MsgOpt::Last) => MessageOption::Last,
    }
}

#[derive(Serialize)]
struct CommandMessageView {
    code_point: u16,
    severity: Option<u32>,
    field_count: usize,
    fields_base64: Vec<String>,
}

fn collect_messages(reply: &ts5250_hostserver::program::wire::CallReply) -> Vec<CommandMessageView> {
    reply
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
        .collect()
}

// ---------------------------------------------------------------------------
// 1. POST /api/host/dtaq/create
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DtaqCreateRequest {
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
    max_entry_length: u32,
    #[serde(default)]
    sequence: Option<DtaqSequence>,
    #[serde(default)]
    key_length: Option<u16>,
    #[serde(default)]
    authority: Option<DtaqAuthority>,
    #[serde(default)]
    sender_id: bool,
    #[serde(default)]
    force_storage: bool,
    #[serde(default)]
    description: Option<String>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum DtaqSequence {
    Fifo,
    Lifo,
    Keyed,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum DtaqAuthority {
    All,
    Change,
    Exclude,
    Use,
    Libcrtaut,
}

#[derive(Serialize)]
struct MutationOutcomeResponse {
    outcome: &'static str,
}

fn build_dtaq_order(
    seq: Option<DtaqSequence>,
    key_length: Option<u16>,
) -> Result<DataQueueOrder, HostApiError> {
    match seq.unwrap_or(DtaqSequence::Fifo) {
        DtaqSequence::Fifo => Ok(DataQueueOrder::Fifo),
        DtaqSequence::Lifo => Ok(DataQueueOrder::Lifo),
        DtaqSequence::Keyed => {
            let key_bytes = key_length.ok_or(ApiError::BadRequest)?;
            if key_bytes == 0 || usize::from(key_bytes) > MAX_DTAQ_KEY_BYTES {
                return Err(ApiError::BadRequest.into());
            }
            Ok(DataQueueOrder::Keyed { key_bytes })
        }
    }
}

pub(in crate::application) async fn dtaq_create(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    request: Request,
) -> Response {
    execute_host_op(
        api,
        access,
        request,
        |req: &DtaqCreateRequest| {
            let _ = resolve_timeout(req.timeout_ms)?;
            let _ = build_dtaq_name(&req.library, &req.name)?;
            let _ = DataQueueOptions::new(req.ccsid.unwrap_or(DEFAULT_DTAQ_CCSID))
                .map_err(|_| ApiError::BadRequest)?;
            let order = build_dtaq_order(req.sequence, req.key_length)?;
            if req.max_entry_length == 0 || req.max_entry_length > MAX_DTAQ_ENTRY_BYTES {
                return Err(ApiError::BadRequest.into());
            }
            let _ = DataQueueCreateOptions::new(req.max_entry_length, order)
                .map_err(|_| ApiError::BadRequest)?;
            let use_stored = req.credentials.validate()?;
            Ok((req.system.clone(), req.selection.clone(), use_stored))
        },
        |req, target| async move {
            let timeout = resolve_timeout(req.timeout_ms)?;
            let queue = build_dtaq_name(&req.library, &req.name)?;
            let order = build_dtaq_order(req.sequence, req.key_length)?;
            let authority = match req.authority.unwrap_or(DtaqAuthority::Libcrtaut) {
                DtaqAuthority::All => DataQueueAuthority::All,
                DtaqAuthority::Change => DataQueueAuthority::Change,
                DtaqAuthority::Exclude => DataQueueAuthority::Exclude,
                DtaqAuthority::Use => DataQueueAuthority::Use,
                DtaqAuthority::Libcrtaut => DataQueueAuthority::LibraryCreateAuthority,
            };
            let desc = req.description.unwrap_or_default();
            let create_opts = DataQueueCreateOptions::new(req.max_entry_length, order)
                .map_err(|_| ApiError::BadRequest)?
                .with_authority(authority)
                .with_sender_information(req.sender_id)
                .with_forced_storage(req.force_storage)
                .with_description(&desc);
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
            let outcome = dtaq.create(&queue, create_opts).await;
            let _ = dtaq.close().await;
            match outcome {
                DataQueueMutationOutcome::Acknowledged => Ok(MutationOutcomeResponse {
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

// ---------------------------------------------------------------------------
// 2. POST /api/host/dtaq/clear
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DtaqClearRequest {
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
    key_base64: Option<String>,
}

pub(in crate::application) async fn dtaq_clear(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    request: Request,
) -> Response {
    execute_host_op(
        api,
        access,
        request,
        |req: &DtaqClearRequest| {
            let _ = resolve_timeout(req.timeout_ms)?;
            let _ = build_dtaq_name(&req.library, &req.name)?;
            let _ = DataQueueOptions::new(req.ccsid.unwrap_or(DEFAULT_DTAQ_CCSID))
                .map_err(|_| ApiError::BadRequest)?;
            if let Some(k) = req.key_base64.as_deref() {
                let bytes = base64::decode(k, MAX_DTAQ_KEY_BYTES).ok_or(ApiError::BadRequest)?;
                DataQueueKey::new(SecretBytes::new(bytes)).map_err(|_| ApiError::BadRequest)?;
            }
            let use_stored = req.credentials.validate()?;
            Ok((req.system.clone(), req.selection.clone(), use_stored))
        },
        |req, target| async move {
            let timeout = resolve_timeout(req.timeout_ms)?;
            let queue = build_dtaq_name(&req.library, &req.name)?;
            let opts = DataQueueOptions::new(req.ccsid.unwrap_or(DEFAULT_DTAQ_CCSID))
                .and_then(|o| o.with_timeout(timeout))
                .map_err(|_| ApiError::BadRequest)?;
            let key = match req.key_base64.as_deref() {
                None => None,
                Some(k) => {
                    let bytes =
                        base64::decode(k, MAX_DTAQ_KEY_BYTES).ok_or(ApiError::BadRequest)?;
                    Some(
                        DataQueueKey::new(SecretBytes::new(bytes))
                            .map_err(|_| ApiError::BadRequest)?,
                    )
                }
            };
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
            let outcome = match key.as_ref() {
                Some(key) => dtaq.clear_key(&queue, key).await,
                None => dtaq.clear_all(&queue).await,
            };
            let _ = dtaq.close().await;
            match outcome {
                DataQueueMutationOutcome::Acknowledged => Ok(MutationOutcomeResponse {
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

// ---------------------------------------------------------------------------
// 3. POST /api/host/dtaq/delete
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DtaqDeleteRequest {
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

pub(in crate::application) async fn dtaq_delete(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    request: Request,
) -> Response {
    execute_host_op(
        api,
        access,
        request,
        |req: &DtaqDeleteRequest| {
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
            let outcome = dtaq.delete(&queue).await;
            let _ = dtaq.close().await;
            match outcome {
                DataQueueMutationOutcome::Acknowledged => Ok(MutationOutcomeResponse {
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

// ---------------------------------------------------------------------------
// 4. GET /api/host/ifs/limits
// ---------------------------------------------------------------------------

#[derive(Serialize)]
struct IfsLimitsResponse {
    max_read_bytes: usize,
    max_write_bytes: usize,
    default_write_bytes: usize,
    max_request_body_bytes: usize,
}

pub(in crate::application) async fn ifs_limits(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
) -> Response {
    let principal = match access.require() {
        Ok(p) => p,
        Err(err) => return no_store(err.into_response()),
    };
    let reply = json(
        StatusCode::OK,
        IfsLimitsResponse {
            max_read_bytes: 256 * 1024,
            max_write_bytes: MAX_IFS_WRITE_BYTES,
            default_write_bytes: DEFAULT_IFS_WRITE_MAX_BYTES,
            max_request_body_bytes: MAX_HOST_BODY,
        },
    );
    no_store(api.publish(&principal, reply))
}

// ---------------------------------------------------------------------------
// 5. POST /api/host/ifs/write
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct IfsWriteRequest {
    system: Identifier,
    #[serde(default, deserialize_with = "crate::settings::deserialize_object")]
    selection: settings::Selection,
    #[serde(default)]
    ports: Option<PortOverrides>,
    timeout_ms: Option<u64>,
    credentials: HostCredentials,
    path: String,
    #[serde(default)]
    mode: Option<IfsWriteModeParam>,
    #[serde(default)]
    offset: Option<u64>,
    #[serde(default)]
    bytes_base64: Option<String>,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    ccsid: Option<u16>,
    #[serde(default)]
    force_to_storage: bool,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum IfsWriteModeParam {
    CreateNew,
    ReplaceExisting,
    UpdateExisting,
}

#[derive(Serialize)]
struct IfsWriteResponse {
    open: &'static str,
    status: &'static str,
    acknowledged_bytes: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    unwritten_in_last_request: Option<usize>,
}

fn resolve_ifs_write_mode(
    mode: Option<IfsWriteModeParam>,
    offset: Option<u64>,
) -> IfsWriteMode {
    match mode.unwrap_or(IfsWriteModeParam::ReplaceExisting) {
        IfsWriteModeParam::CreateNew => IfsWriteMode::CreateNew,
        IfsWriteModeParam::ReplaceExisting => IfsWriteMode::ReplaceExisting,
        IfsWriteModeParam::UpdateExisting => IfsWriteMode::UpdateExisting {
            offset: offset.unwrap_or(0),
        },
    }
}

pub(in crate::application) async fn ifs_write(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    request: Request,
) -> Response {
    execute_host_op(
        api,
        access,
        request,
        |req: &IfsWriteRequest| {
            let _ = resolve_timeout(req.timeout_ms)?;
            let _ = IfsPath::new(&req.path).map_err(|_| ApiError::BadRequest)?;
            match (req.bytes_base64.as_deref(), req.text.as_deref()) {
                (Some(b64), None) => {
                    let _ = base64::decode(b64, MAX_IFS_WRITE_BYTES)
                        .ok_or(ApiError::BadRequest)?;
                }
                (None, Some(text)) => {
                    if text.len() > MAX_IFS_WRITE_BYTES {
                        return Err(ApiError::BadRequest.into());
                    }
                }
                (None, None) => {}
                (Some(_), Some(_)) => return Err(ApiError::BadRequest.into()),
            }
            let use_stored = req.credentials.validate()?;
            Ok((req.system.clone(), req.selection.clone(), use_stored))
        },
        |req, target| async move {
            let timeout = resolve_timeout(req.timeout_ms)?;
            let path = IfsPath::new(&req.path).map_err(|_| ApiError::BadRequest)?;
            let write_mode = resolve_ifs_write_mode(req.mode, req.offset);
            let write_opts = IfsWriteOptions::new(write_mode)
                .with_force_to_storage(req.force_to_storage);
            let client = build_client(&target, req.ports.as_ref(), Some(Service::File), timeout)?;
            let credentials = req.credentials.into_credentials(target.stored_password)?;
            let conn = client.connect(Service::File, credentials, None).await?;
            let ifs_opts = IfsOptions::default()
                .with_timeout(timeout)
                .map_err(|_| ApiError::BadRequest)?;
            let mut ifs = IfsClient::open(conn, ifs_opts).await?;
            let result = match (req.bytes_base64.as_deref(), req.text.as_deref()) {
                (Some(b64), None) => {
                    let data = base64::decode(b64, MAX_IFS_WRITE_BYTES)
                        .ok_or(ApiError::BadRequest)?;
                    ifs.write_file(&path, &data, write_opts).await
                }
                (None, Some(text)) => {
                    let ccsid = req.ccsid.unwrap_or(1208);
                    ifs.write_text_file(&path, text, ccsid, write_opts).await
                }
                (None, None) => ifs.create_file(&path).await,
                (Some(_), Some(_)) => return Err(ApiError::BadRequest.into()),
            };
            let _ = ifs.close().await;
            let open = match result.open() {
                IfsWriteOpen::NotSent => "not_sent",
                IfsWriteOpen::Refused => "refused",
                IfsWriteOpen::Unknown => "unknown",
                IfsWriteOpen::Acknowledged(_) => "acknowledged",
            };
            match result.end() {
                IfsWriteEnd::Complete => Ok(IfsWriteResponse {
                    open,
                    status: "complete",
                    acknowledged_bytes: result.acknowledged_bytes(),
                    unwritten_in_last_request: None,
                }),
                IfsWriteEnd::Partial {
                    unwritten_in_last_request,
                } => Ok(IfsWriteResponse {
                    open,
                    status: "partial",
                    acknowledged_bytes: result.acknowledged_bytes(),
                    unwritten_in_last_request: Some(*unwritten_in_last_request),
                }),
                IfsWriteEnd::Failed(failure) => Err(HostApiError::from(failure)),
            }
        },
    )
    .await
}

// ---------------------------------------------------------------------------
// 6. POST /api/host/ifs/mkdir
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct IfsPathRequest {
    system: Identifier,
    #[serde(default, deserialize_with = "crate::settings::deserialize_object")]
    selection: settings::Selection,
    #[serde(default)]
    ports: Option<PortOverrides>,
    timeout_ms: Option<u64>,
    credentials: HostCredentials,
    path: String,
}

pub(in crate::application) async fn ifs_mkdir(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    request: Request,
) -> Response {
    execute_host_op(
        api,
        access,
        request,
        |req: &IfsPathRequest| {
            let _ = resolve_timeout(req.timeout_ms)?;
            let _ = IfsPath::new(&req.path).map_err(|_| ApiError::BadRequest)?;
            let use_stored = req.credentials.validate()?;
            Ok((req.system.clone(), req.selection.clone(), use_stored))
        },
        |req, target| async move {
            let timeout = resolve_timeout(req.timeout_ms)?;
            let path = IfsPath::new(&req.path).map_err(|_| ApiError::BadRequest)?;
            let client = build_client(&target, req.ports.as_ref(), Some(Service::File), timeout)?;
            let credentials = req.credentials.into_credentials(target.stored_password)?;
            let conn = client.connect(Service::File, credentials, None).await?;
            let ifs_opts = IfsOptions::default()
                .with_timeout(timeout)
                .map_err(|_| ApiError::BadRequest)?;
            let mut ifs = IfsClient::open(conn, ifs_opts).await?;
            let outcome = ifs.create_directory(&path).await;
            let _ = ifs.close().await;
            match outcome {
                IfsMutationOutcome::Acknowledged => Ok(MutationOutcomeResponse {
                    outcome: "acknowledged",
                }),
                IfsMutationOutcome::NotSent(err)
                | IfsMutationOutcome::Refused(err)
                | IfsMutationOutcome::Unknown(err) => Err(HostApiError::from(&err)),
            }
        },
    )
    .await
}

// ---------------------------------------------------------------------------
// 7. POST /api/host/ifs/rename
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct IfsRenameRequest {
    system: Identifier,
    #[serde(default, deserialize_with = "crate::settings::deserialize_object")]
    selection: settings::Selection,
    #[serde(default)]
    ports: Option<PortOverrides>,
    timeout_ms: Option<u64>,
    credentials: HostCredentials,
    source: String,
    destination: String,
    #[serde(default)]
    replace: bool,
}

pub(in crate::application) async fn ifs_rename(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    request: Request,
) -> Response {
    execute_host_op(
        api,
        access,
        request,
        |req: &IfsRenameRequest| {
            let _ = resolve_timeout(req.timeout_ms)?;
            let _ = IfsPath::new(&req.source).map_err(|_| ApiError::BadRequest)?;
            let _ = IfsPath::new(&req.destination).map_err(|_| ApiError::BadRequest)?;
            let use_stored = req.credentials.validate()?;
            Ok((req.system.clone(), req.selection.clone(), use_stored))
        },
        |req, target| async move {
            let timeout = resolve_timeout(req.timeout_ms)?;
            let source = IfsPath::new(&req.source).map_err(|_| ApiError::BadRequest)?;
            let destination = IfsPath::new(&req.destination).map_err(|_| ApiError::BadRequest)?;
            let policy = if req.replace {
                IfsRenamePolicy::Replace
            } else {
                IfsRenamePolicy::NoReplace
            };
            let client = build_client(&target, req.ports.as_ref(), Some(Service::File), timeout)?;
            let credentials = req.credentials.into_credentials(target.stored_password)?;
            let conn = client.connect(Service::File, credentials, None).await?;
            let ifs_opts = IfsOptions::default()
                .with_timeout(timeout)
                .map_err(|_| ApiError::BadRequest)?;
            let mut ifs = IfsClient::open(conn, ifs_opts).await?;
            let outcome = ifs.rename_with_policy(&source, &destination, policy).await;
            let _ = ifs.close().await;
            match outcome {
                IfsMutationOutcome::Acknowledged => Ok(MutationOutcomeResponse {
                    outcome: "acknowledged",
                }),
                IfsMutationOutcome::NotSent(err)
                | IfsMutationOutcome::Refused(err)
                | IfsMutationOutcome::Unknown(err) => Err(HostApiError::from(&err)),
            }
        },
    )
    .await
}

// ---------------------------------------------------------------------------
// 8. POST /api/host/ifs/delete
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct IfsDeleteRequest {
    system: Identifier,
    #[serde(default, deserialize_with = "crate::settings::deserialize_object")]
    selection: settings::Selection,
    #[serde(default)]
    ports: Option<PortOverrides>,
    timeout_ms: Option<u64>,
    credentials: HostCredentials,
    path: String,
    #[serde(default)]
    directory: bool,
}

pub(in crate::application) async fn ifs_delete(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    request: Request,
) -> Response {
    execute_host_op(
        api,
        access,
        request,
        |req: &IfsDeleteRequest| {
            let _ = resolve_timeout(req.timeout_ms)?;
            let _ = IfsPath::new(&req.path).map_err(|_| ApiError::BadRequest)?;
            let use_stored = req.credentials.validate()?;
            Ok((req.system.clone(), req.selection.clone(), use_stored))
        },
        |req, target| async move {
            let timeout = resolve_timeout(req.timeout_ms)?;
            let path = IfsPath::new(&req.path).map_err(|_| ApiError::BadRequest)?;
            let client = build_client(&target, req.ports.as_ref(), Some(Service::File), timeout)?;
            let credentials = req.credentials.into_credentials(target.stored_password)?;
            let conn = client.connect(Service::File, credentials, None).await?;
            let ifs_opts = IfsOptions::default()
                .with_timeout(timeout)
                .map_err(|_| ApiError::BadRequest)?;
            let mut ifs = IfsClient::open(conn, ifs_opts).await?;
            let outcome = if req.directory {
                ifs.remove_directory(&path).await
            } else {
                ifs.delete_file(&path).await
            };
            let _ = ifs.close().await;
            match outcome {
                IfsMutationOutcome::Acknowledged => Ok(MutationOutcomeResponse {
                    outcome: "acknowledged",
                }),
                IfsMutationOutcome::NotSent(err)
                | IfsMutationOutcome::Refused(err)
                | IfsMutationOutcome::Unknown(err) => Err(HostApiError::from(&err)),
            }
        },
    )
    .await
}

// ---------------------------------------------------------------------------
// 9–11. POST /api/host/spool/{html,pdf,delete}
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SpoolTargetRequest {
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
    #[serde(default)]
    ccsid: Option<u32>,
}

fn build_spool_id(req: &SpoolTargetRequest) -> Result<SpoolId, HostApiError> {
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

#[derive(Serialize)]
struct SpoolHtmlResponse {
    html: String,
    pages: usize,
    truncated_tail: bool,
    bytes_read: usize,
    eof: bool,
}

#[derive(Serialize)]
struct SpoolPdfResponse {
    pdf_base64: String,
    pages: usize,
    truncated_tail: bool,
    bytes_read: usize,
    eof: bool,
}

pub(in crate::application) async fn spool_html(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    request: Request,
) -> Response {
    execute_host_op(
        api,
        access,
        request,
        |req: &SpoolTargetRequest| {
            let _ = resolve_timeout(req.timeout_ms)?;
            let _ = build_spool_id(req)?;
            let max_bytes = req.max_bytes.unwrap_or(DEFAULT_SPOOL_RENDER_MAX_BYTES);
            if max_bytes == 0 || max_bytes > MAX_SPOOL_RENDER_BYTES {
                return Err(ApiError::BadRequest.into());
            }
            let _ = ScsDecoder::with_limits(req.ccsid.unwrap_or(DEFAULT_SPOOL_CCSID), SCS_LIMITS)
                .map_err(|_| ApiError::BadRequest)?;
            let use_stored = req.credentials.validate()?;
            Ok((req.system.clone(), req.selection.clone(), use_stored))
        },
        |req, target| async move {
            let timeout = resolve_timeout(req.timeout_ms)?;
            let max_bytes = req.max_bytes.unwrap_or(DEFAULT_SPOOL_RENDER_MAX_BYTES);
            let ccsid = req.ccsid.unwrap_or(DEFAULT_SPOOL_CCSID);
            let id = build_spool_id(&req)?;
            let client = build_client(&target, req.ports.as_ref(), Some(Service::Print), timeout)?;
            let credentials = req.credentials.into_credentials(target.stored_password)?;
            let conn = client.connect(Service::Print, credentials, None).await?;
            let print_opts = PrintOptions::default()
                .with_timeout(timeout)
                .map_err(|_| ApiError::BadRequest)?;
            let mut print = PrintClient::open(conn, print_opts).await?;
            let read_opts = ts5250_hostserver::spool::SpoolReadOptions::new(max_bytes, 4096, 128)
                .and_then(|o| o.with_wire_bytes(max_bytes.saturating_mul(2).max(65536)))
                .map_err(|_| ApiError::BadRequest)?;
            let result = print.read_spooled_file(&id, read_opts).await;
            let _ = print.close().await;
            if let SpoolTransferEnd::Failed(failure) = result.end() {
                return Err(HostApiError::from(failure));
            }
            let raw = result.body();
            let mut decoder =
                ScsDecoder::with_limits(ccsid, SCS_LIMITS).map_err(|_| ApiError::BadRequest)?;
            let pages = decoder.decode(raw).map_err(|_| ApiError::Unavailable)?;
            let html = render_spool_html_with_limits(
                &pages,
                &SpoolHtmlMeta::default(),
                &SpoolHtmlStyle::default(),
                SCS_LIMITS,
            )
            .map_err(|_| ApiError::Unavailable)?;
            Ok(SpoolHtmlResponse {
                html,
                pages: pages.len(),
                truncated_tail: false,
                bytes_read: raw.len(),
                eof: matches!(result.end(), SpoolTransferEnd::Eof),
            })
        },
    )
    .await
}

pub(in crate::application) async fn spool_pdf(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    request: Request,
) -> Response {
    execute_host_op(
        api,
        access,
        request,
        |req: &SpoolTargetRequest| {
            let _ = resolve_timeout(req.timeout_ms)?;
            let _ = build_spool_id(req)?;
            let max_bytes = req.max_bytes.unwrap_or(DEFAULT_SPOOL_RENDER_MAX_BYTES);
            if max_bytes == 0 || max_bytes > MAX_SPOOL_RENDER_BYTES {
                return Err(ApiError::BadRequest.into());
            }
            let _ = ScsDecoder::with_limits(req.ccsid.unwrap_or(DEFAULT_SPOOL_CCSID), SCS_LIMITS)
                .map_err(|_| ApiError::BadRequest)?;
            let use_stored = req.credentials.validate()?;
            Ok((req.system.clone(), req.selection.clone(), use_stored))
        },
        |req, target| async move {
            let timeout = resolve_timeout(req.timeout_ms)?;
            let max_bytes = req.max_bytes.unwrap_or(DEFAULT_SPOOL_RENDER_MAX_BYTES);
            let ccsid = req.ccsid.unwrap_or(DEFAULT_SPOOL_CCSID);
            let id = build_spool_id(&req)?;
            let client = build_client(&target, req.ports.as_ref(), Some(Service::Print), timeout)?;
            let credentials = req.credentials.into_credentials(target.stored_password)?;
            let conn = client.connect(Service::Print, credentials, None).await?;
            let print_opts = PrintOptions::default()
                .with_timeout(timeout)
                .map_err(|_| ApiError::BadRequest)?;
            let mut print = PrintClient::open(conn, print_opts).await?;
            let read_opts = ts5250_hostserver::spool::SpoolReadOptions::new(max_bytes, 4096, 128)
                .and_then(|o| o.with_wire_bytes(max_bytes.saturating_mul(2).max(65536)))
                .map_err(|_| ApiError::BadRequest)?;
            let result = print.read_spooled_file(&id, read_opts).await;
            let _ = print.close().await;
            if let SpoolTransferEnd::Failed(failure) = result.end() {
                return Err(HostApiError::from(failure));
            }
            let raw = result.body();
            let mut decoder =
                ScsDecoder::with_limits(ccsid, SCS_LIMITS).map_err(|_| ApiError::BadRequest)?;
            let pages = decoder.decode(raw).map_err(|_| ApiError::Unavailable)?;
            let pdf_bytes = render_scs_pdf(&pages).map_err(|_| ApiError::Unavailable)?;
            Ok(SpoolPdfResponse {
                pdf_base64: base64::encode(&pdf_bytes),
                pages: pages.len(),
                truncated_tail: false,
                bytes_read: raw.len(),
                eof: matches!(result.end(), SpoolTransferEnd::Eof),
            })
        },
    )
    .await
}

pub(in crate::application) async fn spool_delete(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    request: Request,
) -> Response {
    execute_host_op(
        api,
        access,
        request,
        |req: &SpoolTargetRequest| {
            let _ = resolve_timeout(req.timeout_ms)?;
            let _ = build_spool_id(req)?;
            let use_stored = req.credentials.validate()?;
            Ok((req.system.clone(), req.selection.clone(), use_stored))
        },
        |req, target| async move {
            let timeout = resolve_timeout(req.timeout_ms)?;
            let id = build_spool_id(&req)?;
            let client = build_client(&target, req.ports.as_ref(), Some(Service::Print), timeout)?;
            let credentials = req.credentials.into_credentials(target.stored_password)?;
            let conn = client.connect(Service::Print, credentials, None).await?;
            let print_opts = PrintOptions::default()
                .with_timeout(timeout)
                .map_err(|_| ApiError::BadRequest)?;
            let mut print = PrintClient::open(conn, print_opts).await?;
            let outcome = print.delete_spooled_file(&id).await;
            let _ = print.close().await;
            match outcome {
                SpoolMutationOutcome::Acknowledged => Ok(MutationOutcomeResponse {
                    outcome: "acknowledged",
                }),
                SpoolMutationOutcome::Refused(err)
                | SpoolMutationOutcome::NotSent(err)
                | SpoolMutationOutcome::Unknown(err) => Err(HostApiError::from(&err)),
            }
        },
    )
    .await
}

// ---------------------------------------------------------------------------
// 12. POST /api/host/action (HLDJOB / RLSJOB / ENDJOB / HLDSPLF / RLSSPLF / DLTSPLF)
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HostActionRequest {
    system: Identifier,
    #[serde(default, deserialize_with = "crate::settings::deserialize_object")]
    selection: settings::Selection,
    #[serde(default)]
    ports: Option<PortOverrides>,
    timeout_ms: Option<u64>,
    credentials: HostCredentials,
    action: HostActionKind,
    job_name: String,
    job_user: String,
    job_number: String,
    #[serde(default)]
    spool_name: Option<String>,
    #[serde(default)]
    spool_number: Option<i32>,
    #[serde(default)]
    end_option: Option<EndJobOption>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum HostActionKind {
    HoldJob,
    ReleaseJob,
    EndJob,
    HoldSpool,
    ReleaseSpool,
    DeleteSpool,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum EndJobOption {
    Cntrld,
    Immed,
}

#[derive(Serialize)]
struct HostActionResponse {
    command: String,
    return_code: u16,
    disposition: &'static str,
    messages: Vec<CommandMessageView>,
}

/// Build a strictly validated IBM i CL command for job/spool lifecycle actions.
/// Every component is validated with `ObjectName` / `JobNumber` so injection is impossible.
fn build_action_command(req: &HostActionRequest) -> Result<String, HostApiError> {
    let job_name = ObjectName::new(&req.job_name).map_err(|_| ApiError::BadRequest)?;
    let job_user = ObjectName::new(&req.job_user).map_err(|_| ApiError::BadRequest)?;
    let job_number = JobNumber::new(&req.job_number).map_err(|_| ApiError::BadRequest)?;
    let qualified_job = format!(
        "{}/{}/{}",
        job_number.expose(),
        job_user.expose(),
        job_name.expose()
    );
    match req.action {
        HostActionKind::HoldJob => Ok(format!("HLDJOB JOB({qualified_job})")),
        HostActionKind::ReleaseJob => Ok(format!("RLSJOB JOB({qualified_job})")),
        HostActionKind::EndJob => {
            let opt = match req.end_option.unwrap_or(EndJobOption::Cntrld) {
                EndJobOption::Cntrld => "*CNTRLD",
                EndJobOption::Immed => "*IMMED",
            };
            Ok(format!("ENDJOB JOB({qualified_job}) OPTION({opt})"))
        }
        HostActionKind::HoldSpool
        | HostActionKind::ReleaseSpool
        | HostActionKind::DeleteSpool => {
            let spool_name = req
                .spool_name
                .as_deref()
                .ok_or(ApiError::BadRequest)
                .and_then(|n| ObjectName::new(n).map_err(|_| ApiError::BadRequest))?;
            let spool_number = req.spool_number.ok_or(ApiError::BadRequest)?;
            if spool_number <= 0 {
                return Err(ApiError::BadRequest.into());
            }
            let verb = match req.action {
                HostActionKind::HoldSpool => "HLDSPLF",
                HostActionKind::ReleaseSpool => "RLSSPLF",
                HostActionKind::DeleteSpool => "DLTSPLF",
                _ => unreachable!(),
            };
            Ok(format!(
                "{verb} FILE({}) JOB({qualified_job}) SPLNBR({spool_number})",
                spool_name.expose()
            ))
        }
    }
}

pub(in crate::application) async fn host_action(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    request: Request,
) -> Response {
    execute_host_op(
        api,
        access,
        request,
        |req: &HostActionRequest| {
            let _ = resolve_timeout(req.timeout_ms)?;
            let _ = build_action_command(req)?;
            let use_stored = req.credentials.validate()?;
            Ok((req.system.clone(), req.selection.clone(), use_stored))
        },
        |req, target| async move {
            let timeout = resolve_timeout(req.timeout_ms)?;
            let cl_cmd = build_action_command(&req)?;
            let client =
                build_client(&target, req.ports.as_ref(), Some(Service::Command), timeout)?;
            let credentials = req.credentials.into_credentials(target.stored_password)?;
            let conn = client.connect(Service::Command, credentials, None).await?;
            let options = CommandOptions::default()
                .with_timeout(timeout)
                .map_err(|_| ApiError::BadRequest)?;
            let mut cmd = CommandClient::open(conn, options).await?;
            let reply = cmd.run_command(cl_cmd.clone(), MessageOption::All).await?;
            let disposition = match reply.disposition() {
                ReplyDisposition::Ready => "ready",
                ReplyDisposition::Closed => "closed",
            };
            let return_code = reply.reply().return_code();
            let messages = collect_messages(reply.reply());
            let _ = cmd.close().await;
            Ok(HostActionResponse {
                command: cl_cmd,
                return_code,
                disposition,
                messages,
            })
        },
    )
    .await
}

// ---------------------------------------------------------------------------
// 13. POST /api/host/program (Direct ProgramCall)
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProgramCallRequest {
    system: Identifier,
    #[serde(default, deserialize_with = "crate::settings::deserialize_object")]
    selection: settings::Selection,
    #[serde(default)]
    ports: Option<PortOverrides>,
    timeout_ms: Option<u64>,
    credentials: HostCredentials,
    library: String,
    program: String,
    #[serde(default)]
    parameters: Vec<ProgramParamSpec>,
    #[serde(default)]
    message_option: Option<MsgOpt>,
}

#[derive(Deserialize)]
#[serde(tag = "usage", rename_all = "snake_case", deny_unknown_fields)]
enum ProgramParamSpec {
    Input {
        data_base64: String,
    },
    Output {
        length: usize,
    },
    InputOutput {
        data_base64: String,
        #[serde(default)]
        output_length: Option<usize>,
    },
    Null,
}

#[derive(Serialize)]
struct ProgramOutputView {
    index: usize,
    data_base64: String,
    length: usize,
}

#[derive(Serialize)]
struct ProgramCallResponse {
    return_code: u16,
    disposition: &'static str,
    outputs: Vec<ProgramOutputView>,
    messages: Vec<CommandMessageView>,
}

fn parse_program_name(library: &str, program: &str) -> Result<ProgramName, HostApiError> {
    let lib = match library {
        "*LIBL" => Library::LibraryList,
        "*CURLIB" => Library::Current,
        other => Library::Name(ObjectName::new(other).map_err(|_| ApiError::BadRequest)?),
    };
    let name = ObjectName::new(program).map_err(|_| ApiError::BadRequest)?;
    Ok(ProgramName::new(QualifiedObject::new(lib, name)))
}

fn build_program_params(specs: &[ProgramParamSpec]) -> Result<Vec<Parameter>, HostApiError> {
    let mut out = Vec::with_capacity(specs.len());
    for spec in specs {
        match spec {
            ProgramParamSpec::Input { data_base64 } => {
                let bytes = base64::decode(data_base64, MAX_PROGRAM_ARG_BYTES)
                    .ok_or(ApiError::BadRequest)?;
                out.push(Parameter::input(SecretBytes::new(bytes)));
            }
            ProgramParamSpec::Output { length } => {
                if *length == 0 || *length > MAX_PROGRAM_ARG_BYTES {
                    return Err(ApiError::BadRequest.into());
                }
                out.push(Parameter::output(*length).map_err(|_| ApiError::BadRequest)?);
            }
            ProgramParamSpec::InputOutput {
                data_base64,
                output_length,
            } => {
                let bytes = base64::decode(data_base64, MAX_PROGRAM_ARG_BYTES)
                    .ok_or(ApiError::BadRequest)?;
                let cap = output_length.unwrap_or(bytes.len());
                if cap == 0 || cap > MAX_PROGRAM_ARG_BYTES {
                    return Err(ApiError::BadRequest.into());
                }
                out.push(
                    Parameter::input_output(SecretBytes::new(bytes), cap)
                        .map_err(|_| ApiError::BadRequest)?,
                );
            }
            ProgramParamSpec::Null => out.push(Parameter::Null),
        }
    }
    Ok(out)
}

pub(in crate::application) async fn program_call(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    request: Request,
) -> Response {
    execute_host_op(
        api,
        access,
        request,
        |req: &ProgramCallRequest| {
            let _ = resolve_timeout(req.timeout_ms)?;
            let _ = parse_program_name(&req.library, &req.program)?;
            let _ = build_program_params(&req.parameters)?;
            let use_stored = req.credentials.validate()?;
            Ok((req.system.clone(), req.selection.clone(), use_stored))
        },
        |req, target| async move {
            let timeout = resolve_timeout(req.timeout_ms)?;
            let name = parse_program_name(&req.library, &req.program)?;
            let params = build_program_params(&req.parameters)?;
            let client =
                build_client(&target, req.ports.as_ref(), Some(Service::Command), timeout)?;
            let credentials = req.credentials.into_credentials(target.stored_password)?;
            let conn = client.connect(Service::Command, credentials, None).await?;
            let options = CommandOptions::default()
                .with_timeout(timeout)
                .map_err(|_| ApiError::BadRequest)?;
            let mut cmd = CommandClient::open(conn, options).await?;
            let reply = cmd
                .call_program(name, params, into_message_option(req.message_option))
                .await?;
            let disposition = match reply.disposition() {
                ReplyDisposition::Ready => "ready",
                ReplyDisposition::Closed => "closed",
            };
            let return_code = reply.reply().return_code();
            let mut outputs = Vec::new();
            for idx in 0..reply.reply().output_count() {
                if let Some(output) = reply.reply().output(idx) {
                    let bytes = output
                        .expose_stored_prefix()
                        .unwrap_or_else(|_| output.expose_body());
                    outputs.push(ProgramOutputView {
                        index: output.argument_index(),
                        data_base64: base64::encode(bytes),
                        length: bytes.len(),
                    });
                }
            }
            let messages = collect_messages(reply.reply());
            let _ = cmd.close().await;
            Ok(ProgramCallResponse {
                return_code,
                disposition,
                outputs,
                messages,
            })
        },
    )
    .await
}

// ---------------------------------------------------------------------------
// 14 & 15. POST /api/host/pcml/parse & POST /api/host/pcml/call
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PcmlParseRequest {
    xml: String,
}

#[derive(Serialize)]
struct PcmlFieldView {
    name: String,
    kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    data_type: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    usage: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    length: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    precision: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    count: Option<u32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    children: Vec<PcmlFieldView>,
}

#[derive(Serialize)]
struct PcmlProgramView {
    name: String,
    target_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    library: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    entrypoint: Option<String>,
    fields: Vec<PcmlFieldView>,
}

#[derive(Serialize)]
struct PcmlParseResponse {
    programs: Vec<PcmlProgramView>,
}

fn data_type_name(dt: DataType) -> &'static str {
    match dt {
        DataType::Char => "char",
        DataType::Int => "int",
        DataType::Packed => "packed",
        DataType::Zoned => "zoned",
        DataType::Float => "float",
        DataType::Byte => "byte",
        DataType::Struct => "struct",
    }
}

fn usage_name(u: Usage) -> &'static str {
    match u {
        Usage::Input => "input",
        Usage::Output => "output",
        Usage::InputOutput => "inputoutput",
        Usage::Inherit => "inherit",
    }
}

fn build_pcml_field_view(node: CompiledNode<'_>) -> PcmlFieldView {
    let source = node.source();
    let kind = match source.kind() {
        ElementKind::Data => "data",
        ElementKind::Struct => "struct",
        ElementKind::Program => "program",
        ElementKind::Pcml => "pcml",
        ElementKind::Whitespace => "whitespace",
    };
    let length = match node.dimension(DimensionKind::Length) {
        Some(Binding::Literal(n)) => Some(n),
        _ => None,
    };
    let count = match node.dimension(DimensionKind::Count) {
        Some(Binding::Literal(n)) => Some(n),
        _ => None,
    };
    let children = node.children().map(build_pcml_field_view).collect();
    PcmlFieldView {
        name: source.expose_name().unwrap_or_default().to_owned(),
        kind,
        data_type: source.data_type().map(data_type_name),
        usage: node.effective_usage().map(usage_name),
        length,
        precision: node.effective_precision(),
        count,
        children,
    }
}

fn compile_pcml_xml(xml: &str) -> Result<CompiledSchema, ApiError> {
    if xml.is_empty() || xml.len() > MAX_HOST_BODY {
        return Err(ApiError::BadRequest);
    }
    let mut budget = Budget::new(ProgramLimits::default());
    let doc = Document::parse(SecretBytes::new(xml.as_bytes().to_vec()), &mut budget)
        .map_err(|_| ApiError::BadRequest)?;
    let schema = PcmlSchema::parse(doc, &mut budget).map_err(|_| ApiError::BadRequest)?;
    CompiledSchema::compile(schema, &mut budget).map_err(|_| ApiError::BadRequest)
}

pub(in crate::application) async fn pcml_parse(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    request: Request,
) -> Response {
    let principal = match access.require() {
        Ok(p) => p,
        Err(err) => return no_store(err.into_response()),
    };
    let body: PcmlParseRequest = match decode_with_limit(request, MAX_HOST_BODY).await {
        Ok(body) => body,
        Err(err) => return no_store(err.into_response()),
    };
    let compiled = match compile_pcml_xml(&body.xml) {
        Ok(c) => c,
        Err(err) => return no_store(api.publish(&principal, err.into_response())),
    };
    let programs = compiled
        .programs()
        .map(|prog| {
            let target = prog.target();
            PcmlProgramView {
                name: prog.node().source().expose_name().unwrap_or_default().to_owned(),
                target_name: target.expose_name().to_owned(),
                library: target.expose_library().map(str::to_owned),
                entrypoint: target.expose_entrypoint().map(str::to_owned),
                fields: prog.node().children().map(build_pcml_field_view).collect(),
            }
        })
        .collect();
    no_store(api.publish(&principal, json(StatusCode::OK, PcmlParseResponse { programs })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PcmlCallRequest {
    system: Identifier,
    #[serde(default, deserialize_with = "crate::settings::deserialize_object")]
    selection: settings::Selection,
    #[serde(default)]
    ports: Option<PortOverrides>,
    timeout_ms: Option<u64>,
    credentials: HostCredentials,
    xml: String,
    program: String,
    #[serde(default)]
    inputs: Map<String, JsonValue>,
    #[serde(default)]
    message_option: Option<MsgOpt>,
}

#[derive(Serialize)]
struct PcmlCallResponse {
    return_code: u16,
    disposition: &'static str,
    outputs: JsonValue,
    messages: Vec<CommandMessageView>,
}

fn json_to_pcml_scalar(node: &CompiledNode<'_>, value: &JsonValue) -> Result<ProgramValue, ApiError> {
    let dt = node.source().data_type().ok_or(ApiError::BadRequest)?;
    match dt {
        DataType::Char => {
            let s = match value {
                JsonValue::String(s) => s.clone(),
                JsonValue::Number(n) => n.to_string(),
                JsonValue::Bool(b) => b.to_string(),
                _ => return Err(ApiError::BadRequest),
            };
            Ok(ProgramValue::text(s))
        }
        DataType::Byte => {
            let s = value.as_str().ok_or(ApiError::BadRequest)?;
            let bytes = base64::decode(s, MAX_PROGRAM_ARG_BYTES).ok_or(ApiError::BadRequest)?;
            Ok(ProgramValue::Raw(SecretBytes::new(bytes)))
        }
        DataType::Int => {
            let len = match node.dimension(DimensionKind::Length) {
                Some(Binding::Literal(n)) => n,
                _ => 4,
            };
            let unsigned = node.unsigned_integer().unwrap_or(false);
            match (len, unsigned) {
                (2, false) => {
                    let v = value.as_i64().ok_or(ApiError::BadRequest)?;
                    Ok(ProgramValue::I16(i16::try_from(v).map_err(|_| ApiError::BadRequest)?))
                }
                (2, true) => {
                    let v = value.as_u64().ok_or(ApiError::BadRequest)?;
                    Ok(ProgramValue::U16(u16::try_from(v).map_err(|_| ApiError::BadRequest)?))
                }
                (4, false) => {
                    let v = value.as_i64().ok_or(ApiError::BadRequest)?;
                    Ok(ProgramValue::I32(i32::try_from(v).map_err(|_| ApiError::BadRequest)?))
                }
                (4, true) => {
                    let v = value.as_u64().ok_or(ApiError::BadRequest)?;
                    Ok(ProgramValue::U32(u32::try_from(v).map_err(|_| ApiError::BadRequest)?))
                }
                (8, false) => {
                    let v = value.as_i64().ok_or(ApiError::BadRequest)?;
                    Ok(ProgramValue::I64(v))
                }
                (8, true) => {
                    let v = value.as_u64().ok_or(ApiError::BadRequest)?;
                    Ok(ProgramValue::U64(v))
                }
                _ => Err(ApiError::BadRequest),
            }
        }
        DataType::Float => {
            let len = match node.dimension(DimensionKind::Length) {
                Some(Binding::Literal(n)) => n,
                _ => 8,
            };
            let f = value.as_f64().ok_or(ApiError::BadRequest)?;
            match len {
                4 => Ok(ProgramValue::F32Bits((f as f32).to_bits())),
                8 => Ok(ProgramValue::F64Bits(f.to_bits())),
                _ => Err(ApiError::BadRequest),
            }
        }
        DataType::Packed | DataType::Zoned => {
            let text = match value {
                JsonValue::String(s) => s.clone(),
                JsonValue::Number(n) => n.to_string(),
                _ => return Err(ApiError::BadRequest),
            };
            let dec = Decimal::parse(text).map_err(|_| ApiError::BadRequest)?;
            Ok(ProgramValue::Decimal(dec))
        }
        DataType::Struct => Err(ApiError::BadRequest),
    }
}

fn json_to_pcml_input<'s>(
    schema: &'s CompiledSchema,
    node_idx: usize,
    value: &JsonValue,
    budget: &mut Budget,
) -> Result<InputValue<'s>, ApiError> {
    let node = schema.node(node_idx).ok_or(ApiError::BadRequest)?;
    if node.dimension(DimensionKind::Count).is_some() {
        let arr = value.as_array().ok_or(ApiError::BadRequest)?;
        let is_struct = node.source().data_type() == Some(DataType::Struct)
            || node.source().kind() == ElementKind::Struct;
        let child_indices: Vec<(String, usize)> = node
            .children()
            .filter_map(|c| c.source().expose_name().map(|n| (n.to_owned(), c.index())))
            .collect();
        let mut elems = Vec::with_capacity(arr.len());
        for elem in arr {
            let elem_node = schema.node(node_idx).ok_or(ApiError::BadRequest)?;
            let item = if is_struct {
                let obj = elem.as_object().ok_or(ApiError::BadRequest)?;
                let mut fields = Vec::new();
                for (name, cidx) in &child_indices {
                    if let Some(cv) = obj.get(name) {
                        fields.push(json_to_pcml_input(schema, *cidx, cv, budget)?);
                    }
                }
                InputValue::structure(elem_node, fields, budget).map_err(|_| ApiError::BadRequest)?
            } else {
                let scalar = json_to_pcml_scalar(&elem_node, elem)?;
                InputValue::scalar(elem_node, scalar, budget).map_err(|_| ApiError::BadRequest)?
            };
            elems.push(item);
        }
        return InputValue::array(node, elems, budget).map_err(|_| ApiError::BadRequest);
    }

    if node.source().data_type() == Some(DataType::Struct)
        || node.source().kind() == ElementKind::Struct
    {
        let obj = value.as_object().ok_or(ApiError::BadRequest)?;
        let child_indices: Vec<(String, usize)> = node
            .children()
            .filter_map(|c| c.source().expose_name().map(|n| (n.to_owned(), c.index())))
            .collect();
        let mut fields = Vec::new();
        for (name, cidx) in &child_indices {
            if let Some(cv) = obj.get(name) {
                fields.push(json_to_pcml_input(schema, *cidx, cv, budget)?);
            }
        }
        return InputValue::structure(node, fields, budget).map_err(|_| ApiError::BadRequest);
    }

    let scalar = json_to_pcml_scalar(&node, value)?;
    InputValue::scalar(node, scalar, budget).map_err(|_| ApiError::BadRequest)
}

fn build_pcml_inputs<'s>(
    schema: &'s CompiledSchema,
    program: CompiledProgram<'s>,
    map: &Map<String, JsonValue>,
    budget: &mut Budget,
) -> Result<InputValues<'s>, ApiError> {
    let mut roots = Vec::new();
    for child in program.node().children() {
        if let Some(name) = child.source().expose_name()
            && let Some(val) = map.get(name)
        {
            roots.push(json_to_pcml_input(schema, child.index(), val, budget)?);
        }
    }
    InputValues::new(program, roots, budget).map_err(|_| ApiError::BadRequest)
}

fn decimal_to_string(dec: &Decimal) -> String {
    let digits = dec.expose_digits();
    let scale = usize::from(dec.scale());
    let mut s = String::new();
    if dec.is_negative() {
        s.push('-');
    }
    let digit_chars: String = digits.iter().map(|d| char::from(b'0' + *d)).collect();
    if scale == 0 {
        s.push_str(&digit_chars);
    } else if digit_chars.len() <= scale {
        s.push_str("0.");
        for _ in 0..(scale - digit_chars.len()) {
            s.push('0');
        }
        s.push_str(&digit_chars);
    } else {
        let split = digit_chars.len() - scale;
        s.push_str(&digit_chars[..split]);
        s.push('.');
        s.push_str(&digit_chars[split..]);
    }
    s
}

fn pcml_value_to_json(val: &ProgramValue) -> JsonValue {
    match val {
        ProgramValue::Raw(b) => JsonValue::String(base64::encode(b.expose())),
        ProgramValue::Text(t) => JsonValue::String(t.to_string()),
        ProgramValue::I16(n) => JsonValue::from(*n),
        ProgramValue::I32(n) => JsonValue::from(*n),
        ProgramValue::I64(n) => JsonValue::from(*n),
        ProgramValue::U16(n) => JsonValue::from(*n),
        ProgramValue::U32(n) => JsonValue::from(*n),
        ProgramValue::U64(n) => JsonValue::from(*n),
        ProgramValue::F32Bits(bits) => JsonValue::from(f32::from_bits(*bits)),
        ProgramValue::F64Bits(bits) => JsonValue::from(f64::from_bits(*bits)),
        ProgramValue::Decimal(dec) => JsonValue::String(decimal_to_string(dec)),
    }
}

fn pcml_output_node_to_json(node: OutputNode<'_, '_>) -> JsonValue {
    match node.kind() {
        OutputKind::Scalar => node
            .value()
            .map(pcml_value_to_json)
            .unwrap_or(JsonValue::Null),
        OutputKind::Array => {
            JsonValue::Array(node.children().map(pcml_output_node_to_json).collect())
        }
        OutputKind::Struct => {
            let mut map = Map::new();
            for child in node.children() {
                if let Some(name) = child.source().source().expose_name() {
                    map.insert(name.to_owned(), pcml_output_node_to_json(child));
                }
            }
            JsonValue::Object(map)
        }
    }
}

pub(in crate::application) async fn pcml_call(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    request: Request,
) -> Response {
    execute_host_op(
        api,
        access,
        request,
        |req: &PcmlCallRequest| {
            let _ = resolve_timeout(req.timeout_ms)?;
            let compiled = compile_pcml_xml(&req.xml)?;
            let prog = compiled
                .programs()
                .find(|p| p.node().source().expose_name() == Some(req.program.as_str()))
                .ok_or(ApiError::BadRequest)?;
            let mut budget = Budget::new(ProgramLimits::default());
            let _ = build_pcml_inputs(&compiled, prog, &req.inputs, &mut budget)?;
            let use_stored = req.credentials.validate()?;
            Ok((req.system.clone(), req.selection.clone(), use_stored))
        },
        |req, target| async move {
            let timeout = resolve_timeout(req.timeout_ms)?;
            let compiled = compile_pcml_xml(&req.xml)?;
            let prog = compiled
                .programs()
                .find(|p| p.node().source().expose_name() == Some(req.program.as_str()))
                .ok_or(ApiError::BadRequest)?;
            let mut budget = Budget::new(ProgramLimits::default());
            let inputs = build_pcml_inputs(&compiled, prog, &req.inputs, &mut budget)?;
            let exec_prog = compiled
                .programs()
                .find(|p| p.node().source().expose_name() == Some(req.program.as_str()))
                .ok_or(ApiError::BadRequest)?;
            let client =
                build_client(&target, req.ports.as_ref(), Some(Service::Command), timeout)?;
            let credentials = req.credentials.into_credentials(target.stored_password)?;
            let conn = client.connect(Service::Command, credentials, None).await?;
            let options = CommandOptions::default()
                .with_timeout(timeout)
                .map_err(|_| ApiError::BadRequest)?;
            let mut cmd = CommandClient::open(conn, options).await?;
            let reply = cmd
                .execute_pcml(exec_prog, inputs, into_message_option(req.message_option))
                .await?;
            let disposition = match reply.disposition() {
                ReplyDisposition::Ready => "ready",
                ReplyDisposition::Closed => "closed",
            };
            let raw = reply.reply().reply();
            let return_code = raw.return_code();
            let messages = collect_messages(raw);
            let outputs = match reply.reply().value_result() {
                Ok(Some(vals)) => {
                    let mut map = Map::new();
                    for root in vals.roots() {
                        if let Some(name) = root.source().source().expose_name() {
                            map.insert(name.to_owned(), pcml_output_node_to_json(root));
                        }
                    }
                    JsonValue::Object(map)
                }
                _ => JsonValue::Object(Map::new()),
            };
            let _ = cmd.close().await;
            Ok(PcmlCallResponse {
                return_code,
                disposition,
                outputs,
                messages,
            })
        },
    )
    .await
}

// ---------------------------------------------------------------------------
// 16 & 17. POST /api/host/sql/explain & POST /api/host/plans
// ---------------------------------------------------------------------------

#[derive(Serialize)]
struct PlanNodeView {
    record_id: i32,
    label: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    table: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    estimated_rows: Option<i64>,
}

#[derive(Serialize)]
struct PlanSummaryView {
    statement_id: String,
    statement: String,
    tables: Vec<String>,
    record_count: usize,
}

#[derive(Serialize)]
struct PlanDetailView {
    statement_id: String,
    statement: String,
    tables: Vec<String>,
    nodes: Vec<PlanNodeView>,
    record_count: usize,
}

fn plan_summary_view(s: PlanSummary) -> PlanSummaryView {
    PlanSummaryView {
        statement_id: s.statement_id,
        statement: s.statement,
        tables: s.tables,
        record_count: s.record_count,
    }
}

fn plan_detail_view(d: PlanDetail) -> PlanDetailView {
    PlanDetailView {
        statement_id: d.statement_id,
        statement: d.statement,
        tables: d.tables,
        nodes: d
            .nodes
            .into_iter()
            .map(|n| PlanNodeView {
                record_id: n.record_id,
                label: n.label,
                table: n.table,
                estimated_rows: n.estimated_rows,
            })
            .collect(),
        record_count: d.record_count,
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SqlPlansRequest {
    system: Identifier,
    #[serde(default, deserialize_with = "crate::settings::deserialize_object")]
    selection: settings::Selection,
    #[serde(default)]
    ports: Option<PortOverrides>,
    timeout_ms: Option<u64>,
    credentials: HostCredentials,
    #[serde(default)]
    top_n: Option<u32>,
    #[serde(default)]
    max_rows: Option<usize>,
}

#[derive(Serialize)]
struct SqlPlansResponse {
    status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<&'static str>,
    items: Vec<PlanSummaryView>,
    details: Vec<PlanDetailView>,
    record_count: usize,
}

fn make_sql_text(sql: &str) -> Result<SqlText, ApiError> {
    let limits = DatabaseLimits::default();
    let ledger = RetainedLedger::new(&limits);
    let mut session = WorkBudget::new(limits);
    let mut execution_budget = session.execution();
    let mut work = execution_budget
        .operation(&mut session)
        .map_err(|_| ApiError::Unavailable)?;
    SqlText::new(sql, MAX_SQL_CCSID, TextMode::Short, &ledger, &mut work)
        .map_err(|_| ApiError::BadRequest)
}

pub(in crate::application) async fn sql_plans(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    request: Request,
) -> Response {
    execute_host_op(
        api,
        access,
        request,
        |req: &SqlPlansRequest| {
            let _ = resolve_timeout(req.timeout_ms)?;
            let max_rows = req.max_rows.unwrap_or(MAX_PLAN_ROWS);
            if max_rows == 0 || max_rows > MAX_PLAN_ROWS {
                return Err(ApiError::BadRequest.into());
            }
            let top_n = req.top_n.unwrap_or(20);
            if top_n == 0 || top_n > 100 {
                return Err(ApiError::BadRequest.into());
            }
            let use_stored = req.credentials.validate()?;
            Ok((req.system.clone(), req.selection.clone(), use_stored))
        },
        |req, target| async move {
            let timeout = resolve_timeout(req.timeout_ms)?;
            let top_n = req.top_n.unwrap_or(20);
            let max_rows = req.max_rows.unwrap_or(MAX_PLAN_ROWS);
            let dump_sql = make_sql_text(&format!(
                "CALL QSYS2.DUMP_PLAN_CACHE_TOPN('QTEMP', 'TS5250PC', {top_n})"
            ))?;
            let select_sql =
                make_sql_text("SELECT QQRID, QQSTMT, QQ1000, QQTFN, QQTFL, QQI1 FROM QTEMP.TS5250PC")?;
            let drop_sql = make_sql_text("DROP TABLE QTEMP.TS5250PC")?;
            let client =
                build_client(&target, req.ports.as_ref(), Some(Service::Database), timeout)?;
            let credentials = req.credentials.into_credentials(target.stored_password)?;
            let conn = client.connect(Service::Database, credentials, None).await?;
            let db_opts =
                DatabaseOptions::new(MAX_SQL_CCSID, DatabaseLimits::default(), CommitmentControl::None)
                    .map_err(|_| ApiError::BadRequest)?;
            let deadline = Deadline::after(timeout).map_err(|_| ApiError::BadRequest)?;
            let cleanup_deadline =
                Deadline::after(timeout.min(std::time::Duration::from_secs(5)))
                    .map_err(|_| ApiError::BadRequest)?;
            let mut db = Database::open(conn, db_opts, deadline).await?;
            let outcome = list_plan_cache(
                &mut db,
                dump_sql,
                select_sql,
                drop_sql,
                max_rows,
                deadline,
                cleanup_deadline,
            )
            .await;
            let _ = db.close(cleanup_deadline).await;
            match outcome {
                Ok(PlanCacheOutcome::Available {
                    items,
                    details,
                    record_count,
                    ..
                }) => Ok(SqlPlansResponse {
                    status: "available",
                    reason: None,
                    items: items.into_iter().map(plan_summary_view).collect(),
                    details: details.into_iter().map(plan_detail_view).collect(),
                    record_count,
                }),
                Ok(PlanCacheOutcome::Unavailable { .. }) => Ok(SqlPlansResponse {
                    status: "unavailable",
                    reason: Some("insufficient_authority"),
                    items: Vec::new(),
                    details: Vec::new(),
                    record_count: 0,
                }),
                Err(plan_err) => Err(HostApiError::from(plan_err.failure)),
            }
        },
    )
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SqlExplainRequest {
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
}

#[derive(Serialize)]
struct SqlExplainResponse {
    #[serde(skip_serializing_if = "Option::is_none")]
    detail: Option<PlanDetailView>,
    record_count: usize,
}

pub(in crate::application) async fn sql_explain(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    request: Request,
) -> Response {
    execute_host_op(
        api,
        access,
        request,
        |req: &SqlExplainRequest| {
            let _ = resolve_timeout(req.timeout_ms)?;
            if req.sql.trim().is_empty() {
                return Err(ApiError::BadRequest.into());
            }
            let max_rows = req.max_rows.unwrap_or(MAX_PLAN_ROWS);
            if max_rows == 0 || max_rows > MAX_PLAN_ROWS {
                return Err(ApiError::BadRequest.into());
            }
            let use_stored = req.credentials.validate()?;
            Ok((req.system.clone(), req.selection.clone(), use_stored))
        },
        |req, target| async move {
            let timeout = resolve_timeout(req.timeout_ms)?;
            let max_rows = req.max_rows.unwrap_or(MAX_PLAN_ROWS);
            let start_mon = make_sql_text(
                "CALL QSYS2.QCMDEXC('STRDBMON OUTFILE(QTEMP/TS5250EX) JOB(*) TYPE(*DETAIL)')",
            )?;
            let target_sql = make_sql_text(&req.sql)?;
            let end_mon = make_sql_text("CALL QSYS2.QCMDEXC('ENDDBMON JOB(*)')")?;
            let select_sql =
                make_sql_text("SELECT QQRID, QQSTMT, QQ1000, QQTFN, QQTFL, QQI1 FROM QTEMP.TS5250EX")?;
            let drop_sql = make_sql_text("DROP TABLE QTEMP.TS5250EX")?;
            let client =
                build_client(&target, req.ports.as_ref(), Some(Service::Database), timeout)?;
            let credentials = req.credentials.into_credentials(target.stored_password)?;
            let conn = client.connect(Service::Database, credentials, None).await?;
            let db_opts =
                DatabaseOptions::new(MAX_SQL_CCSID, DatabaseLimits::default(), CommitmentControl::None)
                    .map_err(|_| ApiError::BadRequest)?;
            let deadline = Deadline::after(timeout).map_err(|_| ApiError::BadRequest)?;
            let cleanup_deadline =
                Deadline::after(timeout.min(std::time::Duration::from_secs(5)))
                    .map_err(|_| ApiError::BadRequest)?;
            let mut db = Database::open(conn, db_opts, deadline).await?;

            // Start self-job DBMON into QTEMP.TS5250EX, prepare the SQL statement, then end DBMON.
            let start_stmt = db.prepare(start_mon, StatementKind::Call, deadline).await?;
            if let Ok(op) = db.start_execute(&start_stmt, &[]) {
                let _ = op.run(deadline).await;
            }
            let _ = db.close_statement(&start_stmt, cleanup_deadline).await;

            // Prepare the target SQL statement so the optimizer emits plan records without executing mutations.
            if let Ok(stmt) = db.prepare(target_sql, StatementKind::Query, deadline).await {
                let _ = db.close_statement(&stmt, cleanup_deadline).await;
            }

            if let Ok(end_stmt) = db.prepare(end_mon, StatementKind::Call, deadline).await {
                if let Ok(op) = db.start_execute(&end_stmt, &[]) {
                    let _ = op.run(deadline).await;
                }
                let _ = db.close_statement(&end_stmt, cleanup_deadline).await;
            }

            let captured = capture_self_plan(
                &mut db,
                select_sql,
                drop_sql,
                "1",
                max_rows,
                deadline,
                cleanup_deadline,
            )
            .await;
            let _ = db.close(cleanup_deadline).await;
            match captured {
                Ok(plan) => Ok(SqlExplainResponse {
                    detail: plan.detail.map(plan_detail_view),
                    record_count: plan.record_count,
                }),
                Err(plan_err) => Err(HostApiError::from(plan_err.failure)),
            }
        },
    )
    .await
}

// ---------------------------------------------------------------------------
// 18. POST /api/host/lists/members (QSYS2.SYSPARTITIONSTAT)
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListMembersRequest {
    system: Identifier,
    #[serde(default, deserialize_with = "crate::settings::deserialize_object")]
    selection: settings::Selection,
    #[serde(default)]
    ports: Option<PortOverrides>,
    timeout_ms: Option<u64>,
    credentials: HostCredentials,
    library: String,
    file: String,
    #[serde(default)]
    max_entries: Option<usize>,
}

#[derive(Serialize)]
struct MemberEntryView {
    name: String,
    source_type: String,
    text: String,
    records: Option<i64>,
    last_change: String,
}

#[derive(Serialize)]
struct ListMembersResponse {
    library: String,
    file: String,
    items: Vec<MemberEntryView>,
}

fn cell_to_string(cell: Option<ResultCell<'_>>) -> String {
    let Some(ResultCell::Scalar(scalar)) = cell else {
        return String::new();
    };
    let CellRef::Value { value: val, .. } = scalar.expose() else {
        return String::new();
    };
    match val.expose() {
        ValueRef::Text(s) | ValueRef::Clob(s) | ValueRef::Dbclob(s) => s.trim_end().to_owned(),
        ValueRef::I16 { unscaled, .. } => unscaled.to_string(),
        ValueRef::I32 { unscaled, .. } => unscaled.to_string(),
        ValueRef::I64 { unscaled, .. } => unscaled.to_string(),
        ValueRef::Decimal(d) => d.to_string(),
        ValueRef::Date(d) => {
            let [y, m, day] = *d.components();
            format!("{y:04}-{m:02}-{day:02}")
        }
        ValueRef::Time(t) => {
            let [h, m, s] = *t.components();
            format!("{h:02}:{m:02}:{s:02}")
        }
        ValueRef::Timestamp(ts) => {
            let [y, mo, day] = *ts.date().components();
            let [h, mi, s] = *ts.time().components();
            format!("{y:04}-{mo:02}-{day:02}T{h:02}:{mi:02}:{s:02}")
        }
        _ => String::new(),
    }
}

fn cell_to_i64(cell: Option<ResultCell<'_>>) -> Option<i64> {
    let ResultCell::Scalar(scalar) = cell? else {
        return None;
    };
    let CellRef::Value { value: val, .. } = scalar.expose() else {
        return None;
    };
    match val.expose() {
        ValueRef::I16 { unscaled, .. } => Some(i64::from(*unscaled)),
        ValueRef::I32 { unscaled, .. } => Some(i64::from(*unscaled)),
        ValueRef::I64 { unscaled, .. } => Some(*unscaled),
        ValueRef::Decimal(d) => d.to_string().trim().parse::<i64>().ok(),
        ValueRef::Text(s) => s.trim().parse::<i64>().ok(),
        _ => None,
    }
}

pub(in crate::application) async fn list_members(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    request: Request,
) -> Response {
    execute_host_op(
        api,
        access,
        request,
        |req: &ListMembersRequest| {
            let _ = resolve_timeout(req.timeout_ms)?;
            let _ = ObjectName::new(&req.library).map_err(|_| ApiError::BadRequest)?;
            let _ = ObjectName::new(&req.file).map_err(|_| ApiError::BadRequest)?;
            let max_entries = req.max_entries.unwrap_or(MAX_MEMBER_ROWS);
            if max_entries == 0 || max_entries > MAX_MEMBER_ROWS {
                return Err(ApiError::BadRequest.into());
            }
            let use_stored = req.credentials.validate()?;
            Ok((req.system.clone(), req.selection.clone(), use_stored))
        },
        |req, target| async move {
            let timeout = resolve_timeout(req.timeout_ms)?;
            let lib = ObjectName::new(&req.library).map_err(|_| ApiError::BadRequest)?;
            let file = ObjectName::new(&req.file).map_err(|_| ApiError::BadRequest)?;
            let max_entries = req.max_entries.unwrap_or(MAX_MEMBER_ROWS);
            // Both `lib` and `file` are validated IBM i ObjectNames (ASCII alnum/$#/@/_), so SQL literal interpolation is safe.
            let query = format!(
                "SELECT SYSTEM_TABLE_MEMBER, COALESCE(SOURCE_TYPE, ''), COALESCE(PARTITION_TEXT, ''), NUMBER_ROWS, COALESCE(CAST(LAST_SOURCE_UPDATE_TIMESTAMP AS VARCHAR(32)), '') \
                 FROM QSYS2.SYSPARTITIONSTAT \
                 WHERE SYSTEM_TABLE_SCHEMA = '{}' AND SYSTEM_TABLE_NAME = '{}' \
                 ORDER BY SYSTEM_TABLE_MEMBER FETCH FIRST {max_entries} ROWS ONLY",
                lib.expose(),
                file.expose()
            );
            let sql = make_sql_text(&query)?;
            let client =
                build_client(&target, req.ports.as_ref(), Some(Service::Database), timeout)?;
            let credentials = req.credentials.into_credentials(target.stored_password)?;
            let conn = client.connect(Service::Database, credentials, None).await?;
            let db_opts =
                DatabaseOptions::new(MAX_SQL_CCSID, DatabaseLimits::default(), CommitmentControl::None)
                    .map_err(|_| ApiError::BadRequest)?;
            let deadline = Deadline::after(timeout).map_err(|_| ApiError::BadRequest)?;
            let cleanup_deadline =
                Deadline::after(timeout.min(std::time::Duration::from_secs(5)))
                    .map_err(|_| ApiError::BadRequest)?;
            let mut db = Database::open(conn, db_opts, deadline).await?;
            let stmt = db.prepare(sql, StatementKind::Query, deadline).await?;
            let exec_res = match db.start_execute(&stmt, &[]) {
                Ok(op) => op
                    .run(deadline)
                    .await
                    .map_err(|e| HostApiError::from(e.failure())),
                Err(err) => Err(HostApiError::from(err)),
            };
            let exec = match exec_res {
                Ok(exec) => exec,
                Err(err) => {
                    let _ = db.close_statement(&stmt, cleanup_deadline).await;
                    let _ = db.close(cleanup_deadline).await;
                    return Err(err);
                }
            };
            let mut items = Vec::new();
            if let Some(result) = exec.current_result() {
                while items.len() < max_entries {
                    let remaining = (max_entries - items.len()).min(64) as u32;
                    let Some(batch_size) = NonZeroU32::new(remaining) else {
                        break;
                    };
                    let batch_res = match db.start_fetch(result, batch_size) {
                        Ok(pf) => pf
                            .run(deadline)
                            .await
                            .map_err(|e| HostApiError::from(e.failure())),
                        Err(err) => Err(HostApiError::from(err)),
                    };
                    let batch = match batch_res {
                        Ok(b) => b,
                        Err(err) => {
                            let _ = db.close_result(result, cleanup_deadline).await;
                            let _ = db.close_statement(&stmt, cleanup_deadline).await;
                            let _ = db.close(cleanup_deadline).await;
                            return Err(err);
                        }
                    };
                    for row_idx in 0..batch.row_count() {
                        items.push(MemberEntryView {
                            name: cell_to_string(batch.cell(row_idx, 0)),
                            source_type: cell_to_string(batch.cell(row_idx, 1)),
                            text: cell_to_string(batch.cell(row_idx, 2)),
                            records: cell_to_i64(batch.cell(row_idx, 3)),
                            last_change: cell_to_string(batch.cell(row_idx, 4)),
                        });
                    }
                    if batch.state() != FetchState::More || batch.row_count() == 0 {
                        break;
                    }
                }
                let _ = db.close_result(result, cleanup_deadline).await;
            }
            let _ = db.close_statement(&stmt, cleanup_deadline).await;
            let _ = db.close(cleanup_deadline).await;
            Ok(ListMembersResponse {
                library: lib.expose().to_owned(),
                file: file.expose().to_owned(),
                items,
            })
        },
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn action_command_validates_identifiers_and_builds_safe_cl() {
        let req = HostActionRequest {
            system: serde_json::from_str("\"sys1\"").unwrap(),
            selection: settings::Selection::default(),
            ports: None,
            timeout_ms: None,
            credentials: serde_json::from_str(r#"{"user":"USER1","use_stored_credential":true}"#)
                .unwrap(),
            action: HostActionKind::EndJob,
            job_name: "QPADEV0001".into(),
            job_user: "QUSER".into(),
            job_number: "123456".into(),
            spool_name: None,
            spool_number: None,
            end_option: Some(EndJobOption::Immed),
        };
        assert_eq!(
            build_action_command(&req).ok().as_deref(),
            Some("ENDJOB JOB(123456/QUSER/QPADEV0001) OPTION(*IMMED)")
        );

        // Injection attempt in job_name must be rejected.
        let bad = HostActionRequest {
            job_name: "A) PWRDWNSYS".into(),
            ..req
        };
        assert!(build_action_command(&bad).is_err());
    }

    #[test]
    fn compile_pcml_xml_parses_programs_and_fields() {
        let xml = r#"<pcml version="4.0"><program name="HELLO" path="/QSYS.LIB/MYLIB.LIB/HELLO.PGM"><data name="MSG" type="char" length="32" usage="output"/></program></pcml>"#;
        let compiled = compile_pcml_xml(xml).unwrap();
        let progs: Vec<_> = compiled.programs().collect();
        assert_eq!(progs.len(), 1);
        assert_eq!(progs[0].target().expose_name(), "HELLO");
        assert_eq!(progs[0].target().expose_library(), Some("MYLIB"));
    }

    #[test]
    fn decimal_to_string_formats_scale_and_sign() {
        let pos = Decimal::parse("123.45".to_owned()).unwrap();
        assert_eq!(decimal_to_string(&pos), "123.45");
        let neg = Decimal::parse("-0.05".to_owned()).unwrap();
        assert_eq!(decimal_to_string(&neg), "-0.05");
    }
}
