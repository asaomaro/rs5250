//! Extended IBM i Host Server HTTP endpoints (DTAQ mutations, IFS mutations/limits,
//! Spool HTML/PDF/delete, Job/Spool actions, Program/PCML call & parse, SQL explain/plans,
//! and source/physical file member listing).
use super::{
    Api, ApiError, HostApiError, MAX_HOST_BODY, base64, decode_with_limit, execute_host_op, json,
    no_store,
    ops::{HostCredentials, PortOverrides, build_client, resolve_timeout},
    services::{classify_sql_statement, encode_ebcdic_text},
    settings,
};
use crate::{
    application::access::Access,
    printer::pdf::{PdfOptions, render_scs_pdf_with_options},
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
use std::{collections::BTreeMap, num::NonZeroU32};
use ts5250_hostserver::{
    client::{
        CommandClient, CommandOptions, DataQueueClient, DataQueueMutationOutcome, DataQueueOptions,
        DefinitionPolicy, IfsClient, IfsMutationOutcome, IfsOptions, IfsReadEnd, IfsRenamePolicy,
        IfsWriteEnd, IfsWriteOpen, PrintClient, PrintOptions, ReplyDisposition,
        SpoolMutationOutcome, SpoolTransferEnd,
        database::{
            Database, DatabaseFailure, DatabaseFailureCause, DatabaseOptions, Deadline, FetchState,
            ImportLimits, ResultCell, execute_batch_insert, is_plan_cache_auth_failure,
            parse_delimited_import,
        },
    },
    data_queue::{
        DataQueueAuthority, DataQueueCreateOptions, DataQueueKey, DataQueueName, DataQueueOrder,
    },
    database::{
        attributes::CommitmentControl,
        cell::CellRef,
        diagnostic::DiagnosticRef,
        limits::{DatabaseLimits, RetainedLedger, WorkBudget},
        request::{SqlText, StatementKind, TextMode},
        value::{SqlValue, ValueRef},
    },
    handshake::Service,
    ifs::{
        IfsListOptions, IfsObjectKind, IfsPageEnd, IfsPath, IfsReadOptions, IfsWriteMode,
        IfsWriteOptions,
    },
    lists::JobNumber,
    numeric::Decimal,
    program::{
        Parameter, PassMode,
        cl::{ClArgument, ClValue},
        definition::{
            CommandDefinition, DefinitionNode, ElementKind as DefElementKind,
            ValueType as DefValueType,
        },
        limits::{Budget, ProgramLimits},
        names::{
            CommandName, Library, ObjectName, ProcedureName, ProgramName, QualifiedObject,
            ServiceProgramName,
        },
        pcml::{
            Binding, CompiledNode, CompiledProgram, CompiledSchema, DataType, DimensionKind,
            ElementKind, InputValue, InputValues, OriginBinding, OutputKind, OutputNode, PassBy,
            PcmlSchema, Usage,
        },
        service::{ServiceOptions, ServiceReturn},
        values::{Padding, Value as ProgramValue, ValueType},
        wire::MessageOption,
        xml::Document,
    },
    secret::SecretBytes,
    spool::{SpoolCreatedAt, SpoolId},
};
use ts5250_scs::{
    ScsDecoder,
    report_line::SbcsReading,
    spool_html::{SpoolHtmlMeta, SpoolHtmlStyle, SpoolSbcsToggle, render_spool_html_with_limits},
};

const DEFAULT_DTAQ_CCSID: u32 = 37;
const MAX_DTAQ_ENTRY_BYTES: u32 = 64 * 1024;
const MAX_DTAQ_KEY_BYTES: usize = 256;
const DEFAULT_IFS_WRITE_MAX_BYTES: usize = 256 * 1024;
const MAX_IFS_WRITE_BYTES: usize = 512 * 1024;
const MAX_DELETE_ENTRIES: usize = 1024;
const MAX_DELETE_DIRECTORIES: usize = 256;
const MAX_ZIP_DIRECTORIES: usize = 128;
const DEFAULT_SPOOL_RENDER_MAX_BYTES: usize = 256 * 1024;
const MAX_SPOOL_RENDER_BYTES: usize = 512 * 1024;
const DEFAULT_SPOOL_CCSID: u32 = 37;
const MAX_PROGRAM_ARG_BYTES: usize = 64 * 1024;
const MAX_SQL_CCSID: u16 = 1208;
const SQL_EXTENDED_TEXT_THRESHOLD: usize = 2000;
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
    #[serde(default)]
    pub key_text: Option<String>,
}

fn resolve_dtaq_clear_key(req: &DtaqClearRequest) -> Result<Option<DataQueueKey>, HostApiError> {
    match (req.key_base64.as_deref(), req.key_text.as_deref()) {
        (None, None) => Ok(None),
        (Some(k), None) => {
            let bytes = base64::decode(k, MAX_DTAQ_KEY_BYTES).ok_or(ApiError::BadRequest)?;
            Ok(Some(
                DataQueueKey::new(SecretBytes::new(bytes)).map_err(|_| ApiError::BadRequest)?,
            ))
        }
        (None, Some(text)) => {
            let ccsid = req.ccsid.unwrap_or(DEFAULT_DTAQ_CCSID);
            let bytes = encode_ebcdic_text(text, ccsid, MAX_DTAQ_KEY_BYTES)?;
            Ok(Some(
                DataQueueKey::new(SecretBytes::new(bytes)).map_err(|_| ApiError::BadRequest)?,
            ))
        }
        (Some(_), Some(_)) => Err(ApiError::BadRequest.into()),
    }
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
            let _ = resolve_dtaq_clear_key(req)?;
            let use_stored = req.credentials.validate()?;
            Ok((req.system.clone(), req.selection.clone(), use_stored))
        },
        |req, target| async move {
            let timeout = resolve_timeout(req.timeout_ms)?;
            let queue = build_dtaq_name(&req.library, &req.name)?;
            let opts = DataQueueOptions::new(req.ccsid.unwrap_or(DEFAULT_DTAQ_CCSID))
                .and_then(|o| o.with_timeout(timeout))
                .map_err(|_| ApiError::BadRequest)?;
            let key = resolve_dtaq_clear_key(&req)?;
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
    zip_max_bytes: usize,
    zip_max_files: usize,
    zip_max_directories: usize,
    delete_max_entries: usize,
    delete_max_directories: usize,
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
            zip_max_bytes: MAX_ZIP_TOTAL_BYTES,
            zip_max_files: MAX_ZIP_FILES,
            zip_max_directories: MAX_ZIP_DIRECTORIES,
            delete_max_entries: MAX_DELETE_ENTRIES,
            delete_max_directories: MAX_DELETE_DIRECTORIES,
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
            let ifs_timeout = timeout.min(std::time::Duration::from_secs(30));
            let ifs_opts = IfsOptions::default()
                .with_timeout(ifs_timeout)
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
            let ifs_timeout = timeout.min(std::time::Duration::from_secs(30));
            let ifs_opts = IfsOptions::default()
                .with_timeout(ifs_timeout)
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
            let ifs_timeout = timeout.min(std::time::Duration::from_secs(30));
            let ifs_opts = IfsOptions::default()
                .with_timeout(ifs_timeout)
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
    #[serde(default)]
    recursive: bool,
}

async fn delete_ifs_recursive(
    ifs: &mut IfsClient,
    root: &IfsPath,
) -> Result<(), HostApiError> {
    let mut stack: Vec<(String, bool)> = vec![(root.expose().to_owned(), false)];
    let mut visited_entries = 0usize;
    let mut visited_dirs = 0usize;
    while let Some((current, expanded)) = stack.pop() {
        let cur_path = IfsPath::new(&current).map_err(|_| ApiError::BadRequest)?;
        if expanded {
            match ifs.remove_directory(&cur_path).await {
                IfsMutationOutcome::Acknowledged => continue,
                IfsMutationOutcome::NotSent(err)
                | IfsMutationOutcome::Refused(err)
                | IfsMutationOutcome::Unknown(err) => return Err(HostApiError::from(&err)),
            }
        }
        visited_dirs += 1;
        visited_entries += 1;
        if visited_dirs > MAX_DELETE_DIRECTORIES || visited_entries > MAX_DELETE_ENTRIES {
            return Err(ApiError::Large.into());
        }
        stack.push((current.clone(), true));
        let mut child_files = Vec::new();
        let mut child_dirs = Vec::new();
        {
            let mut cursor = ifs.list_directory(&cur_path, IfsListOptions::default())?;
            while let Some(page) = cursor.next_page().await? {
                let base = current.trim_end_matches('/');
                for entry in page.entries {
                    let name = entry.name().trim();
                    if name.is_empty() || name == "." || name == ".." {
                        continue;
                    }
                    let child_str = format!("{base}/{name}");
                    if entry.kind == IfsObjectKind::Directory {
                        child_dirs.push(child_str);
                    } else {
                        child_files.push(child_str);
                    }
                    if visited_entries + child_files.len() + child_dirs.len() > MAX_DELETE_ENTRIES
                        || visited_dirs + child_dirs.len() > MAX_DELETE_DIRECTORIES
                    {
                        return Err(ApiError::Large.into());
                    }
                }
                match page.end {
                    IfsPageEnd::Complete => break,
                    IfsPageEnd::More => continue,
                    IfsPageEnd::PageLimit => return Err(ApiError::Large.into()),
                    IfsPageEnd::Missing(_) => {
                        return Err(HostApiError::Host {
                            status: StatusCode::UNPROCESSABLE_ENTITY,
                            code: "HOST_REJECTED",
                            message: "指定されたIFSパスが見つかりません",
                            kind: "not_found",
                            phase: "ifs_delete",
                            delivery: "reply_received",
                            host_return_code: None,
                        });
                    }
                }
            }
        }
        for file_str in child_files {
            visited_entries += 1;
            if visited_entries > MAX_DELETE_ENTRIES {
                return Err(ApiError::Large.into());
            }
            let child_path = IfsPath::new(&file_str).map_err(|_| ApiError::BadRequest)?;
            match ifs.delete_file(&child_path).await {
                IfsMutationOutcome::Acknowledged => {}
                IfsMutationOutcome::NotSent(err)
                | IfsMutationOutcome::Refused(err)
                | IfsMutationOutcome::Unknown(err) => return Err(HostApiError::from(&err)),
            }
        }
        for dir_str in child_dirs {
            stack.push((dir_str, false));
        }
    }
    Ok(())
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
            let path = IfsPath::new(&req.path).map_err(|_| ApiError::BadRequest)?;
            if req.recursive && path.is_root() {
                return Err(ApiError::BadRequest.into());
            }
            let use_stored = req.credentials.validate()?;
            Ok((req.system.clone(), req.selection.clone(), use_stored))
        },
        |req, target| async move {
            let timeout = resolve_timeout(req.timeout_ms)?;
            let path = IfsPath::new(&req.path).map_err(|_| ApiError::BadRequest)?;
            let client = build_client(&target, req.ports.as_ref(), Some(Service::File), timeout)?;
            let credentials = req.credentials.into_credentials(target.stored_password)?;
            let conn = client.connect(Service::File, credentials, None).await?;
            let ifs_timeout = timeout.min(std::time::Duration::from_secs(30));
            let ifs_opts = IfsOptions::default()
                .with_timeout(ifs_timeout)
                .map_err(|_| ApiError::BadRequest)?;
            let mut ifs = IfsClient::open(conn, ifs_opts).await?;
            if req.directory && req.recursive {
                let res = delete_ifs_recursive(&mut ifs, &path).await;
                let _ = ifs.close().await;
                res?;
                return Ok(MutationOutcomeResponse {
                    outcome: "acknowledged",
                });
            }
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
    #[serde(default)]
    pub page_size: Option<String>,
    #[serde(default)]
    pub font_size: Option<f32>,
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
            if let Some(ccsid) = req.ccsid {
                ScsDecoder::with_limits(ccsid, SCS_LIMITS).map_err(|_| ApiError::BadRequest)?;
            }
            let use_stored = req.credentials.validate()?;
            Ok((req.system.clone(), req.selection.clone(), use_stored))
        },
        |req, target| async move {
            let timeout = resolve_timeout(req.timeout_ms)?;
            let max_bytes = req.max_bytes.unwrap_or(DEFAULT_SPOOL_RENDER_MAX_BYTES);
            let ccsid = req
                .ccsid
                .or(target.spool_ccsid)
                .or(target.ccsid)
                .unwrap_or(DEFAULT_SPOOL_CCSID);
            let mut decoder =
                ScsDecoder::with_limits(ccsid, SCS_LIMITS).map_err(|_| ApiError::BadRequest)?;
            let id = build_spool_id(&req)?;
            let client = build_client(&target, req.ports.as_ref(), Some(Service::Print), timeout)?;
            let credentials = req.credentials.into_credentials(target.stored_password)?;
            let conn = client.connect(Service::Print, credentials, None).await?;
            let print_opts = PrintOptions::default()
                .with_timeout(timeout)
                .map_err(|_| ApiError::BadRequest)?;
            let mut print = PrintClient::open(conn, print_opts).await?;
            let read_opts = ts5250_hostserver::spool::SpoolReadOptions::new(max_bytes, 4096, 256)
                .and_then(|o| o.with_wire_bytes(max_bytes.saturating_mul(2).max(65536)))
                .map_err(|_| ApiError::BadRequest)?;
            let result = print.read_spooled_file(&id, read_opts).await;
            let _ = print.close().await;
            if let SpoolTransferEnd::Failed(failure) = result.end() {
                return Err(HostApiError::from(failure));
            }
            let raw = result.body();
            let decoded = decoder
                .decode_with_status(raw)
                .map_err(|_| ApiError::Unavailable)?;
            let meta = SpoolHtmlMeta {
                title: Some(format!("{} (#{})", req.spool_name, req.spool_number)),
                host: Some(req.system_name.clone()),
                spool_id: Some(format!(
                    "{}/{}/{}/{}#{}",
                    req.job_number, req.job_user, req.job_name, req.spool_name, req.spool_number
                )),
                ..SpoolHtmlMeta::default()
            };
            let sbcs = match ccsid {
                930 | 5026 => Some(SpoolSbcsToggle {
                    host: SbcsReading::Kana,
                    initial: None,
                }),
                931 | 939 | 1399 | 5035 => Some(SpoolSbcsToggle {
                    host: SbcsReading::Latin,
                    initial: None,
                }),
                _ => None,
            };
            let style = SpoolHtmlStyle {
                sbcs,
                ..SpoolHtmlStyle::default()
            };
            let html = render_spool_html_with_limits(&decoded.pages, &meta, &style, SCS_LIMITS)
                .map_err(|_| ApiError::Unavailable)?;
            Ok(SpoolHtmlResponse {
                html,
                pages: decoded.pages.len(),
                truncated_tail: decoded.truncated_tail,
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
            if let Some(ccsid) = req.ccsid {
                ScsDecoder::with_limits(ccsid, SCS_LIMITS).map_err(|_| ApiError::BadRequest)?;
            }
            let use_stored = req.credentials.validate()?;
            Ok((req.system.clone(), req.selection.clone(), use_stored))
        },
        |req, target| async move {
            let timeout = resolve_timeout(req.timeout_ms)?;
            let max_bytes = req.max_bytes.unwrap_or(DEFAULT_SPOOL_RENDER_MAX_BYTES);
            let ccsid = req
                .ccsid
                .or(target.spool_ccsid)
                .or(target.ccsid)
                .unwrap_or(DEFAULT_SPOOL_CCSID);
            let mut decoder =
                ScsDecoder::with_limits(ccsid, SCS_LIMITS).map_err(|_| ApiError::BadRequest)?;
            let id = build_spool_id(&req)?;
            let client = build_client(&target, req.ports.as_ref(), Some(Service::Print), timeout)?;
            let credentials = req.credentials.into_credentials(target.stored_password)?;
            let conn = client.connect(Service::Print, credentials, None).await?;
            let print_opts = PrintOptions::default()
                .with_timeout(timeout)
                .map_err(|_| ApiError::BadRequest)?;
            let mut print = PrintClient::open(conn, print_opts).await?;
            let read_opts = ts5250_hostserver::spool::SpoolReadOptions::new(max_bytes, 4096, 256)
                .and_then(|o| o.with_wire_bytes(max_bytes.saturating_mul(2).max(65536)))
                .map_err(|_| ApiError::BadRequest)?;
            let result = print.read_spooled_file(&id, read_opts).await;
            let _ = print.close().await;
            if let SpoolTransferEnd::Failed(failure) = result.end() {
                return Err(HostApiError::from(failure));
            }
            let raw = result.body();
            let decoded = decoder
                .decode_with_status(raw)
                .map_err(|_| ApiError::Unavailable)?;
            let opts = PdfOptions {
                page_size: req.page_size.clone(),
                font_size: req.font_size,
            };
            let pdf_bytes = render_scs_pdf_with_options(&decoded.pages, &opts)
                .map_err(|_| ApiError::Unavailable)?;
            Ok(SpoolPdfResponse {
                pdf_base64: base64::encode(&pdf_bytes),
                pages: decoded.pages.len(),
                truncated_tail: decoded.truncated_tail,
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

#[derive(Serialize)]
struct SpoolMessageResponse {
    has_message: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    message_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    default_reply: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    message_type: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    severity: Option<u16>,
}

pub(in crate::application) async fn spool_message(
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
            let msg_res = print.retrieve_waiting_message(&id).await;
            let response = match msg_res {
                Ok(Some(msg)) => Ok(SpoolMessageResponse {
                    has_message: true,
                    message_id: Some(msg.id().to_owned()),
                    text: Some(msg.text().to_owned()),
                    default_reply: msg.default_reply().map(str::to_owned),
                    message_type: Some(msg.message_type()),
                    severity: Some(msg.severity()),
                }),
                Ok(None) => Ok(SpoolMessageResponse {
                    has_message: false,
                    message_id: None,
                    text: None,
                    default_reply: None,
                    message_type: None,
                    severity: None,
                }),
                Err(err) => Err(HostApiError::from(&err)),
            };
            let _ = print.close().await;
            response
        },
    )
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SpoolAnswerRequest {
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
    reply: String,
}

fn build_spool_id_parts(
    spool_name: &str,
    spool_number: i32,
    job_name: &str,
    job_user: &str,
    job_number: &str,
    system_name: &str,
    created_date: &str,
    created_time: &str,
) -> Result<SpoolId, HostApiError> {
    let file = ObjectName::new(spool_name).map_err(|_| ApiError::BadRequest)?;
    let job_name = ObjectName::new(job_name).map_err(|_| ApiError::BadRequest)?;
    let job_user = ObjectName::new(job_user).map_err(|_| ApiError::BadRequest)?;
    let job_number = JobNumber::new(job_number).map_err(|_| ApiError::BadRequest)?;
    let system = ObjectName::new(system_name).map_err(|_| ApiError::BadRequest)?;
    let created =
        SpoolCreatedAt::new(created_date, created_time).map_err(|_| ApiError::BadRequest)?;
    SpoolId::new(
        file,
        spool_number,
        job_name,
        job_user,
        job_number,
        system,
        created,
    )
    .map_err(|_| ApiError::BadRequest.into())
}

pub(in crate::application) async fn spool_answer(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    request: Request,
) -> Response {
    execute_host_op(
        api,
        access,
        request,
        |req: &SpoolAnswerRequest| {
            let _ = resolve_timeout(req.timeout_ms)?;
            let _ = build_spool_id_parts(
                &req.spool_name,
                req.spool_number,
                &req.job_name,
                &req.job_user,
                &req.job_number,
                &req.system_name,
                &req.created_date,
                &req.created_time,
            )?;
            if req.reply.is_empty() || req.reply.len() > 4096 {
                return Err(ApiError::BadRequest.into());
            }
            let use_stored = req.credentials.validate()?;
            Ok((req.system.clone(), req.selection.clone(), use_stored))
        },
        |req, target| async move {
            let timeout = resolve_timeout(req.timeout_ms)?;
            let id = build_spool_id_parts(
                &req.spool_name,
                req.spool_number,
                &req.job_name,
                &req.job_user,
                &req.job_number,
                &req.system_name,
                &req.created_date,
                &req.created_time,
            )?;
            let client = build_client(&target, req.ports.as_ref(), Some(Service::Print), timeout)?;
            let credentials = req.credentials.into_credentials(target.stored_password)?;
            let conn = client.connect(Service::Print, credentials, None).await?;
            let print_opts = PrintOptions::default()
                .with_timeout(timeout)
                .map_err(|_| ApiError::BadRequest)?;
            let mut print = PrintClient::open(conn, print_opts).await?;
            let outcome = match print.retrieve_waiting_message(&id).await {
                Ok(Some(msg)) => Some(msg.answer(&req.reply).await),
                Ok(None) => None,
                Err(err) => {
                    let _ = print.close().await;
                    return Err(HostApiError::from(&err));
                }
            };
            let _ = print.close().await;
            match outcome {
                Some(SpoolMutationOutcome::Acknowledged) => Ok(MutationOutcomeResponse {
                    outcome: "acknowledged",
                }),
                Some(
                    SpoolMutationOutcome::Refused(err)
                    | SpoolMutationOutcome::NotSent(err)
                    | SpoolMutationOutcome::Unknown(err),
                ) => Err(HostApiError::from(&err)),
                None => Err(HostApiError::Host {
                    status: StatusCode::UNPROCESSABLE_ENTITY,
                    code: "HOST_REJECTED",
                    message: "応答待ちメッセージが存在しません",
                    kind: "no_waiting_message",
                    phase: "spool_answer",
                    delivery: "reply_received",
                    host_return_code: None,
                }),
            }
        },
    )
    .await
}

#[derive(Serialize)]
struct SpoolAttributesResponse {
    #[serde(skip_serializing_if = "Option::is_none")]
    format: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    available_bytes: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    job_ccsid: Option<u32>,
}

pub(in crate::application) async fn spool_attributes(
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
            let attrs_res = print.retrieve_spool_attributes(&id).await;
            let _ = print.close().await;
            let attrs = attrs_res.map_err(|err| HostApiError::from(&err))?;
            Ok(SpoolAttributesResponse {
                format: attrs.format().map(str::to_owned),
                available_bytes: attrs.available_bytes(),
                job_ccsid: attrs.job_ccsid(),
            })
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
    #[serde(default)]
    job_name: String,
    #[serde(default)]
    job_user: String,
    #[serde(default)]
    job_number: String,
    #[serde(default)]
    spool_name: Option<String>,
    #[serde(default)]
    spool_number: Option<i32>,
    #[serde(default)]
    end_option: Option<EndJobOption>,
    #[serde(default)]
    object_library: Option<String>,
    #[serde(default)]
    object_name: Option<String>,
    #[serde(default)]
    object_type: Option<String>,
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
    DeleteObject,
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

/// Build a strictly validated IBM i CL command for job/spool/object lifecycle actions.
/// Every component is validated with `ObjectName` / `JobNumber` so injection is impossible.
fn build_action_command(req: &HostActionRequest) -> Result<String, HostApiError> {
    if matches!(req.action, HostActionKind::DeleteObject) {
        let lib = req
            .object_library
            .as_deref()
            .ok_or(ApiError::BadRequest)
            .and_then(|n| ObjectName::new(&n.to_ascii_uppercase()).map_err(|_| ApiError::BadRequest))?;
        let name = req
            .object_name
            .as_deref()
            .ok_or(ApiError::BadRequest)
            .and_then(|n| ObjectName::new(&n.to_ascii_uppercase()).map_err(|_| ApiError::BadRequest))?;
        let raw_type = req.object_type.as_deref().ok_or(ApiError::BadRequest)?;
        let stripped = raw_type.strip_prefix('*').unwrap_or(raw_type);
        if stripped.is_empty()
            || stripped.len() > 10
            || !stripped.bytes().all(|b| b.is_ascii_alphanumeric())
        {
            return Err(ApiError::BadRequest.into());
        }
        return Ok(format!(
            "DLTOBJ OBJ({}/{}) OBJTYPE(*{})",
            lib.expose(),
            name.expose(),
            stripped.to_ascii_uppercase()
        ));
    }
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
        HostActionKind::DeleteObject => unreachable!(),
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
        #[serde(default)]
        data_base64: Option<String>,
        #[serde(default)]
        text: Option<String>,
        #[serde(default)]
        ccsid: Option<u32>,
        #[serde(default)]
        length: Option<usize>,
    },
    Output {
        length: usize,
        #[serde(default)]
        decode_ccsid: Option<u32>,
    },
    InputOutput {
        #[serde(default)]
        data_base64: Option<String>,
        #[serde(default)]
        text: Option<String>,
        #[serde(default)]
        ccsid: Option<u32>,
        #[serde(default)]
        output_length: Option<usize>,
        #[serde(default)]
        decode_ccsid: Option<u32>,
    },
    Null,
}

#[derive(Serialize)]
struct ProgramOutputView {
    index: usize,
    data_base64: String,
    length: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    text: Option<String>,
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

fn encode_program_text(
    text: &str,
    ccsid: u32,
    length: Option<usize>,
) -> Result<Vec<u8>, HostApiError> {
    if ccsid == 1208 {
        let mut bytes = text.as_bytes().to_vec();
        if let Some(len) = length {
            if len == 0 || len > MAX_PROGRAM_ARG_BYTES || bytes.len() > len {
                return Err(ApiError::BadRequest.into());
            }
            bytes.resize(len, b' ');
        }
        return Ok(bytes);
    }
    let mut budget = Budget::new(ProgramLimits::default());
    if let Some(width) = length {
        if width == 0 || width > MAX_PROGRAM_ARG_BYTES {
            return Err(ApiError::BadRequest.into());
        }
        let vt = ValueType::Text {
            ccsid,
            width,
            padding: Padding::Space,
        };
        let encoded = vt
            .encode_owned(&ProgramValue::text(text.to_owned()), &mut budget)
            .map_err(|_| ApiError::BadRequest)?;
        return Ok(encoded.expose().to_vec());
    }
    if text.contains('\0') {
        return Err(ApiError::BadRequest.into());
    }
    if text.is_empty() {
        return Ok(Vec::new());
    }
    // Allocate enough width for DBCS SO/SI shifts (up to 4 bytes per char) and trim trailing NULs.
    let max_width = text
        .chars()
        .count()
        .saturating_mul(4)
        .max(text.len())
        .clamp(1, MAX_PROGRAM_ARG_BYTES);
    let vt = ValueType::Text {
        ccsid,
        width: max_width,
        padding: Padding::Zero,
    };
    let encoded = vt
        .encode_owned(&ProgramValue::text(text.to_owned()), &mut budget)
        .map_err(|_| ApiError::BadRequest)?;
    let bytes = encoded.expose();
    let end = bytes.iter().rposition(|&b| b != 0).map_or(0, |i| i + 1);
    Ok(bytes[..end].to_vec())
}

fn decode_program_text(bytes: &[u8], ccsid: u32) -> Option<String> {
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

fn build_program_params(specs: &[ProgramParamSpec]) -> Result<Vec<Parameter>, HostApiError> {
    let mut out = Vec::with_capacity(specs.len());
    for spec in specs {
        match spec {
            ProgramParamSpec::Input {
                data_base64,
                text,
                ccsid,
                length,
            } => {
                let bytes = match (data_base64.as_deref(), text.as_deref()) {
                    (Some(b64), None) => {
                        base64::decode(b64, MAX_PROGRAM_ARG_BYTES).ok_or(ApiError::BadRequest)?
                    }
                    (None, Some(t)) => {
                        encode_program_text(t, ccsid.unwrap_or(37), *length)?
                    }
                    _ => return Err(ApiError::BadRequest.into()),
                };
                out.push(Parameter::input(SecretBytes::new(bytes)));
            }
            ProgramParamSpec::Output { length, .. } => {
                if *length == 0 || *length > MAX_PROGRAM_ARG_BYTES {
                    return Err(ApiError::BadRequest.into());
                }
                out.push(Parameter::output(*length).map_err(|_| ApiError::BadRequest)?);
            }
            ProgramParamSpec::InputOutput {
                data_base64,
                text,
                ccsid,
                output_length,
                ..
            } => {
                let bytes = match (data_base64.as_deref(), text.as_deref()) {
                    (Some(b64), None) => {
                        base64::decode(b64, MAX_PROGRAM_ARG_BYTES).ok_or(ApiError::BadRequest)?
                    }
                    (None, Some(t)) => {
                        encode_program_text(t, ccsid.unwrap_or(37), *output_length)?
                    }
                    _ => return Err(ApiError::BadRequest.into()),
                };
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
            let decode_ccsids: Vec<Option<u32>> = req
                .parameters
                .iter()
                .map(|p| match p {
                    ProgramParamSpec::Output { decode_ccsid, .. } => *decode_ccsid,
                    ProgramParamSpec::InputOutput {
                        decode_ccsid,
                        ccsid,
                        ..
                    } => decode_ccsid.or(*ccsid),
                    _ => None,
                })
                .collect();
            let mut outputs = Vec::new();
            for idx in 0..reply.reply().output_count() {
                if let Some(output) = reply.reply().output(idx) {
                    let bytes = output
                        .expose_stored_prefix()
                        .unwrap_or_else(|_| output.expose_body());
                    let arg_idx = output.argument_index();
                    let text = decode_ccsids
                        .get(arg_idx)
                        .copied()
                        .flatten()
                        .and_then(|ccsid| decode_program_text(bytes, ccsid));
                    outputs.push(ProgramOutputView {
                        index: arg_idx,
                        data_base64: base64::encode(bytes),
                        length: bytes.len(),
                        text,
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
// 13b. POST /api/host/service-program (QZRUCLSP ServiceProgramCall)
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ServiceProgramCallRequest {
    system: Identifier,
    #[serde(default, deserialize_with = "crate::settings::deserialize_object")]
    selection: settings::Selection,
    #[serde(default)]
    ports: Option<PortOverrides>,
    timeout_ms: Option<u64>,
    credentials: HostCredentials,
    library: String,
    service_program: String,
    procedure: String,
    #[serde(default)]
    procedure_ccsid: Option<u32>,
    #[serde(default)]
    return_type: Option<ServiceReturnParam>,
    #[serde(default)]
    align: bool,
    #[serde(default)]
    parameters: Vec<ServiceParamSpec>,
    #[serde(default)]
    message_option: Option<MsgOpt>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ServiceReturnParam {
    Void,
    IntegerWithErrno,
    Int,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ServicePassModeParam {
    Reference,
    Value,
    Value32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ServiceParamSpec {
    #[serde(default)]
    pass_by: Option<ServicePassModeParam>,
    #[serde(default)]
    value: Option<i32>,
    #[serde(flatten)]
    param: Option<ProgramParamSpec>,
}

#[derive(Serialize)]
struct ServiceProgramCallResponse {
    return_code: u16,
    disposition: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    api_rejected: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    api_bytes_provided: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    api_bytes_available: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    return_value: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    errno: Option<i32>,
    outputs: Vec<ProgramOutputView>,
    messages: Vec<CommandMessageView>,
}

fn parse_service_program_name(
    library: &str,
    service_program: &str,
) -> Result<ServiceProgramName, HostApiError> {
    let lib = match library {
        "*LIBL" => Library::LibraryList,
        "*CURLIB" => Library::Current,
        other => Library::Name(ObjectName::new(other).map_err(|_| ApiError::BadRequest)?),
    };
    let name = ObjectName::new(service_program).map_err(|_| ApiError::BadRequest)?;
    Ok(ServiceProgramName::new(QualifiedObject::new(lib, name)))
}

fn build_service_params(
    specs: &[ServiceParamSpec],
) -> Result<(Vec<Parameter>, Vec<PassMode>, Vec<Option<u32>>), HostApiError> {
    let mut params = Vec::with_capacity(specs.len());
    let mut modes = Vec::with_capacity(specs.len());
    let mut decode_ccsids = Vec::with_capacity(specs.len());
    for spec in specs {
        let mode = match spec.pass_by {
            None | Some(ServicePassModeParam::Reference) => PassMode::Reference,
            Some(ServicePassModeParam::Value | ServicePassModeParam::Value32) => PassMode::Value32,
        };
        if mode == PassMode::Value32 {
            if let Some(v) = spec.value {
                params.push(Parameter::input(SecretBytes::new(v.to_be_bytes().to_vec())));
                modes.push(PassMode::Value32);
                decode_ccsids.push(None);
                continue;
            }
        }
        let inner = spec.param.as_ref().ok_or(ApiError::BadRequest)?;
        let built = build_program_params(std::slice::from_ref(inner))?;
        let param = built.into_iter().next().ok_or(ApiError::BadRequest)?;
        let decode_ccsid = match inner {
            ProgramParamSpec::Output { decode_ccsid, .. } => *decode_ccsid,
            ProgramParamSpec::InputOutput {
                decode_ccsid,
                ccsid,
                ..
            } => decode_ccsid.or(*ccsid),
            _ => None,
        };
        params.push(param);
        modes.push(mode);
        decode_ccsids.push(decode_ccsid);
    }
    Ok((params, modes, decode_ccsids))
}

pub(in crate::application) async fn service_program_call(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    request: Request,
) -> Response {
    execute_host_op(
        api,
        access,
        request,
        |req: &ServiceProgramCallRequest| {
            let _ = resolve_timeout(req.timeout_ms)?;
            let _ = parse_service_program_name(&req.library, &req.service_program)?;
            let mut budget = Budget::new(ProgramLimits::default());
            let _ = ProcedureName::new(
                &req.procedure,
                req.procedure_ccsid.unwrap_or(37),
                &mut budget,
            )
            .map_err(|_| ApiError::BadRequest)?;
            let _ = build_service_params(&req.parameters)?;
            let use_stored = req.credentials.validate()?;
            Ok((req.system.clone(), req.selection.clone(), use_stored))
        },
        |req, target| async move {
            let timeout = resolve_timeout(req.timeout_ms)?;
            let srvpgm = parse_service_program_name(&req.library, &req.service_program)?;
            let mut budget = Budget::new(ProgramLimits::default());
            let proc_name = ProcedureName::new(
                &req.procedure,
                req.procedure_ccsid.unwrap_or(37),
                &mut budget,
            )
            .map_err(|_| ApiError::BadRequest)?;
            let (params, modes, decode_ccsids) = build_service_params(&req.parameters)?;
            let returns = match req.return_type.unwrap_or(ServiceReturnParam::Void) {
                ServiceReturnParam::Void => ServiceReturn::Void,
                ServiceReturnParam::IntegerWithErrno | ServiceReturnParam::Int => {
                    ServiceReturn::IntegerWithErrno
                }
            };
            let service_opts = ServiceOptions {
                returns,
                align: req.align,
                messages: into_message_option(req.message_option),
            };
            let client =
                build_client(&target, req.ports.as_ref(), Some(Service::Command), timeout)?;
            let credentials = req.credentials.into_credentials(target.stored_password)?;
            let conn = client.connect(Service::Command, credentials, None).await?;
            let options = CommandOptions::default()
                .with_timeout(timeout)
                .map_err(|_| ApiError::BadRequest)?;
            let mut cmd = CommandClient::open(conn, options).await?;
            let reply = cmd
                .call_service(srvpgm, proc_name, params, &modes, service_opts)
                .await?;
            let disposition = match reply.disposition() {
                ReplyDisposition::Ready => "ready",
                ReplyDisposition::Closed => "closed",
            };
            let srv_reply = reply.reply();
            let raw = srv_reply.reply();
            let return_code = raw.return_code();
            let (api_rejected, api_bytes_provided, api_bytes_available, return_value, errno) =
                match srv_reply.value_result() {
                    Ok(Some(vals)) => (
                        Some(vals.api_rejected()),
                        Some(vals.api_bytes_provided()),
                        Some(vals.api_bytes_available()),
                        vals.returned().and_then(|r| r.integer()),
                        vals.returned().and_then(|r| r.errno()),
                    ),
                    _ => (None, None, None, None, None),
                };
            let mut outputs = Vec::new();
            let mut user_idx = 0usize;
            while let Some(output) = srv_reply.user_output(user_idx) {
                let bytes = output
                    .expose_stored_prefix()
                    .unwrap_or_else(|_| output.expose_body());
                let arg_idx = output.argument_index().saturating_sub(7);
                let text = decode_ccsids
                    .get(arg_idx)
                    .copied()
                    .flatten()
                    .and_then(|ccsid| decode_program_text(bytes, ccsid));
                outputs.push(ProgramOutputView {
                    index: arg_idx,
                    data_base64: base64::encode(bytes),
                    length: bytes.len(),
                    text,
                });
                user_idx += 1;
            }
            let messages = collect_messages(raw);
            let _ = cmd.close().await;
            Ok(ServiceProgramCallResponse {
                return_code,
                disposition,
                api_rejected,
                api_bytes_provided,
                api_bytes_available,
                return_value,
                errno,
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
    length_ref: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    precision: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    count: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    count_ref: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    init: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ccsid: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ccsid_ref: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    passby: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    outputsize: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    outputsize_ref: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    offset: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    offset_ref: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    offsetfrom: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    offsetfrom_ref: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    path: Option<String>,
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
    #[serde(skip_serializing_if = "Option::is_none")]
    path: Option<String>,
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

fn pcml_full_path(schema: &CompiledSchema, target_idx: usize) -> Option<String> {
    let mut parts = Vec::new();
    let mut current = schema.node(target_idx)?;
    loop {
        if let Some(name) = current.source().expose_name() {
            parts.push(name.to_owned());
        }
        if matches!(current.source().kind(), ElementKind::Program) {
            break;
        }
        match current.parent() {
            Some(parent) => current = parent,
            None => break,
        }
    }
    if parts.is_empty() {
        return None;
    }
    parts.reverse();
    Some(parts.join("."))
}

fn resolve_binding(
    schema: &CompiledSchema,
    node: &CompiledNode<'_>,
    kind: DimensionKind,
    attr_name: &str,
) -> (Option<u32>, Option<String>) {
    match node.dimension(kind) {
        Some(Binding::Literal(n)) => (Some(n), None),
        Some(Binding::Node(target_idx)) => {
            let name = pcml_full_path(schema, target_idx)
                .or_else(|| node.source().expose_attribute(attr_name).map(str::to_owned));
            (None, name)
        }
        None => (None, None),
    }
}

fn build_pcml_field_view(schema: &CompiledSchema, node: CompiledNode<'_>) -> PcmlFieldView {
    let source = node.source();
    let kind = match source.kind() {
        ElementKind::Data => "data",
        ElementKind::Struct => "struct",
        ElementKind::Program => "program",
        ElementKind::Pcml => "pcml",
        ElementKind::Whitespace => "whitespace",
    };
    let (length, length_ref) = resolve_binding(schema, &node, DimensionKind::Length, "length");
    let (count, count_ref) = resolve_binding(schema, &node, DimensionKind::Count, "count");
    let (ccsid, ccsid_ref) = resolve_binding(schema, &node, DimensionKind::Ccsid, "ccsid");
    let (outputsize, outputsize_ref) =
        resolve_binding(schema, &node, DimensionKind::OutputSize, "outputsize");
    let (offset, offset_ref) = resolve_binding(schema, &node, DimensionKind::Offset, "offset");
    let (offsetfrom, offsetfrom_ref) = match node.offset_from() {
        Some(OriginBinding::Literal(v)) => (Some(i64::from(v)), None),
        Some(OriginBinding::Ancestor(target_idx)) => {
            let name = pcml_full_path(schema, target_idx)
                .or_else(|| source.expose_attribute("offsetfrom").map(str::to_owned));
            (None, name)
        }
        None => (None, None),
    };
    let passby = source.pass_by().map(|p| match p {
        PassBy::Reference => "reference",
        PassBy::Value => "value",
    });
    let init = source.expose_attribute("init").map(str::to_owned);
    let path = source.expose_attribute("path").map(str::to_owned);
    let children = node
        .children()
        .map(|c| build_pcml_field_view(schema, c))
        .collect();
    PcmlFieldView {
        name: source.expose_name().unwrap_or_default().to_owned(),
        kind,
        data_type: source.data_type().map(data_type_name),
        usage: node.effective_usage().map(usage_name),
        length,
        length_ref,
        precision: node.effective_precision(),
        count,
        count_ref,
        init,
        ccsid,
        ccsid_ref,
        passby,
        outputsize,
        outputsize_ref,
        offset,
        offset_ref,
        offsetfrom,
        offsetfrom_ref,
        path,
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
            let prog_node = prog.node();
            PcmlProgramView {
                name: prog_node.source().expose_name().unwrap_or_default().to_owned(),
                target_name: target.expose_name().to_owned(),
                library: target.expose_library().map(str::to_owned),
                entrypoint: target.expose_entrypoint().map(str::to_owned),
                path: prog_node.source().expose_attribute("path").map(str::to_owned),
                fields: prog_node
                    .children()
                    .map(|c| build_pcml_field_view(&compiled, c))
                    .collect(),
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
                    let v = value
                        .as_i64()
                        .or_else(|| value.as_str().and_then(|s| s.trim().parse::<i64>().ok()))
                        .ok_or(ApiError::BadRequest)?;
                    Ok(ProgramValue::I64(v))
                }
                (8, true) => {
                    let v = value
                        .as_u64()
                        .or_else(|| value.as_str().and_then(|s| s.trim().parse::<u64>().ok()))
                        .ok_or(ApiError::BadRequest)?;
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
    // PCML `count="0"` is a scalar (matches `pcml::value::is_array`), only positive or dynamic counts are arrays.
    let is_array = matches!(
        node.dimension(DimensionKind::Count),
        Some(Binding::Literal(n)) if n > 0
    ) || matches!(node.dimension(DimensionKind::Count), Some(Binding::Node(_)));
    if is_array {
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
                Ok(None) => JsonValue::Object(Map::new()),
                Err(_) => {
                    let _ = cmd.close().await;
                    return Err(ApiError::Unavailable.into());
                }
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

const DBMON_SELECT_COLUMNS: &str = "QQRID, QQUCNT, QQ1000, QQTFN, QQTLN, QQI1, \
    QQQDTN, QQQDTL, QVQTBL, QVQLIB, QVINAM, QVILIB, QQTOTR, QQREST, QQEPT, \
    QQIDXA, QQIDXD, QQRCOD, QQJNP, QQC21, QVC14, QQI7";

#[derive(Serialize)]
struct PlanNodeView {
    record_id: i32,
    label: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    table: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    estimated_rows: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    base_table: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    query_table: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    index_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    total_rows: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    estimated_time_ms: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    estimated_processing_time: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    index_advised: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    index_advised_columns: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason_code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    join_position: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    operation: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    index_used: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    estimated_cost: Option<i64>,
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

struct DbmonRecord {
    record_id: i32,
    statement_id: String,
    sql_text: String,
    table_name: String,
    table_library: String,
    estimated_rows: Option<i64>,
    base_table_name: String,
    base_table_library: String,
    query_table_name: String,
    query_table_library: String,
    index_name: String,
    index_library: String,
    total_rows: Option<i64>,
    estimated_time_ms: Option<i64>,
    estimated_processing_time: Option<i64>,
    index_advised: String,
    index_advised_columns: String,
    reason_code: String,
    join_position: Option<i64>,
    operation: String,
    index_used: String,
    estimated_cost: Option<i64>,
}

fn dbmon_record_label(record_id: i32) -> &'static str {
    match record_id {
        1000 => "SQL Statement",
        3000 => "Table Scan",
        3001 => "Index Scan",
        3002 => "Index Created",
        3003 => "Sort / Temporary Index",
        3004 => "Temporary Table",
        3005 => "Table Probe",
        3006 => "Access Plan Rebuilt",
        3007 => "Optimizer Timed Out",
        3008 => "Subquery Processing",
        3010 => "Host Variables",
        3014 => "Generic Plan",
        3015 => "Statistics Information",
        3018 => "Monitor Header",
        3019 => "Rows Retrieved",
        3020 => "Index Advised",
        3021 => "Bitmap Created",
        3023 => "Temp Hash Table Created",
        3025 => "Distinct Processing",
        3026 => "Set Operation",
        3028 => "Grouping",
        _ => "Monitor Record",
    }
}

fn qualify_dbmon_name(library: &str, name: &str) -> Option<String> {
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    let lib = library.trim();
    if lib.is_empty() {
        Some(name.to_owned())
    } else {
        Some(format!("{lib}.{name}"))
    }
}

fn opt_non_empty(s: &str) -> Option<String> {
    let t = s.trim();
    if t.is_empty() {
        None
    } else {
        Some(t.to_owned())
    }
}

fn summarize_dbmon_records(records: &[DbmonRecord]) -> (Vec<PlanSummaryView>, Vec<PlanDetailView>) {
    let mut grouped: BTreeMap<&str, Vec<&DbmonRecord>> = BTreeMap::new();
    for rec in records {
        grouped
            .entry(rec.statement_id.as_str())
            .or_default()
            .push(rec);
    }
    let mut summaries = Vec::with_capacity(grouped.len());
    let mut details = Vec::with_capacity(grouped.len());
    for (stmt_id, group) in grouped {
        if stmt_id == "0"
            && group
                .iter()
                .all(|rec| matches!(rec.record_id, 1000 | 3018))
        {
            continue;
        }
        let statement = group
            .iter()
            .find_map(|r| {
                let s = r.sql_text.trim();
                (!s.is_empty()).then(|| s.to_owned())
            })
            .unwrap_or_default();
        let mut tables: Vec<String> = Vec::new();
        let mut nodes: Vec<PlanNodeView> = Vec::with_capacity(group.len());
        for rec in &group {
            let table = qualify_dbmon_name(&rec.table_library, &rec.table_name);
            let base_table = qualify_dbmon_name(&rec.base_table_library, &rec.base_table_name);
            let query_table = qualify_dbmon_name(&rec.query_table_library, &rec.query_table_name);
            let index_name = qualify_dbmon_name(&rec.index_library, &rec.index_name);
            for tbl in [&table, &base_table, &query_table].into_iter().flatten() {
                if !tables.contains(tbl) {
                    tables.push(tbl.clone());
                }
            }
            nodes.push(PlanNodeView {
                record_id: rec.record_id,
                label: dbmon_record_label(rec.record_id),
                table,
                estimated_rows: rec.estimated_rows,
                base_table,
                query_table,
                index_name,
                total_rows: rec.total_rows,
                estimated_time_ms: rec.estimated_time_ms,
                estimated_processing_time: rec.estimated_processing_time,
                index_advised: opt_non_empty(&rec.index_advised),
                index_advised_columns: opt_non_empty(&rec.index_advised_columns),
                reason_code: opt_non_empty(&rec.reason_code),
                join_position: rec.join_position,
                operation: opt_non_empty(&rec.operation),
                index_used: opt_non_empty(&rec.index_used),
                estimated_cost: rec.estimated_cost,
            });
        }
        summaries.push(PlanSummaryView {
            statement_id: stmt_id.to_owned(),
            statement: statement.clone(),
            tables: tables.clone(),
            record_count: group.len(),
        });
        details.push(PlanDetailView {
            statement_id: stmt_id.to_owned(),
            statement,
            tables,
            nodes,
            record_count: group.len(),
        });
    }
    (summaries, details)
}

fn fresh_cleanup_deadline(timeout: std::time::Duration) -> Deadline {
    let clamped = timeout.clamp(
        std::time::Duration::from_millis(1),
        std::time::Duration::from_secs(5),
    );
    Deadline::after(clamped).expect("clamped cleanup duration is within valid Deadline bounds")
}

async fn fetch_dbmon_records(
    db: &mut Database,
    select_sql: SqlText,
    max_rows: usize,
    deadline: Deadline,
    timeout: std::time::Duration,
) -> Result<Vec<DbmonRecord>, HostApiError> {
    let mut records = Vec::new();
    let stmt = db.prepare(select_sql, StatementKind::Query, deadline).await?;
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
            let _ = db
                .close_statement(&stmt, fresh_cleanup_deadline(timeout))
                .await;
            return Err(err);
        }
    };
    if let Some(result) = exec.current_result() {
        while records.len() < max_rows {
            let rem = (max_rows - records.len()).min(64) as u32;
            let Some(batch_size) = NonZeroU32::new(rem) else {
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
                    let cleanup = fresh_cleanup_deadline(timeout);
                    let _ = db.close_result(result, cleanup).await;
                    let _ = db.close_statement(&stmt, cleanup).await;
                    return Err(err);
                }
            };
            for r in 0..batch.row_count() {
                records.push(DbmonRecord {
                    record_id: cell_to_i64(batch.cell(r, 0)).unwrap_or(0) as i32,
                    statement_id: cell_to_string(batch.cell(r, 1)).trim().to_owned(),
                    sql_text: cell_to_string(batch.cell(r, 2)),
                    table_name: cell_to_string(batch.cell(r, 3)),
                    table_library: cell_to_string(batch.cell(r, 4)),
                    estimated_rows: cell_to_i64(batch.cell(r, 5)),
                    base_table_name: cell_to_string(batch.cell(r, 6)),
                    base_table_library: cell_to_string(batch.cell(r, 7)),
                    query_table_name: cell_to_string(batch.cell(r, 8)),
                    query_table_library: cell_to_string(batch.cell(r, 9)),
                    index_name: cell_to_string(batch.cell(r, 10)),
                    index_library: cell_to_string(batch.cell(r, 11)),
                    total_rows: cell_to_i64(batch.cell(r, 12)),
                    estimated_time_ms: cell_to_i64(batch.cell(r, 13)),
                    estimated_processing_time: cell_to_i64(batch.cell(r, 14)),
                    index_advised: cell_to_string(batch.cell(r, 15)),
                    index_advised_columns: cell_to_string(batch.cell(r, 16)),
                    reason_code: cell_to_string(batch.cell(r, 17)),
                    join_position: cell_to_i64(batch.cell(r, 18)),
                    operation: cell_to_string(batch.cell(r, 19)),
                    index_used: cell_to_string(batch.cell(r, 20)),
                    estimated_cost: cell_to_i64(batch.cell(r, 21)),
                });
            }
            if batch.state() != FetchState::More || batch.row_count() == 0 {
                break;
            }
        }
        let _ = db
            .close_result(result, fresh_cleanup_deadline(timeout))
            .await;
    }
    let _ = db
        .close_statement(&stmt, fresh_cleanup_deadline(timeout))
        .await;
    Ok(records)
}

fn is_dbmon_auth_failure(failure: &DatabaseFailure) -> bool {
    if failure.cause() != DatabaseFailureCause::SqlRejected {
        return false;
    }
    let Some(diagnostics) = failure.diagnostics() else {
        return false;
    };
    let mut budget = WorkBudget::new(DatabaseLimits::default());
    let mut counter = budget.execution();
    let Ok(mut work) = counter.operation(&mut budget) else {
        return false;
    };
    (0..diagnostics.record_count()).any(|index| {
        let Some(DiagnosticRef::Sqlca(sqlca)) = diagnostics.record(index) else {
            return false;
        };
        let Some(code) = sqlca.sql_code() else {
            return false;
        };
        let Some(state) = sqlca.sql_state() else {
            return false;
        };
        let mut decoded = [0u8; 15];
        state
            .decode_into(&mut decoded, &mut work)
            .ok()
            .and_then(|len| std::str::from_utf8(&decoded[..len]).ok())
            .is_some_and(|st| is_plan_cache_auth_failure(code, st))
    })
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
    let mode = if sql.len() > SQL_EXTENDED_TEXT_THRESHOLD {
        TextMode::Extended
    } else {
        TextMode::Short
    };
    SqlText::new(sql, MAX_SQL_CCSID, mode, &ledger, &mut work).map_err(|_| ApiError::BadRequest)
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
                "CALL QSYS2.DUMP_PLAN_CACHE_TOPN('QTEMP', 'TS5250PC', {top_n}, 'RUNTIME')"
            ))?;
            let select_sql =
                make_sql_text(&format!("SELECT {DBMON_SELECT_COLUMNS} FROM QTEMP.TS5250PC"))?;
            let drop_sql = make_sql_text("DROP TABLE QTEMP.TS5250PC")?;
            let client =
                build_client(&target, req.ports.as_ref(), Some(Service::Database), timeout)?;
            let credentials = req.credentials.into_credentials(target.stored_password)?;
            let conn = client.connect(Service::Database, credentials, None).await?;
            let db_opts =
                DatabaseOptions::new(MAX_SQL_CCSID, DatabaseLimits::default(), CommitmentControl::None)
                    .map_err(|_| ApiError::BadRequest)?;
            let deadline = Deadline::after(timeout).map_err(|_| ApiError::BadRequest)?;
            let mut db = Database::open(conn, db_opts, deadline).await?;

            // Dump plan cache top-N into QTEMP.TS5250PC; detect insufficient authority cleanly.
            let dump_stmt = db.prepare(dump_sql, StatementKind::Call, deadline).await?;
            let dump_res = match db.start_execute(&dump_stmt, &[]) {
                Ok(op) => match op.run(deadline).await {
                    Ok(_) => Ok(()),
                    Err(e) => {
                        let is_auth = is_dbmon_auth_failure(e.failure());
                        Err((is_auth, HostApiError::from(e.failure())))
                    }
                },
                Err(err) => {
                    let is_auth = is_dbmon_auth_failure(&err);
                    Err((is_auth, HostApiError::from(err)))
                }
            };
            let _ = db
                .close_statement(&dump_stmt, fresh_cleanup_deadline(timeout))
                .await;
            if let Err((is_auth, api_err)) = dump_res {
                let _ = db.close(fresh_cleanup_deadline(timeout)).await;
                if is_auth {
                    return Ok(SqlPlansResponse {
                        status: "unavailable",
                        reason: Some("insufficient_authority"),
                        items: Vec::new(),
                        details: Vec::new(),
                        record_count: 0,
                    });
                }
                return Err(api_err);
            }

            let fetch_res =
                fetch_dbmon_records(&mut db, select_sql, max_rows, deadline, timeout).await;
            let drop_cleanup = fresh_cleanup_deadline(timeout);
            if let Ok(drop_stmt) = db
                .prepare(drop_sql, StatementKind::Change, drop_cleanup)
                .await
            {
                if let Ok(op) = db.start_execute(&drop_stmt, &[]) {
                    let _ = op.run(drop_cleanup).await;
                }
                let _ = db.close_statement(&drop_stmt, drop_cleanup).await;
            }
            let _ = db.close(fresh_cleanup_deadline(timeout)).await;
            let records = fetch_res?;
            let record_count = records.len();
            let (items, details) = summarize_dbmon_records(&records);
            Ok(SqlPlansResponse {
                status: "available",
                reason: None,
                items,
                details,
                record_count,
            })
        },
    )
    .await
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
enum SqlExplainMode {
    Run,
    NoRows,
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
    mode: Option<SqlExplainMode>,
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
            if matches!(req.mode, Some(SqlExplainMode::NoRows))
                && classify_sql_statement(&req.sql) != StatementKind::Query
            {
                return Err(HostApiError::Host {
                    status: StatusCode::BAD_REQUEST,
                    code: "INVALID_REQUEST",
                    message: "行を返さずに計画だけ取るモードは SELECT 系の文でのみ使えます",
                    kind: "invalid_input",
                    phase: "sql_explain",
                    delivery: "not_sent",
                    host_return_code: None,
                });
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
            let target_kind = classify_sql_statement(&req.sql);
            let target_sql = make_sql_text(&req.sql)?;
            let end_mon = make_sql_text("CALL QSYS2.QCMDEXC('ENDDBMON JOB(*)')")?;
            let select_sql =
                make_sql_text(&format!("SELECT {DBMON_SELECT_COLUMNS} FROM QTEMP.TS5250EX"))?;
            let drop_sql = make_sql_text("DROP TABLE QTEMP.TS5250EX")?;
            let client =
                build_client(&target, req.ports.as_ref(), Some(Service::Database), timeout)?;
            let credentials = req.credentials.into_credentials(target.stored_password)?;
            let conn = client.connect(Service::Database, credentials, None).await?;
            let db_opts =
                DatabaseOptions::new(MAX_SQL_CCSID, DatabaseLimits::default(), CommitmentControl::None)
                    .map_err(|_| ApiError::BadRequest)?;
            let deadline = Deadline::after(timeout).map_err(|_| ApiError::BadRequest)?;
            let mut db = Database::open(conn, db_opts, deadline).await?;

            // Start self-job DBMON into QTEMP.TS5250EX.
            let start_stmt = db.prepare(start_mon, StatementKind::Call, deadline).await?;
            let start_res = match db.start_execute(&start_stmt, &[]) {
                Ok(op) => op.run(deadline).await.map(|_| ()).map_err(|e| HostApiError::from(e.failure())),
                Err(err) => Err(HostApiError::from(err)),
            };
            let _ = db
                .close_statement(&start_stmt, fresh_cleanup_deadline(timeout))
                .await;
            if let Err(err) = start_res {
                let _ = db.close(fresh_cleanup_deadline(timeout)).await;
                return Err(err);
            }

            // Prepare and execute target SQL so IBM i DBMON records real optimizer plan entries.
            let target_err = match db.prepare(target_sql, target_kind, deadline).await {
                Ok(stmt) => {
                    let exec_res = match db.start_execute(&stmt, &[]) {
                        Ok(op) => op.run(deadline).await.map_err(|e| HostApiError::from(e.failure())),
                        Err(err) => Err(HostApiError::from(err)),
                    };
                    let err = match exec_res {
                        Ok(exec) => {
                            if let Some(res) = exec.current_result() {
                                let _ = db.close_result(res, fresh_cleanup_deadline(timeout)).await;
                            }
                            None
                        }
                        Err(err) => Some(err),
                    };
                    let _ = db
                        .close_statement(&stmt, fresh_cleanup_deadline(timeout))
                        .await;
                    err
                }
                Err(err) => Some(HostApiError::from(err)),
            };

            // Always end DBMON even if the target SQL failed.
            let end_cleanup = fresh_cleanup_deadline(timeout);
            if let Ok(end_stmt) = db.prepare(end_mon, StatementKind::Call, end_cleanup).await {
                if let Ok(op) = db.start_execute(&end_stmt, &[]) {
                    let _ = op.run(end_cleanup).await;
                }
                let _ = db.close_statement(&end_stmt, end_cleanup).await;
            }

            if let Some(err) = target_err {
                let drop_cleanup = fresh_cleanup_deadline(timeout);
                if let Ok(drop_stmt) = db.prepare(drop_sql, StatementKind::Change, drop_cleanup).await {
                    if let Ok(op) = db.start_execute(&drop_stmt, &[]) {
                        let _ = op.run(drop_cleanup).await;
                    }
                    let _ = db.close_statement(&drop_stmt, drop_cleanup).await;
                }
                let _ = db.close(fresh_cleanup_deadline(timeout)).await;
                return Err(err);
            }

            // Read all monitor records from QTEMP.TS5250EX, drop the temp table, and select the target QQUCNT.
            let fetch_res =
                fetch_dbmon_records(&mut db, select_sql, max_rows, deadline, timeout).await;
            let drop_cleanup = fresh_cleanup_deadline(timeout);
            if let Ok(drop_stmt) = db.prepare(drop_sql, StatementKind::Change, drop_cleanup).await {
                if let Ok(op) = db.start_execute(&drop_stmt, &[]) {
                    let _ = op.run(drop_cleanup).await;
                }
                let _ = db.close_statement(&drop_stmt, drop_cleanup).await;
            }
            let _ = db.close(fresh_cleanup_deadline(timeout)).await;
            let records = fetch_res?;

            // Pick the non-zero QQUCNT with the highest number of plan records (skipping QQUCNT="0" and ENDDBMON).
            let record_count = records.len();
            let (_summaries, details) = summarize_dbmon_records(&records);
            let detail = details
                .into_iter()
                .filter(|d| {
                    d.statement_id != "0"
                        && !d.statement.to_ascii_uppercase().contains("ENDDBMON")
                })
                .max_by_key(|d| d.record_count);
            Ok(SqlExplainResponse {
                detail,
                record_count,
            })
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
                    let cleanup = fresh_cleanup_deadline(timeout);
                    let _ = db.close_statement(&stmt, cleanup).await;
                    let _ = db.close(cleanup).await;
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
                            let cleanup = fresh_cleanup_deadline(timeout);
                            let _ = db.close_result(result, cleanup).await;
                            let _ = db.close_statement(&stmt, cleanup).await;
                            let _ = db.close(cleanup).await;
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
                let _ = db
                    .close_result(result, fresh_cleanup_deadline(timeout))
                    .await;
            }
            let cleanup = fresh_cleanup_deadline(timeout);
            let _ = db.close_statement(&stmt, cleanup).await;
            let _ = db.close(cleanup).await;
            Ok(ListMembersResponse {
                library: lib.expose().to_owned(),
                file: file.expose().to_owned(),
                items,
            })
        },
    )
    .await
}

// ---------------------------------------------------------------------------
// 19. POST /api/host/ifs/zip (Pure-Rust STORE ZIP archive of IFS directory)
// ---------------------------------------------------------------------------

const MAX_ZIP_FILES: usize = 128;
const MAX_ZIP_TOTAL_BYTES: usize = 2 * 1024 * 1024;
const MAX_ZIP_SINGLE_FILE_BYTES: usize = 256 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct IfsZipRequest {
    system: Identifier,
    #[serde(default, deserialize_with = "crate::settings::deserialize_object")]
    selection: settings::Selection,
    #[serde(default)]
    ports: Option<PortOverrides>,
    timeout_ms: Option<u64>,
    credentials: HostCredentials,
    path: String,
    #[serde(default)]
    max_files: Option<usize>,
    #[serde(default)]
    max_bytes: Option<usize>,
}

#[derive(Serialize)]
struct IfsZipResponse {
    zip_base64: String,
    file_count: usize,
    total_bytes: usize,
    truncated: bool,
}

fn crc32_ieee(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            if (crc & 1) != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

/// Build a valid ZIP archive (STORE method, UTF-8 filenames) with zero external crates.
fn build_zip_archive(entries: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, data) in entries {
        let name_bytes = name.as_bytes();
        let crc = crc32_ieee(data);
        let size = data.len() as u32;
        let local_offset = out.len() as u32;

        // Local file header (30 bytes + filename + data)
        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes()); // version needed
        out.extend_from_slice(&0x0800u16.to_le_bytes()); // UTF-8 flag
        out.extend_from_slice(&0u16.to_le_bytes()); // method = STORE
        out.extend_from_slice(&0u16.to_le_bytes()); // mod time
        out.extend_from_slice(&0u16.to_le_bytes()); // mod date
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // extra len
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(data);

        // Central directory header (46 bytes + filename)
        central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes()); // version made by
        central.extend_from_slice(&20u16.to_le_bytes()); // version needed
        central.extend_from_slice(&0x0800u16.to_le_bytes()); // UTF-8 flag
        central.extend_from_slice(&0u16.to_le_bytes()); // method = STORE
        central.extend_from_slice(&0u16.to_le_bytes()); // mod time
        central.extend_from_slice(&0u16.to_le_bytes()); // mod date
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes()); // extra len
        central.extend_from_slice(&0u16.to_le_bytes()); // comment len
        central.extend_from_slice(&0u16.to_le_bytes()); // disk number
        central.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
        central.extend_from_slice(&0u32.to_le_bytes()); // external attrs
        central.extend_from_slice(&local_offset.to_le_bytes());
        central.extend_from_slice(name_bytes);
    }
    let central_offset = out.len() as u32;
    let central_size = central.len() as u32;
    out.extend_from_slice(&central);

    // End of central directory record (22 bytes)
    let count = entries.len() as u16;
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&central_size.to_le_bytes());
    out.extend_from_slice(&central_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

pub(in crate::application) async fn ifs_zip(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    request: Request,
) -> Response {
    execute_host_op(
        api,
        access,
        request,
        |req: &IfsZipRequest| {
            let _ = resolve_timeout(req.timeout_ms)?;
            let path = IfsPath::new(&req.path).map_err(|_| ApiError::BadRequest)?;
            if path.is_root() {
                return Err(ApiError::BadRequest.into());
            }
            let max_files = req.max_files.unwrap_or(MAX_ZIP_FILES);
            let max_bytes = req.max_bytes.unwrap_or(MAX_ZIP_TOTAL_BYTES);
            if max_files == 0 || max_files > MAX_ZIP_FILES || max_bytes == 0 || max_bytes > MAX_ZIP_TOTAL_BYTES {
                return Err(ApiError::BadRequest.into());
            }
            let use_stored = req.credentials.validate()?;
            Ok((req.system.clone(), req.selection.clone(), use_stored))
        },
        |req, target| async move {
            let timeout = resolve_timeout(req.timeout_ms)?;
            let max_files = req.max_files.unwrap_or(MAX_ZIP_FILES);
            let max_bytes = req.max_bytes.unwrap_or(MAX_ZIP_TOTAL_BYTES);
            let root = IfsPath::new(&req.path).map_err(|_| ApiError::BadRequest)?;
            let client = build_client(&target, req.ports.as_ref(), Some(Service::File), timeout)?;
            let credentials = req.credentials.into_credentials(target.stored_password)?;
            let conn = client.connect(Service::File, credentials, None).await?;
            let ifs_timeout = timeout.min(std::time::Duration::from_secs(30));
            let ifs_opts = IfsOptions::default()
                .with_timeout(ifs_timeout)
                .map_err(|_| ApiError::BadRequest)?;
            let mut ifs = IfsClient::open(conn, ifs_opts).await?;

            let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
            let mut total_bytes = 0usize;
            let mut truncated = false;
            let mut dirs_visited = 0usize;
            let mut dirs: Vec<(String, String)> = vec![(root.expose().to_owned(), String::new())];

            while let Some((dir_path, rel_prefix)) = dirs.pop() {
                if entries.len() >= max_files || total_bytes >= max_bytes {
                    truncated = true;
                    break;
                }
                dirs_visited += 1;
                if dirs_visited > MAX_ZIP_DIRECTORIES {
                    truncated = true;
                    break;
                }
                let path = IfsPath::new(&dir_path).map_err(|_| ApiError::BadRequest)?;
                let mut child_files = Vec::new();
                let mut missing_dir = false;
                {
                    let mut cursor = ifs.list_directory(&path, IfsListOptions::default())?;
                    while let Some(page) = cursor.next_page().await? {
                        let base = dir_path.trim_end_matches('/');
                        for entry in page.entries {
                            let name = entry.name().trim();
                            if name.is_empty() || name == "." || name == ".." {
                                continue;
                            }
                            let child_full = format!("{base}/{name}");
                            let child_rel = if rel_prefix.is_empty() {
                                name.to_owned()
                            } else {
                                format!("{rel_prefix}/{name}")
                            };
                            if entry.kind == IfsObjectKind::Directory {
                                dirs.push((child_full, child_rel));
                            } else {
                                child_files.push((child_full, child_rel));
                            }
                        }
                        match page.end {
                            IfsPageEnd::Complete => break,
                            IfsPageEnd::More => continue,
                            IfsPageEnd::PageLimit => {
                                truncated = true;
                                break;
                            }
                            IfsPageEnd::Missing(_) => {
                                missing_dir = true;
                                break;
                            }
                        }
                    }
                }
                if missing_dir {
                    if dirs_visited == 1 {
                        let _ = ifs.close().await;
                        return Err(HostApiError::Host {
                            status: StatusCode::UNPROCESSABLE_ENTITY,
                            code: "HOST_REJECTED",
                            message: "指定されたIFSパスが見つかりません",
                            kind: "not_found",
                            phase: "ifs_zip",
                            delivery: "reply_received",
                            host_return_code: None,
                        });
                    }
                    continue;
                }
                for (child_full, child_rel) in child_files {
                    if entries.len() >= max_files || total_bytes >= max_bytes {
                        truncated = true;
                        break;
                    }
                    let remaining = (max_bytes - total_bytes).min(MAX_ZIP_SINGLE_FILE_BYTES);
                    if remaining == 0 {
                        truncated = true;
                        break;
                    }
                    let file_path = IfsPath::new(&child_full).map_err(|_| ApiError::BadRequest)?;
                    let read_opts = IfsReadOptions::default()
                        .with_limits(
                            remaining,
                            16384.min(remaining),
                            64,
                            remaining.saturating_mul(2).max(65536),
                        )
                        .map_err(|_| ApiError::BadRequest)?;
                    let read_res = ifs.read_file(&file_path, read_opts).await;
                    match read_res.end() {
                        IfsReadEnd::Eof | IfsReadEnd::RangeComplete => {}
                        IfsReadEnd::Limit(_) => {
                            truncated = true;
                        }
                        IfsReadEnd::Failed(failure) => {
                            let _ = ifs.close().await;
                            return Err(HostApiError::from(failure));
                        }
                    }
                    let body = read_res.body().expose().to_vec();
                    total_bytes += body.len();
                    entries.push((child_rel, body));
                }
            }
            let _ = ifs.close().await;

            let zip_bytes = build_zip_archive(&entries);
            Ok(IfsZipResponse {
                zip_base64: base64::encode(&zip_bytes),
                file_count: entries.len(),
                total_bytes,
                truncated,
            })
        },
    )
    .await
}

// ---------------------------------------------------------------------------
// 20–24. POST /api/host/messages/{list,send,reply,clear,remove}
// ---------------------------------------------------------------------------

fn quote_cl_string(s: &str) -> Result<String, ApiError> {
    if s.len() > 2048 || s.chars().any(|c| c.is_control()) {
        return Err(ApiError::BadRequest);
    }
    Ok(format!("'{}'", s.replace('\'', "''")))
}

fn validate_msgq_target(library: &str, queue: &str) -> Result<(String, String), ApiError> {
    let lib = match library.to_ascii_uppercase().as_str() {
        "*LIBL" | "*CURLIB" => library.to_ascii_uppercase(),
        other => ObjectName::new(other)
            .map_err(|_| ApiError::BadRequest)?
            .expose()
            .to_owned(),
    };
    let q = match queue.to_ascii_uppercase().as_str() {
        "*SYSOPR" | "*REQUESTER" => queue.to_ascii_uppercase(),
        other => ObjectName::new(other)
            .map_err(|_| ApiError::BadRequest)?
            .expose()
            .to_owned(),
    };
    Ok((lib, q))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MessagesListRequest {
    system: Identifier,
    #[serde(default, deserialize_with = "crate::settings::deserialize_object")]
    selection: settings::Selection,
    #[serde(default)]
    ports: Option<PortOverrides>,
    timeout_ms: Option<u64>,
    credentials: HostCredentials,
    #[serde(default)]
    library: Option<String>,
    #[serde(default)]
    queue: Option<String>,
    #[serde(default)]
    only_inquiry: Option<bool>,
    #[serde(default)]
    max_entries: Option<usize>,
}

#[derive(Serialize)]
struct MessageEntryView {
    message_key: String,
    message_id: String,
    message_type: String,
    severity: Option<i64>,
    text: String,
    second_level_text: String,
    reply_status: String,
    from_user: String,
    from_job: String,
    timestamp: String,
}

#[derive(Serialize)]
struct MessagesListResponse {
    library: String,
    queue: String,
    items: Vec<MessageEntryView>,
}

pub(in crate::application) async fn messages_list(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    request: Request,
) -> Response {
    execute_host_op(
        api,
        access,
        request,
        |req: &MessagesListRequest| {
            let _ = resolve_timeout(req.timeout_ms)?;
            let lib = req.library.as_deref().unwrap_or("QSYS");
            let q = req.queue.as_deref().unwrap_or("QSYSOPR");
            let _ = validate_msgq_target(lib, q)?;
            let max = req.max_entries.unwrap_or(200);
            if max == 0 || max > 500 {
                return Err(ApiError::BadRequest.into());
            }
            let use_stored = req.credentials.validate()?;
            Ok((req.system.clone(), req.selection.clone(), use_stored))
        },
        |req, target| async move {
            let timeout = resolve_timeout(req.timeout_ms)?;
            let lib_in = req.library.as_deref().unwrap_or("QSYS");
            let q_in = req.queue.as_deref().unwrap_or("QSYSOPR");
            let (lib, raw_q) = validate_msgq_target(lib_in, q_in)?;
            // QSYS2.MESSAGE_QUEUE_INFO expects 'QSYSOPR', not '*SYSOPR'.
            let q = if raw_q == "*SYSOPR" {
                "QSYSOPR".to_owned()
            } else {
                raw_q
            };
            let max_entries = req.max_entries.unwrap_or(200);
            let where_clause = if req.only_inquiry == Some(true) {
                " WHERE MESSAGE_TYPE = 'INQUIRY'"
            } else {
                ""
            };
            let query = format!(
                "SELECT COALESCE(HEX(MESSAGE_KEY), ''), COALESCE(MESSAGE_ID, ''), COALESCE(MESSAGE_TYPE, ''), SEVERITY, COALESCE(MESSAGE_TEXT, ''), COALESCE(MESSAGE_SECOND_LEVEL_TEXT, ''), COALESCE(REPLY_STATUS, ''), COALESCE(FROM_USER, ''), COALESCE(FROM_JOB, ''), COALESCE(CAST(MESSAGE_TIMESTAMP AS VARCHAR(32)), '') \
                 FROM TABLE(QSYS2.MESSAGE_QUEUE_INFO(QUEUE_LIBRARY => '{lib}', QUEUE_NAME => '{q}')){where_clause} \
                 ORDER BY MESSAGE_TIMESTAMP DESC FETCH FIRST {max_entries} ROWS ONLY"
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
            let mut db = Database::open(conn, db_opts, deadline).await?;
            let stmt = db.prepare(sql, StatementKind::Query, deadline).await?;
            let exec_res = match db.start_execute(&stmt, &[]) {
                Ok(op) => op.run(deadline).await.map_err(|e| HostApiError::from(e.failure())),
                Err(err) => Err(HostApiError::from(err)),
            };
            let exec = match exec_res {
                Ok(exec) => exec,
                Err(err) => {
                    let cleanup = fresh_cleanup_deadline(timeout);
                    let _ = db.close_statement(&stmt, cleanup).await;
                    let _ = db.close(cleanup).await;
                    return Err(err);
                }
            };
            let mut items = Vec::new();
            if let Some(result) = exec.current_result() {
                while items.len() < max_entries {
                    let rem = (max_entries - items.len()).min(64) as u32;
                    let Some(batch_size) = NonZeroU32::new(rem) else {
                        break;
                    };
                    let batch_res = match db.start_fetch(result, batch_size) {
                        Ok(pf) => pf.run(deadline).await.map_err(|e| HostApiError::from(e.failure())),
                        Err(err) => Err(HostApiError::from(err)),
                    };
                    let batch = match batch_res {
                        Ok(b) => b,
                        Err(err) => {
                            let cleanup = fresh_cleanup_deadline(timeout);
                            let _ = db.close_result(result, cleanup).await;
                            let _ = db.close_statement(&stmt, cleanup).await;
                            let _ = db.close(cleanup).await;
                            return Err(err);
                        }
                    };
                    for r in 0..batch.row_count() {
                        items.push(MessageEntryView {
                            message_key: cell_to_string(batch.cell(r, 0)),
                            message_id: cell_to_string(batch.cell(r, 1)),
                            message_type: cell_to_string(batch.cell(r, 2)),
                            severity: cell_to_i64(batch.cell(r, 3)),
                            text: cell_to_string(batch.cell(r, 4)),
                            second_level_text: cell_to_string(batch.cell(r, 5)),
                            reply_status: cell_to_string(batch.cell(r, 6)),
                            from_user: cell_to_string(batch.cell(r, 7)),
                            from_job: cell_to_string(batch.cell(r, 8)),
                            timestamp: cell_to_string(batch.cell(r, 9)),
                        });
                    }
                    if batch.state() != FetchState::More || batch.row_count() == 0 {
                        break;
                    }
                }
                let _ = db
                    .close_result(result, fresh_cleanup_deadline(timeout))
                    .await;
            }
            let cleanup = fresh_cleanup_deadline(timeout);
            let _ = db.close_statement(&stmt, cleanup).await;
            let _ = db.close(cleanup).await;
            Ok(MessagesListResponse {
                library: lib,
                queue: q,
                items,
            })
        },
    )
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MessageSendRequest {
    system: Identifier,
    #[serde(default, deserialize_with = "crate::settings::deserialize_object")]
    selection: settings::Selection,
    #[serde(default)]
    ports: Option<PortOverrides>,
    timeout_ms: Option<u64>,
    credentials: HostCredentials,
    #[serde(default)]
    library: Option<String>,
    #[serde(default)]
    queue: Option<String>,
    #[serde(default)]
    to_user: Option<String>,
    #[serde(default)]
    reply_library: Option<String>,
    #[serde(default)]
    reply_queue: Option<String>,
    text: String,
    #[serde(default)]
    inquiry: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MessageReplyRequest {
    system: Identifier,
    #[serde(default, deserialize_with = "crate::settings::deserialize_object")]
    selection: settings::Selection,
    #[serde(default)]
    ports: Option<PortOverrides>,
    timeout_ms: Option<u64>,
    credentials: HostCredentials,
    library: String,
    queue: String,
    message_key_hex: String,
    reply: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MessageClearRequest {
    system: Identifier,
    #[serde(default, deserialize_with = "crate::settings::deserialize_object")]
    selection: settings::Selection,
    #[serde(default)]
    ports: Option<PortOverrides>,
    timeout_ms: Option<u64>,
    credentials: HostCredentials,
    library: String,
    queue: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MessageRemoveRequest {
    system: Identifier,
    #[serde(default, deserialize_with = "crate::settings::deserialize_object")]
    selection: settings::Selection,
    #[serde(default)]
    ports: Option<PortOverrides>,
    timeout_ms: Option<u64>,
    credentials: HostCredentials,
    library: String,
    queue: String,
    message_key_hex: String,
}

async fn run_cl_action(
    target: settings::HostTarget,
    ports: Option<&PortOverrides>,
    credentials: HostCredentials,
    timeout: std::time::Duration,
    cl_cmd: String,
) -> Result<HostActionResponse, HostApiError> {
    let client = build_client(&target, ports, Some(Service::Command), timeout)?;
    let creds = credentials.into_credentials(target.stored_password)?;
    let conn = client.connect(Service::Command, creds, None).await?;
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
}

fn validate_msg_key_hex(hex: &str) -> Result<String, ApiError> {
    let trimmed = hex.trim();
    if trimmed.len() != 8 || !trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(ApiError::BadRequest);
    }
    Ok(trimmed.to_ascii_uppercase())
}

fn validate_tousr(user: &str) -> Result<String, ApiError> {
    let upper = user.trim().to_ascii_uppercase();
    match upper.as_str() {
        "*SYSOPR" | "*ALLACT" | "*REQUESTER" => Ok(upper),
        other => Ok(ObjectName::new(other)
            .map_err(|_| ApiError::BadRequest)?
            .expose()
            .to_owned()),
    }
}

/// Format a validated message queue target for IBM i CL commands.
/// Special values `*SYSOPR` and `*REQUESTER` cannot be qualified with a library in CL.
fn format_cl_msgq(lib: &str, q: &str) -> String {
    if q.eq_ignore_ascii_case("*SYSOPR") {
        "QSYS/QSYSOPR".to_owned()
    } else if q.eq_ignore_ascii_case("*REQUESTER") {
        "*REQUESTER".to_owned()
    } else {
        format!("{lib}/{q}")
    }
}

/// Normalize a validated message queue target for QMHRMVM (20-char qualified name).
fn normalize_remove_msgq(lib: String, q: String) -> Result<(String, String), ApiError> {
    if q.eq_ignore_ascii_case("*SYSOPR") {
        Ok(("QSYS".to_owned(), "QSYSOPR".to_owned()))
    } else if q.eq_ignore_ascii_case("*REQUESTER") {
        Err(ApiError::BadRequest)
    } else {
        Ok((lib, q))
    }
}

fn build_sndmsg_command(req: &MessageSendRequest) -> Result<String, ApiError> {
    if req.text.is_empty() {
        return Err(ApiError::BadRequest);
    }
    let msg = quote_cl_string(&req.text)?;
    let target = match (req.to_user.as_deref(), req.queue.as_deref()) {
        (Some(user), None) => {
            let u = validate_tousr(user)?;
            format!("TOUSR({u})")
        }
        (None, Some(queue)) => {
            let (lib, q) = validate_msgq_target(req.library.as_deref().unwrap_or("*LIBL"), queue)?;
            format!("TOMSGQ({})", format_cl_msgq(&lib, &q))
        }
        _ => return Err(ApiError::BadRequest),
    };
    let msgtype = if req.inquiry { "*INQ" } else { "*INFO" };
    let rpymsgq = match (req.reply_queue.as_deref(), req.reply_library.as_deref()) {
        (Some(rq), rlib) => {
            let (lib, q) = validate_msgq_target(rlib.unwrap_or("*LIBL"), rq)?;
            format!(" RPYMSGQ({})", format_cl_msgq(&lib, &q))
        }
        (None, Some(_)) => return Err(ApiError::BadRequest),
        (None, None) => String::new(),
    };
    Ok(format!("SNDMSG MSG({msg}) {target} MSGTYPE({msgtype}){rpymsgq}"))
}

pub(in crate::application) async fn messages_send(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    request: Request,
) -> Response {
    execute_host_op(
        api,
        access,
        request,
        |req: &MessageSendRequest| {
            let _ = resolve_timeout(req.timeout_ms)?;
            let _ = build_sndmsg_command(req)?;
            let use_stored = req.credentials.validate()?;
            Ok((req.system.clone(), req.selection.clone(), use_stored))
        },
        |req, target| async move {
            let timeout = resolve_timeout(req.timeout_ms)?;
            let cl = build_sndmsg_command(&req)?;
            run_cl_action(target, req.ports.as_ref(), req.credentials, timeout, cl).await
        },
    )
    .await
}

pub(in crate::application) async fn messages_reply(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    request: Request,
) -> Response {
    execute_host_op(
        api,
        access,
        request,
        |req: &MessageReplyRequest| {
            let _ = resolve_timeout(req.timeout_ms)?;
            let _ = validate_msgq_target(&req.library, &req.queue)?;
            let _ = validate_msg_key_hex(&req.message_key_hex)?;
            let _ = quote_cl_string(&req.reply)?;
            let use_stored = req.credentials.validate()?;
            Ok((req.system.clone(), req.selection.clone(), use_stored))
        },
        |req, target| async move {
            let timeout = resolve_timeout(req.timeout_ms)?;
            let (lib, q) = validate_msgq_target(&req.library, &req.queue)?;
            let msgq = format_cl_msgq(&lib, &q);
            let key = validate_msg_key_hex(&req.message_key_hex)?;
            let rpy = quote_cl_string(&req.reply)?;
            let cl = format!("SNDRPY MSGKEY(X'{key}') MSGQ({msgq}) RPY({rpy})");
            run_cl_action(target, req.ports.as_ref(), req.credentials, timeout, cl).await
        },
    )
    .await
}

pub(in crate::application) async fn messages_clear(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    request: Request,
) -> Response {
    execute_host_op(
        api,
        access,
        request,
        |req: &MessageClearRequest| {
            let _ = resolve_timeout(req.timeout_ms)?;
            let _ = validate_msgq_target(&req.library, &req.queue)?;
            let use_stored = req.credentials.validate()?;
            Ok((req.system.clone(), req.selection.clone(), use_stored))
        },
        |req, target| async move {
            let timeout = resolve_timeout(req.timeout_ms)?;
            let (lib, q) = validate_msgq_target(&req.library, &req.queue)?;
            let msgq = format_cl_msgq(&lib, &q);
            let cl = format!("CLRMSGQ MSGQ({msgq})");
            run_cl_action(target, req.ports.as_ref(), req.credentials, timeout, cl).await
        },
    )
    .await
}

pub(in crate::application) async fn messages_remove(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    request: Request,
) -> Response {
    execute_host_op(
        api,
        access,
        request,
        |req: &MessageRemoveRequest| {
            let _ = resolve_timeout(req.timeout_ms)?;
            let (lib, q) = validate_msgq_target(&req.library, &req.queue)?;
            let _ = normalize_remove_msgq(lib, q)?;
            let _ = validate_msg_key_hex(&req.message_key_hex)?;
            let use_stored = req.credentials.validate()?;
            Ok((req.system.clone(), req.selection.clone(), use_stored))
        },
        |req, target| async move {
            let timeout = resolve_timeout(req.timeout_ms)?;
            let (lib, q) = validate_msgq_target(&req.library, &req.queue)?;
            let (lib, q) = normalize_remove_msgq(lib, q)?;
            let key = validate_msg_key_hex(&req.message_key_hex)?;
            let qual = format!("{:<10}{:<10}", q, lib);
            let cl = format!("CALL PGM(QSYS/QMHRMVM) PARM('{qual}' X'{key}' '*BYKEY' X'00000000')");
            run_cl_action(target, req.ports.as_ref(), req.credentials, timeout, cl).await
        },
    )
    .await
}

// ---------------------------------------------------------------------------
// 25. POST /api/host/upload (Bounded CSV/TSV or JSON batch INSERT into IBM i table)
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SqlUploadRequest {
    system: Identifier,
    #[serde(default, deserialize_with = "crate::settings::deserialize_object")]
    selection: settings::Selection,
    #[serde(default)]
    ports: Option<PortOverrides>,
    timeout_ms: Option<u64>,
    credentials: HostCredentials,
    library: String,
    table: String,
    #[serde(default)]
    csv: Option<String>,
    #[serde(default)]
    delimiter: Option<char>,
    #[serde(default)]
    header: Option<Vec<String>>,
    #[serde(default)]
    rows: Option<Vec<Vec<String>>>,
    #[serde(default)]
    empty_as_null: Option<bool>,
}

#[derive(Serialize)]
struct SqlUploadUncertainRange {
    start: usize,
    end: usize,
}

#[derive(Serialize)]
struct SqlUploadErrorDetail {
    code: &'static str,
    message: &'static str,
    kind: &'static str,
    phase: &'static str,
    delivery: &'static str,
}

#[derive(Serialize)]
struct SqlUploadResponse {
    committed_rows: usize,
    columns: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    uncertain_range: Option<SqlUploadUncertainRange>,
    #[serde(skip_serializing_if = "Option::is_none")]
    statement_closed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<SqlUploadErrorDetail>,
}

fn validate_sql_ident(name: &str) -> Result<String, ApiError> {
    let trimmed = name.trim().to_ascii_uppercase();
    if trimmed.is_empty()
        || trimmed.len() > 128
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'$' || b == b'#' || b == b'@')
    {
        return Err(ApiError::BadRequest);
    }
    Ok(trimmed)
}

fn resolve_upload_table(
    req: &SqlUploadRequest,
) -> Result<(Vec<String>, Vec<Vec<String>>), ApiError> {
    let limits = ImportLimits::default();
    let (raw_headers, rows) = match (req.csv.as_deref(), req.header.as_ref(), req.rows.as_ref()) {
        (Some(csv), None, None) => {
            let delim = req.delimiter.unwrap_or(',');
            let parsed =
                parse_delimited_import(csv, delim, limits).map_err(|_| ApiError::BadRequest)?;
            (parsed.headers, parsed.rows)
        }
        (None, Some(header), Some(rows)) => {
            if header.is_empty() || header.len() > limits.max_columns || rows.len() > limits.max_rows
            {
                return Err(ApiError::BadRequest);
            }
            for row in rows {
                if row.len() != header.len() {
                    return Err(ApiError::BadRequest);
                }
                if row.iter().any(|cell| cell.len() > limits.max_cell_bytes) {
                    return Err(ApiError::BadRequest);
                }
            }
            (header.clone(), rows.clone())
        }
        _ => return Err(ApiError::BadRequest),
    };
    if raw_headers.is_empty() {
        return Err(ApiError::BadRequest);
    }
    let mut cols = Vec::with_capacity(raw_headers.len());
    for h in &raw_headers {
        cols.push(validate_sql_ident(h)?);
    }
    Ok((cols, rows))
}

pub(in crate::application) async fn sql_upload(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    request: Request,
) -> Response {
    execute_host_op(
        api,
        access,
        request,
        |req: &SqlUploadRequest| {
            let _ = resolve_timeout(req.timeout_ms)?;
            let _ = validate_sql_ident(&req.library)?;
            let _ = validate_sql_ident(&req.table)?;
            let _ = resolve_upload_table(req)?;
            let use_stored = req.credentials.validate()?;
            Ok((req.system.clone(), req.selection.clone(), use_stored))
        },
        |req, target| async move {
            let timeout = resolve_timeout(req.timeout_ms)?;
            let lib = validate_sql_ident(&req.library)?;
            let table = validate_sql_ident(&req.table)?;
            let empty_as_null = req.empty_as_null.unwrap_or(true);
            let (cols, parsed_rows) = resolve_upload_table(&req)?;
            let placeholders = vec!["?"; cols.len()].join(", ");
            let insert_str = format!(
                "INSERT INTO {lib}.{table} ({}) VALUES ({placeholders})",
                cols.join(", ")
            );
            let insert_sql = make_sql_text(&insert_str)?;

            let limits = DatabaseLimits::default();
            let ledger = RetainedLedger::new(&limits);
            let mut session = WorkBudget::new(limits);
            let mut exec_budget = session.execution();
            let mut work = exec_budget
                .operation(&mut session)
                .map_err(|_| ApiError::Unavailable)?;
            let mut sql_rows = Vec::with_capacity(parsed_rows.len());
            for row in parsed_rows {
                let mut vals = Vec::with_capacity(row.len());
                for cell in row {
                    if empty_as_null && cell.is_empty() {
                        vals.push(
                            SqlValue::null(&ledger, &mut work).map_err(|_| ApiError::BadRequest)?,
                        );
                    } else {
                        vals.push(
                            SqlValue::text(cell, &ledger, &mut work)
                                .map_err(|_| ApiError::BadRequest)?,
                        );
                    }
                }
                sql_rows.push(vals);
            }
            drop(work);
            drop(exec_budget);

            let client =
                build_client(&target, req.ports.as_ref(), Some(Service::Database), timeout)?;
            let credentials = req.credentials.into_credentials(target.stored_password)?;
            let conn = client.connect(Service::Database, credentials, None).await?;
            let db_opts =
                DatabaseOptions::new(MAX_SQL_CCSID, DatabaseLimits::default(), CommitmentControl::None)
                    .map_err(|_| ApiError::BadRequest)?;
            let deadline = Deadline::after(timeout).map_err(|_| ApiError::BadRequest)?;
            let cleanup_deadline = Deadline::after(timeout.saturating_add(
                timeout.clamp(
                    std::time::Duration::from_millis(1),
                    std::time::Duration::from_secs(5),
                ),
            ))
            .map_err(|_| ApiError::BadRequest)?;
            let mut db = Database::open(conn, db_opts, deadline).await?;
            let report =
                execute_batch_insert(&mut db, insert_sql, &sql_rows, deadline, cleanup_deadline)
                    .await;
            let _ = db.close(fresh_cleanup_deadline(timeout)).await;
            match report {
                Ok(r) => Ok(SqlUploadResponse {
                    committed_rows: r.committed_rows,
                    columns: cols,
                    uncertain_range: None,
                    statement_closed: Some(r.statement_closed),
                    error: None,
                }),
                Err(err) => {
                    // Preserve partial non-rollbackable write progress (`committed_rows` and
                    // `uncertain_range`) alongside the structured error so callers never lose
                    // visibility into committed rows.
                    let mapped = HostApiError::from(&err.failure);
                    let error_detail = match mapped {
                        HostApiError::Host {
                            code,
                            message,
                            kind,
                            phase,
                            delivery,
                            ..
                        } => SqlUploadErrorDetail {
                            code,
                            message,
                            kind,
                            phase,
                            delivery,
                        },
                        _ => SqlUploadErrorDetail {
                            code: "HOST_ERROR",
                            message: "一括挿入の途中でエラーが発生しました",
                            kind: "batch_insert_failed",
                            phase: "execute",
                            delivery: "possibly_sent",
                        },
                    };
                    let uncertain_range = err.report.uncertain_range.map(|r| {
                        SqlUploadUncertainRange {
                            start: *r.start(),
                            end: *r.end(),
                        }
                    });
                    Ok(SqlUploadResponse {
                        committed_rows: err.report.committed_rows,
                        columns: cols,
                        uncertain_range,
                        statement_closed: Some(err.report.statement_closed),
                        error: Some(error_detail),
                    })
                }
            }
        },
    )
    .await
}

// ---------------------------------------------------------------------------
// 26. POST /api/host/command/template & POST /api/host/command/run (QCDRCMDD)
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CommandTemplateRequest {
    system: Identifier,
    #[serde(default, deserialize_with = "crate::settings::deserialize_object")]
    selection: settings::Selection,
    #[serde(default)]
    ports: Option<PortOverrides>,
    timeout_ms: Option<u64>,
    credentials: HostCredentials,
    command: String,
    #[serde(default)]
    library: Option<String>,
}

#[derive(Serialize)]
struct CommandParamView {
    keyword: String,
    value_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    prompt: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    length: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    position: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    min: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    default_value: Option<String>,
    pub restricted: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    choices: Vec<String>,
}

#[derive(Serialize)]
struct CommandTemplateResponse {
    command: String,
    library: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    prompt: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_positional: Option<u32>,
    parameters: Vec<CommandParamView>,
}

fn collect_definition_choices(node: &DefinitionNode<'_>, out: &mut Vec<String>) {
    for child in node.children() {
        match child.kind() {
            DefElementKind::Value => {
                if let Some(val) = child.expose_value() {
                    let s = val.to_owned();
                    if !out.contains(&s) {
                        out.push(s);
                    }
                }
            }
            DefElementKind::SpecialValues
            | DefElementKind::SingleValues
            | DefElementKind::Values
            | DefElementKind::ChoiceProgramValues => {
                collect_definition_choices(&child, out);
            }
            _ => {}
        }
    }
}

fn parse_command_name(library: Option<&str>, command: &str) -> Result<CommandName, HostApiError> {
    let lib = match library.map(|s| s.to_ascii_uppercase()).as_deref() {
        None | Some("*LIBL") => Library::LibraryList,
        Some("*CURLIB") => Library::Current,
        Some(other) => Library::Name(ObjectName::new(other).map_err(|_| ApiError::BadRequest)?),
    };
    let cmd = ObjectName::new(&command.to_ascii_uppercase()).map_err(|_| ApiError::BadRequest)?;
    Ok(CommandName::new(QualifiedObject::new(lib, cmd)))
}

pub(in crate::application) async fn command_template(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    request: Request,
) -> Response {
    execute_host_op(
        api,
        access,
        request,
        |req: &CommandTemplateRequest| {
            let _ = resolve_timeout(req.timeout_ms)?;
            let _ = parse_command_name(req.library.as_deref(), &req.command)?;
            let use_stored = req.credentials.validate()?;
            Ok((req.system.clone(), req.selection.clone(), use_stored))
        },
        |req, target| async move {
            let timeout = resolve_timeout(req.timeout_ms)?;
            let cmd_name = parse_command_name(req.library.as_deref(), &req.command)?;
            let client =
                build_client(&target, req.ports.as_ref(), Some(Service::Command), timeout)?;
            let credentials = req.credentials.into_credentials(target.stored_password)?;
            let conn = client.connect(Service::Command, credentials, None).await?;
            let options = CommandOptions::default()
                .with_timeout(timeout)
                .map_err(|_| ApiError::BadRequest)?;
            let mut cmd = CommandClient::open(conn, options).await?;
            let reply = cmd.retrieve_definition(cmd_name).await?;
            let def = match reply.snapshot() {
                Ok(Some(def)) => def.clone(),
                _ => {
                    let _ = cmd.close().await;
                    return Err(ApiError::Unavailable.into());
                }
            };
            let cmd_node = def.command();
            let prompt = cmd_node
                .xml()
                .attribute("Prompt")
                .map(|a| a.expose_value().to_owned());
            let max_positional = cmd_node
                .xml()
                .attribute("MaxPos")
                .and_then(|a| a.expose_value().parse::<u32>().ok());
            let parameters = def
                .parameters()
                .enumerate()
                .filter_map(|(idx, p)| {
                    let kw = p.expose_keyword()?.to_owned();
                    let value_type = p
                        .value_type()
                        .map(|t| format!("{t:?}").to_ascii_lowercase())
                        .unwrap_or_else(|| "char".to_owned());
                    let default_value = p
                        .xml()
                        .attribute("Dft")
                        .map(|a| a.expose_value().to_owned());
                    let param_prompt = p
                        .xml()
                        .attribute("Prompt")
                        .map(|a| a.expose_value().to_owned());
                    let length = p.length().map(|l| l.units);
                    let position = p
                        .xml()
                        .attribute("PosNbr")
                        .and_then(|a| a.expose_value().parse::<u32>().ok())
                        .or_else(|| u32::try_from(idx + 1).ok());
                    let mut choices = Vec::new();
                    collect_definition_choices(&p, &mut choices);
                    Some(CommandParamView {
                        keyword: kw,
                        value_type,
                        prompt: param_prompt,
                        length,
                        position,
                        min: p.minimum(),
                        max: p.maximum(),
                        default_value,
                        restricted: p.restricted().unwrap_or(false),
                        choices,
                    })
                })
                .collect();
            let response = CommandTemplateResponse {
                command: def.expose_command_name().to_owned(),
                library: def.expose_command_library().to_owned(),
                prompt,
                max_positional,
                parameters,
            };
            let _ = cmd.close().await;
            Ok(response)
        },
    )
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CommandRunRequest {
    system: Identifier,
    #[serde(default, deserialize_with = "crate::settings::deserialize_object")]
    selection: settings::Selection,
    #[serde(default)]
    ports: Option<PortOverrides>,
    timeout_ms: Option<u64>,
    credentials: HostCredentials,
    command: String,
    #[serde(default)]
    library: Option<String>,
    #[serde(default)]
    arguments: Vec<CommandRunArg>,
    #[serde(default)]
    message_option: Option<MsgOpt>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CommandRunArg {
    keyword: String,
    value: CommandArgValue,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum CommandArgValue {
    Typed(TypedClValue),
    Raw(JsonValue),
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum TypedClValue {
    Text { value: String },
    Name { value: String },
    Special { value: String },
    Integer { value: i64 },
    Decimal { value: String },
    Qualified { values: Vec<CommandArgValue> },
    List { values: Vec<CommandArgValue> },
    Elements { values: Vec<CommandArgValue> },
}

#[derive(Serialize)]
struct CommandRunResponse {
    return_code: u16,
    disposition: &'static str,
    messages: Vec<CommandMessageView>,
}

fn build_cl_value(val: &CommandArgValue, budget: &mut Budget) -> Result<ClValue, ApiError> {
    match val {
        CommandArgValue::Typed(typed) => match typed {
            TypedClValue::Text { value } => {
                ClValue::text(value.clone(), budget).map_err(|_| ApiError::BadRequest)
            }
            TypedClValue::Name { value } => {
                ClValue::name(value.clone(), budget).map_err(|_| ApiError::BadRequest)
            }
            TypedClValue::Special { value } => {
                ClValue::special(value.clone(), budget).map_err(|_| ApiError::BadRequest)
            }
            TypedClValue::Integer { value } => {
                ClValue::integer(*value, budget).map_err(|_| ApiError::BadRequest)
            }
            TypedClValue::Decimal { value } => {
                let dec = Decimal::parse(value.clone()).map_err(|_| ApiError::BadRequest)?;
                ClValue::decimal(dec, budget).map_err(|_| ApiError::BadRequest)
            }
            TypedClValue::Qualified { values } => {
                let items = values
                    .iter()
                    .map(|v| build_cl_value(v, budget))
                    .collect::<Result<Vec<_>, _>>()?;
                ClValue::qualified(items, budget).map_err(|_| ApiError::BadRequest)
            }
            TypedClValue::List { values } => {
                let items = values
                    .iter()
                    .map(|v| build_cl_value(v, budget))
                    .collect::<Result<Vec<_>, _>>()?;
                ClValue::list(items, budget).map_err(|_| ApiError::BadRequest)
            }
            TypedClValue::Elements { values } => {
                let items = values
                    .iter()
                    .map(|v| build_cl_value(v, budget))
                    .collect::<Result<Vec<_>, _>>()?;
                ClValue::elements(items, budget).map_err(|_| ApiError::BadRequest)
            }
        },
        CommandArgValue::Raw(raw) => match raw {
            JsonValue::String(s) => {
                if s.starts_with('*') {
                    ClValue::special(s.clone(), budget)
                        .or_else(|_| ClValue::text(s.clone(), budget))
                        .map_err(|_| ApiError::BadRequest)
                } else {
                    ClValue::text(s.clone(), budget).map_err(|_| ApiError::BadRequest)
                }
            }
            JsonValue::Number(n) => {
                if let Some(i) = n.as_i64() {
                    ClValue::integer(i, budget).map_err(|_| ApiError::BadRequest)
                } else {
                    let dec = Decimal::parse(n.to_string()).map_err(|_| ApiError::BadRequest)?;
                    ClValue::decimal(dec, budget).map_err(|_| ApiError::BadRequest)
                }
            }
            JsonValue::Array(arr) => {
                let items = arr
                    .iter()
                    .map(|v| build_cl_value(&CommandArgValue::Raw(v.clone()), budget))
                    .collect::<Result<Vec<_>, _>>()?;
                ClValue::list(items, budget).map_err(|_| ApiError::BadRequest)
            }
            _ => Err(ApiError::BadRequest),
        },
    }
}

fn build_qualified_component(part: &str, budget: &mut Budget) -> Result<ClValue, ApiError> {
    let trimmed = part.trim();
    if trimmed.is_empty() {
        return Err(ApiError::BadRequest);
    }
    if trimmed.starts_with('*') {
        ClValue::special(trimmed.to_ascii_uppercase(), budget).map_err(|_| ApiError::BadRequest)
    } else {
        ClValue::name(trimmed.to_ascii_uppercase(), budget).map_err(|_| ApiError::BadRequest)
    }
}

fn build_cl_value_for_type(
    val: &CommandArgValue,
    value_type: Option<DefValueType>,
    budget: &mut Budget,
) -> Result<ClValue, ApiError> {
    let CommandArgValue::Raw(raw) = val else {
        return build_cl_value(val, budget);
    };
    match raw {
        JsonValue::Array(arr) => {
            let items = arr
                .iter()
                .map(|v| build_cl_value_for_type(&CommandArgValue::Raw(v.clone()), value_type, budget))
                .collect::<Result<Vec<_>, _>>()?;
            ClValue::list(items, budget).map_err(|_| ApiError::BadRequest)
        }
        JsonValue::String(s) => match value_type {
            Some(DefValueType::Name) => {
                let trimmed = s.trim();
                if trimmed.starts_with('*') {
                    ClValue::special(trimmed.to_ascii_uppercase(), budget)
                        .map_err(|_| ApiError::BadRequest)
                } else {
                    ClValue::name(trimmed.to_ascii_uppercase(), budget)
                        .map_err(|_| ApiError::BadRequest)
                }
            }
            Some(DefValueType::Integer2 | DefValueType::Integer4) => {
                let trimmed = s.trim();
                if trimmed.starts_with('*') {
                    ClValue::special(trimmed.to_ascii_uppercase(), budget)
                        .map_err(|_| ApiError::BadRequest)
                } else {
                    let parsed = trimmed.parse::<i64>().map_err(|_| ApiError::BadRequest)?;
                    ClValue::integer(parsed, budget).map_err(|_| ApiError::BadRequest)
                }
            }
            Some(DefValueType::Decimal) => {
                let trimmed = s.trim();
                if trimmed.starts_with('*') {
                    ClValue::special(trimmed.to_ascii_uppercase(), budget)
                        .map_err(|_| ApiError::BadRequest)
                } else {
                    let dec =
                        Decimal::parse(trimmed.to_owned()).map_err(|_| ApiError::BadRequest)?;
                    ClValue::decimal(dec, budget).map_err(|_| ApiError::BadRequest)
                }
            }
            Some(DefValueType::Qualified) => {
                let trimmed = s.trim();
                if let Some((lib, obj)) = trimmed.split_once('/') {
                    if obj.contains('/') {
                        return Err(ApiError::BadRequest);
                    }
                    let items = vec![
                        build_qualified_component(lib, budget)?,
                        build_qualified_component(obj, budget)?,
                    ];
                    ClValue::qualified(items, budget).map_err(|_| ApiError::BadRequest)
                } else if trimmed.starts_with('*') {
                    ClValue::special(trimmed.to_ascii_uppercase(), budget)
                        .map_err(|_| ApiError::BadRequest)
                } else {
                    let item = build_qualified_component(trimmed, budget)?;
                    ClValue::qualified(vec![item], budget).map_err(|_| ApiError::BadRequest)
                }
            }
            Some(DefValueType::Character | DefValueType::Date | DefValueType::PathName) | _ => {
                if s.starts_with('*') {
                    ClValue::special(s.to_ascii_uppercase(), budget)
                        .or_else(|_| ClValue::text(s.clone(), budget))
                        .map_err(|_| ApiError::BadRequest)
                } else {
                    ClValue::text(s.clone(), budget).map_err(|_| ApiError::BadRequest)
                }
            }
        },
        JsonValue::Number(n) => match value_type {
            Some(DefValueType::Decimal) => {
                let dec = Decimal::parse(n.to_string()).map_err(|_| ApiError::BadRequest)?;
                ClValue::decimal(dec, budget).map_err(|_| ApiError::BadRequest)
            }
            Some(DefValueType::Integer2 | DefValueType::Integer4) => {
                let i = n.as_i64().ok_or(ApiError::BadRequest)?;
                ClValue::integer(i, budget).map_err(|_| ApiError::BadRequest)
            }
            Some(DefValueType::Character | DefValueType::Date | DefValueType::PathName) => {
                ClValue::text(n.to_string(), budget).map_err(|_| ApiError::BadRequest)
            }
            _ => {
                if let Some(i) = n.as_i64() {
                    ClValue::integer(i, budget).map_err(|_| ApiError::BadRequest)
                } else {
                    let dec = Decimal::parse(n.to_string()).map_err(|_| ApiError::BadRequest)?;
                    ClValue::decimal(dec, budget).map_err(|_| ApiError::BadRequest)
                }
            }
        },
        _ => Err(ApiError::BadRequest),
    }
}

fn build_cl_arguments_with_definition(
    args: &[CommandRunArg],
    def: &CommandDefinition,
) -> Result<Vec<ClArgument>, HostApiError> {
    let mut budget = Budget::new(ProgramLimits::default());
    let mut out = Vec::with_capacity(args.len());
    for arg in args {
        let keyword = arg.keyword.to_ascii_uppercase();
        let value_type = def
            .parameters()
            .find(|p| {
                p.expose_keyword()
                    .is_some_and(|k| k.eq_ignore_ascii_case(&keyword))
            })
            .and_then(|p| p.value_type());
        let val = build_cl_value_for_type(&arg.value, value_type, &mut budget)?;
        let cl_arg = ClArgument::new(keyword, val, &mut budget).map_err(|_| ApiError::BadRequest)?;
        out.push(cl_arg);
    }
    Ok(out)
}

fn build_cl_arguments(args: &[CommandRunArg]) -> Result<Vec<ClArgument>, HostApiError> {
    let mut budget = Budget::new(ProgramLimits::default());
    let mut out = Vec::with_capacity(args.len());
    for arg in args {
        let val = build_cl_value(&arg.value, &mut budget)?;
        let cl_arg = ClArgument::new(arg.keyword.to_ascii_uppercase(), val, &mut budget)
            .map_err(|_| ApiError::BadRequest)?;
        out.push(cl_arg);
    }
    Ok(out)
}

pub(in crate::application) async fn command_run(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    request: Request,
) -> Response {
    execute_host_op(
        api,
        access,
        request,
        |req: &CommandRunRequest| {
            let _ = resolve_timeout(req.timeout_ms)?;
            let _ = parse_command_name(req.library.as_deref(), &req.command)?;
            let _ = build_cl_arguments(&req.arguments)?;
            let use_stored = req.credentials.validate()?;
            Ok((req.system.clone(), req.selection.clone(), use_stored))
        },
        |req, target| async move {
            let timeout = resolve_timeout(req.timeout_ms)?;
            let def_cmd_name = parse_command_name(req.library.as_deref(), &req.command)?;
            let run_cmd_name = parse_command_name(req.library.as_deref(), &req.command)?;
            let client =
                build_client(&target, req.ports.as_ref(), Some(Service::Command), timeout)?;
            let credentials = req.credentials.into_credentials(target.stored_password)?;
            let conn = client.connect(Service::Command, credentials, None).await?;
            let options = CommandOptions::default()
                .with_timeout(timeout)
                .map_err(|_| ApiError::BadRequest)?;
            let mut cmd = CommandClient::open(conn, options).await?;
            let def_reply = cmd.retrieve_definition(def_cmd_name).await?;
            let def = match def_reply.snapshot() {
                Ok(Some(def)) => def.clone(),
                _ => {
                    let _ = cmd.close().await;
                    return Err(ApiError::Unavailable.into());
                }
            };
            let cl_args = match build_cl_arguments_with_definition(&req.arguments, &def) {
                Ok(args) => args,
                Err(err) => {
                    let _ = cmd.close().await;
                    return Err(err);
                }
            };
            let reply = cmd
                .run_defined_with_policy(
                    run_cmd_name,
                    cl_args,
                    into_message_option(req.message_option),
                    DefinitionPolicy::ReuseSnapshot,
                )
                .await?;
            let disposition = match reply.disposition() {
                ReplyDisposition::Ready => "ready",
                ReplyDisposition::Closed => "closed",
            };
            if matches!(reply.build_result(), Some(Err(_))) {
                let _ = cmd.close().await;
                return Err(ApiError::BadRequest.into());
            }
            let Some(exec) = reply.execution() else {
                let _ = cmd.close().await;
                return Err(ApiError::Unavailable.into());
            };
            let return_code = exec.reply().return_code();
            let messages = collect_messages(exec.reply());
            let _ = cmd.close().await;
            Ok(CommandRunResponse {
                return_code,
                disposition,
                messages,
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
            object_library: None,
            object_name: None,
            object_type: None,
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

    #[test]
    fn build_zip_archive_emits_valid_pk_headers_and_eocd() {
        let zip = build_zip_archive(&[
            ("hello.txt".to_owned(), b"Hello IBM i".to_vec()),
            ("sub/data.bin".to_owned(), vec![1, 2, 3, 4]),
        ]);
        assert!(zip.starts_with(b"PK\x03\x04"));
        assert!(zip.windows(4).any(|w| w == b"PK\x01\x02"));
        assert!(zip.windows(4).any(|w| w == b"PK\x05\x06"));
        assert_eq!(crc32_ieee(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn delete_object_action_validates_objtype_and_rejects_injection() {
        let req = HostActionRequest {
            system: serde_json::from_str("\"sys1\"").unwrap(),
            selection: settings::Selection::default(),
            ports: None,
            timeout_ms: None,
            credentials: serde_json::from_str(r#"{"user":"USER1","use_stored_credential":true}"#)
                .unwrap(),
            action: HostActionKind::DeleteObject,
            job_name: String::new(),
            job_user: String::new(),
            job_number: String::new(),
            spool_name: None,
            spool_number: None,
            end_option: None,
            object_library: Some("mylib".into()),
            object_name: Some("testfile".into()),
            object_type: Some("*file".into()),
        };
        assert_eq!(
            build_action_command(&req).ok().as_deref(),
            Some("DLTOBJ OBJ(MYLIB/TESTFILE) OBJTYPE(*FILE)")
        );
        // Both "*PGM" and "PGM" (with or without leading '*') must be accepted.
        let with_star = HostActionRequest {
            object_type: Some("*PGM".into()),
            ..req
        };
        assert_eq!(
            build_action_command(&with_star).ok().as_deref(),
            Some("DLTOBJ OBJ(MYLIB/TESTFILE) OBJTYPE(*PGM)")
        );
        let without_star = HostActionRequest {
            object_type: Some("PGM".into()),
            ..with_star
        };
        assert_eq!(
            build_action_command(&without_star).ok().as_deref(),
            Some("DLTOBJ OBJ(MYLIB/TESTFILE) OBJTYPE(*PGM)")
        );
        let bad = HostActionRequest {
            object_type: Some("*FILE) PWRDWNSYS".into()),
            ..without_star
        };
        assert!(build_action_command(&bad).is_err());
        let bad_no_star = HostActionRequest {
            object_type: Some("PGM) PWRDWNSYS".into()),
            ..bad
        };
        assert!(build_action_command(&bad_no_star).is_err());
    }

    #[test]
    fn quote_cl_string_escapes_single_quotes_and_rejects_controls() {
        assert_eq!(quote_cl_string("it's ok").ok().as_deref(), Some("'it''s ok'"));
        assert!(quote_cl_string("bad\nline").is_err());
    }

    #[test]
    fn dbmon_record_labels_match_ibmi_qqrid() {
        assert_eq!(dbmon_record_label(3002), "Index Created");
        assert_eq!(dbmon_record_label(3006), "Access Plan Rebuilt");
        assert_eq!(dbmon_record_label(3007), "Optimizer Timed Out");
        assert_eq!(dbmon_record_label(3008), "Subquery Processing");
        assert_eq!(dbmon_record_label(3015), "Statistics Information");
        assert_eq!(dbmon_record_label(3018), "Monitor Header");
        assert_eq!(dbmon_record_label(3019), "Rows Retrieved");
        assert_eq!(dbmon_record_label(3020), "Index Advised");
        assert_eq!(dbmon_record_label(3021), "Bitmap Created");
        assert_eq!(dbmon_record_label(3023), "Temp Hash Table Created");
        assert_eq!(dbmon_record_label(3025), "Distinct Processing");
        assert_eq!(dbmon_record_label(3026), "Set Operation");
        assert_eq!(dbmon_record_label(3028), "Grouping");
    }

    #[test]
    fn summarize_dbmon_records_filters_statement_id_zero_header_only_groups() {
        let make_rec = |record_id: i32, statement_id: &str, sql_text: &str| DbmonRecord {
            record_id,
            statement_id: statement_id.into(),
            sql_text: sql_text.into(),
            table_name: String::new(),
            table_library: String::new(),
            estimated_rows: None,
            base_table_name: String::new(),
            base_table_library: String::new(),
            query_table_name: String::new(),
            query_table_library: String::new(),
            index_name: String::new(),
            index_library: String::new(),
            total_rows: None,
            estimated_time_ms: None,
            estimated_processing_time: None,
            index_advised: String::new(),
            index_advised_columns: String::new(),
            reason_code: String::new(),
            join_position: None,
            operation: String::new(),
            index_used: String::new(),
            estimated_cost: None,
        };
        let records = vec![
            make_rec(3018, "0", ""),
            make_rec(1000, "0", ""),
            make_rec(3000, "42", "SELECT 1 FROM SYSIBM.SYSDUMMY1"),
        ];
        let (summaries, details) = summarize_dbmon_records(&records);
        assert_eq!(summaries.len(), 1);
        assert_eq!(summaries[0].statement_id, "42");
        assert_eq!(details.len(), 1);
        assert_eq!(details[0].statement_id, "42");
    }

    #[test]
    fn dtaq_clear_key_text_encodes_ebcdic_and_rejects_both_keys() {
        let req: DtaqClearRequest = serde_json::from_value(serde_json::json!({
            "system": "sys1",
            "credentials": { "user": "USER1", "use_stored_credential": true },
            "library": "QGPL",
            "name": "MYDTAQ",
            "ccsid": 37,
            "key_text": "ABC"
        }))
        .unwrap();
        let key = resolve_dtaq_clear_key(&req).ok().flatten().unwrap();
        assert_eq!(key.expose(), &[0xC1, 0xC2, 0xC3]);

        let both: DtaqClearRequest = serde_json::from_value(serde_json::json!({
            "system": "sys1",
            "credentials": { "user": "USER1", "use_stored_credential": true },
            "library": "QGPL",
            "name": "MYDTAQ",
            "key_base64": "wULC",
            "key_text": "ABC"
        }))
        .unwrap();
        assert!(resolve_dtaq_clear_key(&both).is_err());
    }

    #[test]
    fn build_cl_value_for_type_coerces_raw_arguments() {
        let mut budget = Budget::new(ProgramLimits::default());
        assert!(build_cl_value_for_type(
            &CommandArgValue::Raw(JsonValue::String("qsys".into())),
            Some(DefValueType::Name),
            &mut budget,
        )
        .is_ok());
        assert!(build_cl_value_for_type(
            &CommandArgValue::Raw(JsonValue::String("42".into())),
            Some(DefValueType::Integer4),
            &mut budget,
        )
        .is_ok());
        assert!(build_cl_value_for_type(
            &CommandArgValue::Raw(JsonValue::String("12.34".into())),
            Some(DefValueType::Decimal),
            &mut budget,
        )
        .is_ok());
        assert!(build_cl_value_for_type(
            &CommandArgValue::Raw(JsonValue::String("*libl/myfile".into())),
            Some(DefValueType::Qualified),
            &mut budget,
        )
        .is_ok());
        assert!(build_cl_value_for_type(
            &CommandArgValue::Raw(JsonValue::String("myfile".into())),
            Some(DefValueType::Qualified),
            &mut budget,
        )
        .is_ok());
        assert!(build_cl_value_for_type(
            &CommandArgValue::Raw(JsonValue::String("not-an-int".into())),
            Some(DefValueType::Integer2),
            &mut budget,
        )
        .is_err());
    }

    #[test]
    fn format_cl_msgq_and_sndmsg_normalize_sysopr_and_requester() {
        assert_eq!(format_cl_msgq("*LIBL", "*SYSOPR"), "QSYS/QSYSOPR");
        assert_eq!(format_cl_msgq("QSYS", "*sysopr"), "QSYS/QSYSOPR");
        assert_eq!(format_cl_msgq("*LIBL", "*REQUESTER"), "*REQUESTER");
        assert_eq!(format_cl_msgq("QGPL", "*requester"), "*REQUESTER");
        assert_eq!(format_cl_msgq("QGPL", "MYMSGQ"), "QGPL/MYMSGQ");

        assert_eq!(
            normalize_remove_msgq("*LIBL".into(), "*SYSOPR".into()).ok(),
            Some(("QSYS".into(), "QSYSOPR".into()))
        );
        assert!(matches!(
            normalize_remove_msgq("*LIBL".into(), "*REQUESTER".into()),
            Err(ApiError::BadRequest)
        ));
        assert_eq!(
            normalize_remove_msgq("QGPL".into(), "MYMSGQ".into()).ok(),
            Some(("QGPL".into(), "MYMSGQ".into()))
        );

        let sysopr_req: MessageSendRequest = serde_json::from_value(serde_json::json!({
            "system": "sys1",
            "credentials": { "user": "USER1", "use_stored_credential": true },
            "text": "hello",
            "queue": "*sysopr",
            "reply_queue": "*requester",
            "inquiry": true
        }))
        .unwrap();
        assert_eq!(
            build_sndmsg_command(&sysopr_req).ok().as_deref(),
            Some("SNDMSG MSG('hello') TOMSGQ(QSYS/QSYSOPR) MSGTYPE(*INQ) RPYMSGQ(*REQUESTER)")
        );

        let requester_req: MessageSendRequest = serde_json::from_value(serde_json::json!({
            "system": "sys1",
            "credentials": { "user": "USER1", "use_stored_credential": true },
            "text": "ping",
            "library": "QGPL",
            "queue": "*REQUESTER"
        }))
        .unwrap();
        assert_eq!(
            build_sndmsg_command(&requester_req).ok().as_deref(),
            Some("SNDMSG MSG('ping') TOMSGQ(*REQUESTER) MSGTYPE(*INFO)")
        );
    }
}
