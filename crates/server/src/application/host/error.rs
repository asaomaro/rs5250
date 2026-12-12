//! Fixed safe hostserver error classification for `/api/host/*`; never leaks secrets or raw frames.
use super::super::ApiError;
use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Serialize;
use ts5250_hostserver::client::{
    ClientError, ClientErrorKind, DataQueueFailure, DataQueueFailureKind, DataQueueStage, Delivery,
    IfsFailure, IfsFailureKind, IfsStage, ListFailure, ListFailureKind, OpenError, OperationError,
    Phase, PrintFailure, PrintFailureKind, PrintStage,
    database::{DatabaseFailure, DatabaseFailureCause, DatabaseStage},
};
use ts5250_hostserver::database::error::DatabaseErrorKind;

/// Structured safe error body for hostserver operations.
#[derive(Serialize)]
struct HostErrorBody {
    error: HostErrorDetail,
}

#[derive(Serialize)]
struct HostErrorDetail {
    code: &'static str,
    message: &'static str,
    kind: &'static str,
    phase: &'static str,
    delivery: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    host_return_code: Option<u32>,
}

/// Safe error domain for `/api/host/*` handlers.
pub(super) enum HostApiError {
    Api(ApiError),
    Cancelled,
    Host {
        status: StatusCode,
        code: &'static str,
        message: &'static str,
        kind: &'static str,
        phase: &'static str,
        delivery: &'static str,
        host_return_code: Option<u32>,
    },
}

impl From<ApiError> for HostApiError {
    fn from(error: ApiError) -> Self {
        Self::Api(error)
    }
}

impl From<ClientError> for HostApiError {
    fn from(error: ClientError) -> Self {
        let (status, code, message) = client_status(error.kind());
        Self::Host {
            status,
            code,
            message,
            kind: client_kind_name(error.kind()),
            phase: phase_name(error.phase()),
            delivery: delivery_name(error.delivery()),
            host_return_code: error.host_return_code(),
        }
    }
}

impl From<OpenError> for HostApiError {
    fn from(error: OpenError) -> Self {
        Self::from(error.error())
    }
}

impl From<OperationError> for HostApiError {
    fn from(error: OperationError) -> Self {
        match error {
            OperationError::Input(_) => Self::Host {
                status: StatusCode::BAD_REQUEST,
                code: "INVALID_REQUEST",
                message: "要求の形式が不正です",
                kind: "invalid_input",
                phase: "command",
                delivery: "not_sent",
                host_return_code: None,
            },
            OperationError::Conversation(err) => Self::from(err),
        }
    }
}

impl From<ListFailure> for HostApiError {
    fn from(failure: ListFailure) -> Self {
        let delivery = delivery_name(failure.delivery());
        match failure.kind() {
            ListFailureKind::Operation(op) => Self::from(op),
            ListFailureKind::ProgramRefused { return_code } => Self::Host {
                status: StatusCode::UNPROCESSABLE_ENTITY,
                code: "HOST_REJECTED",
                message: "ホストサービスが要求を拒否しました",
                kind: "program_refused",
                phase: "list",
                delivery,
                host_return_code: Some(u32::from(return_code)),
            },
            ListFailureKind::ApiRefused => Self::Host {
                status: StatusCode::UNPROCESSABLE_ENTITY,
                code: "HOST_REJECTED",
                message: "ホストサービスが要求を拒否しました",
                kind: "api_refused",
                phase: "list",
                delivery,
                host_return_code: None,
            },
            ListFailureKind::InvalidResponse(_) => Self::Host {
                status: StatusCode::BAD_GATEWAY,
                code: "HOST_ERROR",
                message: "ホストサービスの応答を解釈できませんでした",
                kind: "invalid_response",
                phase: "list",
                delivery,
                host_return_code: None,
            },
            ListFailureKind::WorkLimit => Self::Host {
                status: StatusCode::BAD_GATEWAY,
                code: "HOST_ERROR",
                message: "ホストサービスの処理上限を超えました",
                kind: "work_limit",
                phase: "list",
                delivery,
                host_return_code: None,
            },
        }
    }
}

impl From<&DatabaseFailure> for HostApiError {
    fn from(failure: &DatabaseFailure) -> Self {
        let phase = database_stage_name(failure.stage());
        let delivery = delivery_name(failure.delivery());
        match failure.cause() {
            DatabaseFailureCause::Transport(kind) => {
                let (status, code, message) = client_status(kind);
                Self::Host {
                    status,
                    code,
                    message,
                    kind: client_kind_name(kind),
                    phase,
                    delivery,
                    host_return_code: None,
                }
            }
            DatabaseFailureCause::SqlRejected => Self::Host {
                status: StatusCode::UNPROCESSABLE_ENTITY,
                code: "HOST_REJECTED",
                message: "ホストサービスがSQL要求を拒否しました",
                kind: "sql_rejected",
                phase,
                delivery,
                host_return_code: None,
            },
            DatabaseFailureCause::UnsupportedNegotiation => Self::Host {
                status: StatusCode::BAD_GATEWAY,
                code: "HOST_ERROR",
                message: "ホストサービスのSQLネゴシエーションに対応していません",
                kind: "unsupported_negotiation",
                phase,
                delivery,
                host_return_code: None,
            },
            DatabaseFailureCause::UnclassifiedSql => Self::Host {
                status: StatusCode::BAD_GATEWAY,
                code: "HOST_ERROR",
                message: "ホストサービスのSQL応答を解釈できませんでした",
                kind: "unclassified_sql",
                phase,
                delivery,
                host_return_code: None,
            },
            DatabaseFailureCause::Local(kind) => match kind {
                DatabaseErrorKind::InvalidInput
                | DatabaseErrorKind::InvalidLength
                | DatabaseErrorKind::InvalidValue
                | DatabaseErrorKind::UnsupportedType
                | DatabaseErrorKind::UnsupportedCcsid
                | DatabaseErrorKind::Overflow => Self::Host {
                    status: StatusCode::BAD_REQUEST,
                    code: "INVALID_REQUEST",
                    message: "要求の形式が不正です",
                    kind: kind.code(),
                    phase,
                    delivery,
                    host_return_code: None,
                },
                DatabaseErrorKind::Allocation => Self::Host {
                    status: StatusCode::SERVICE_UNAVAILABLE,
                    code: "UNAVAILABLE",
                    message: "現在この操作を完了できません",
                    kind: kind.code(),
                    phase,
                    delivery,
                    host_return_code: None,
                },
                _ => Self::Host {
                    status: StatusCode::BAD_GATEWAY,
                    code: "HOST_ERROR",
                    message: "ホストサービスの処理に失敗しました",
                    kind: kind.code(),
                    phase,
                    delivery,
                    host_return_code: None,
                },
            },
        }
    }
}

impl From<DatabaseFailure> for HostApiError {
    fn from(failure: DatabaseFailure) -> Self {
        Self::from(&failure)
    }
}

impl From<&IfsFailure> for HostApiError {
    fn from(failure: &IfsFailure) -> Self {
        let phase = ifs_stage_name(failure.stage());
        let delivery = delivery_name(failure.delivery());
        match failure.kind() {
            IfsFailureKind::Input(_) => Self::Host {
                status: StatusCode::BAD_REQUEST,
                code: "INVALID_REQUEST",
                message: "要求の形式が不正です",
                kind: "invalid_input",
                phase,
                delivery,
                host_return_code: None,
            },
            IfsFailureKind::Transport(err) => Self::from(err),
            IfsFailureKind::HostRefused { return_code } => Self::Host {
                status: StatusCode::UNPROCESSABLE_ENTITY,
                code: "HOST_REJECTED",
                message: "ホストサービスがIFS要求を拒否しました",
                kind: "host_refused",
                phase,
                delivery,
                host_return_code: Some(u32::from(return_code)),
            },
            IfsFailureKind::UnexpectedReturnCode { return_code } => Self::Host {
                status: StatusCode::BAD_GATEWAY,
                code: "HOST_ERROR",
                message: "ホストサービスの応答を解釈できませんでした",
                kind: "unexpected_return_code",
                phase,
                delivery,
                host_return_code: Some(u32::from(return_code)),
            },
            IfsFailureKind::InvalidResponse(_) => Self::Host {
                status: StatusCode::BAD_GATEWAY,
                code: "HOST_ERROR",
                message: "ホストサービスの応答を解釈できませんでした",
                kind: "invalid_response",
                phase,
                delivery,
                host_return_code: None,
            },
            IfsFailureKind::WorkLimit => Self::Host {
                status: StatusCode::BAD_GATEWAY,
                code: "HOST_ERROR",
                message: "ホストサービスの処理上限を超えました",
                kind: "work_limit",
                phase,
                delivery,
                host_return_code: None,
            },
            IfsFailureKind::TextEncoding(_) => Self::Host {
                status: StatusCode::BAD_GATEWAY,
                code: "HOST_ERROR",
                message: "文字変換を完了できませんでした",
                kind: "text_encoding",
                phase,
                delivery,
                host_return_code: None,
            },
            IfsFailureKind::WriteCountUnconfirmed => Self::Host {
                status: StatusCode::BAD_GATEWAY,
                code: "HOST_ERROR",
                message: "書込み結果を確認できませんでした",
                kind: "write_unconfirmed",
                phase,
                delivery,
                host_return_code: None,
            },
        }
    }
}

impl From<IfsFailure> for HostApiError {
    fn from(failure: IfsFailure) -> Self {
        Self::from(&failure)
    }
}

impl From<&PrintFailure> for HostApiError {
    fn from(failure: &PrintFailure) -> Self {
        let phase = print_stage_name(failure.stage());
        let delivery = delivery_name(failure.delivery());
        match failure.kind() {
            PrintFailureKind::Input(_) => Self::Host {
                status: StatusCode::BAD_REQUEST,
                code: "INVALID_REQUEST",
                message: "要求の形式が不正です",
                kind: "invalid_input",
                phase,
                delivery,
                host_return_code: None,
            },
            PrintFailureKind::Conversation(err) => Self::from(err),
            PrintFailureKind::HostRefused { return_code } => Self::Host {
                status: StatusCode::UNPROCESSABLE_ENTITY,
                code: "HOST_REJECTED",
                message: "ホストサービスがスプール要求を拒否しました",
                kind: "host_refused",
                phase,
                delivery,
                host_return_code: Some(u32::from(return_code)),
            },
            PrintFailureKind::UnexpectedReturnCode { return_code } => Self::Host {
                status: StatusCode::BAD_GATEWAY,
                code: "HOST_ERROR",
                message: "ホストサービスの応答を解釈できませんでした",
                kind: "unexpected_return_code",
                phase,
                delivery,
                host_return_code: Some(u32::from(return_code)),
            },
            PrintFailureKind::InvalidResponse(_) => Self::Host {
                status: StatusCode::BAD_GATEWAY,
                code: "HOST_ERROR",
                message: "ホストサービスの応答を解釈できませんでした",
                kind: "invalid_response",
                phase,
                delivery,
                host_return_code: None,
            },
            PrintFailureKind::WorkLimit => Self::Host {
                status: StatusCode::BAD_GATEWAY,
                code: "HOST_ERROR",
                message: "ホストサービスの処理上限を超えました",
                kind: "work_limit",
                phase,
                delivery,
                host_return_code: None,
            },
        }
    }
}

impl From<PrintFailure> for HostApiError {
    fn from(failure: PrintFailure) -> Self {
        Self::from(&failure)
    }
}

impl From<DataQueueFailure> for HostApiError {
    fn from(failure: DataQueueFailure) -> Self {
        let phase = dtaq_stage_name(failure.stage());
        let delivery = delivery_name(failure.delivery());
        match failure.kind() {
            DataQueueFailureKind::Input(_) => Self::Host {
                status: StatusCode::BAD_REQUEST,
                code: "INVALID_REQUEST",
                message: "要求の形式が不正です",
                kind: "invalid_input",
                phase,
                delivery,
                host_return_code: None,
            },
            DataQueueFailureKind::Transport(err) => Self::from(err),
            DataQueueFailureKind::HostRefused { return_code, .. } => Self::Host {
                status: StatusCode::UNPROCESSABLE_ENTITY,
                code: "HOST_REJECTED",
                message: "ホストサービスがデータキュー要求を拒否しました",
                kind: "host_refused",
                phase,
                delivery,
                host_return_code: Some(u32::from(return_code)),
            },
            DataQueueFailureKind::UnconfirmedStatus { return_code } => Self::Host {
                status: StatusCode::BAD_GATEWAY,
                code: "HOST_ERROR",
                message: "ホストサービスの応答を確認できませんでした",
                kind: "unconfirmed_status",
                phase,
                delivery,
                host_return_code: Some(u32::from(return_code)),
            },
            DataQueueFailureKind::InvalidResponse(_) => Self::Host {
                status: StatusCode::BAD_GATEWAY,
                code: "HOST_ERROR",
                message: "ホストサービスの応答を解釈できませんでした",
                kind: "invalid_response",
                phase,
                delivery,
                host_return_code: None,
            },
        }
    }
}

impl IntoResponse for HostApiError {
    fn into_response(self) -> Response {
        match self {
            Self::Api(error) => error.into_response(),
            Self::Cancelled => ApiError::Unavailable.into_response(),
            Self::Host {
                status,
                code,
                message,
                kind,
                phase,
                delivery,
                host_return_code,
            } => (
                status,
                Json(HostErrorBody {
                    error: HostErrorDetail {
                        code,
                        message,
                        kind,
                        phase,
                        delivery,
                        host_return_code,
                    },
                }),
            )
                .into_response(),
        }
    }
}

const fn client_status(kind: ClientErrorKind) -> (StatusCode, &'static str, &'static str) {
    match kind {
        ClientErrorKind::InvalidConfig => (
            StatusCode::BAD_REQUEST,
            "INVALID_REQUEST",
            "要求の形式が不正です",
        ),
        ClientErrorKind::HostRejected => (
            StatusCode::UNPROCESSABLE_ENTITY,
            "HOST_REJECTED",
            "ホストサービスが要求を拒否しました",
        ),
        ClientErrorKind::Timeout => (
            StatusCode::GATEWAY_TIMEOUT,
            "HOST_TIMEOUT",
            "ホストサービスの応答が期限内に完了しませんでした",
        ),
        ClientErrorKind::Allocation | ClientErrorKind::Entropy => (
            StatusCode::SERVICE_UNAVAILABLE,
            "UNAVAILABLE",
            "現在この操作を完了できません",
        ),
        ClientErrorKind::Resolve
        | ClientErrorKind::Connect
        | ClientErrorKind::Tls
        | ClientErrorKind::UnexpectedEof
        | ClientErrorKind::InvalidFrame
        | ClientErrorKind::CorrelationMismatch
        | ClientErrorKind::Limit
        | ClientErrorKind::UnsupportedCapability
        | ClientErrorKind::Closed => (
            StatusCode::BAD_GATEWAY,
            "HOST_ERROR",
            "ホストサービスとの通信に失敗しました",
        ),
    }
}

const fn client_kind_name(kind: ClientErrorKind) -> &'static str {
    match kind {
        ClientErrorKind::InvalidConfig => "invalid_config",
        ClientErrorKind::Resolve => "resolve",
        ClientErrorKind::Connect => "connect",
        ClientErrorKind::Tls => "tls",
        ClientErrorKind::Timeout => "timeout",
        ClientErrorKind::UnexpectedEof => "unexpected_eof",
        ClientErrorKind::InvalidFrame => "invalid_frame",
        ClientErrorKind::CorrelationMismatch => "correlation_mismatch",
        ClientErrorKind::Limit => "limit",
        ClientErrorKind::Allocation => "allocation",
        ClientErrorKind::Entropy => "entropy",
        ClientErrorKind::UnsupportedCapability => "unsupported_capability",
        ClientErrorKind::HostRejected => "host_rejected",
        ClientErrorKind::Closed => "closed",
    }
}

const fn phase_name(phase: Phase) -> &'static str {
    match phase {
        Phase::Prepare => "prepare",
        Phase::Dns => "dns",
        Phase::Mapper => "mapper",
        Phase::Tcp => "tcp",
        Phase::Tls => "tls",
        Phase::Attributes => "attributes",
        Phase::Seed => "seed",
        Phase::Authenticate => "authenticate",
        Phase::Exchange => "exchange",
        Phase::DatabaseOpen => "database_open",
        Phase::DatabaseAttributes => "database_attributes",
        Phase::DatabaseExchange => "database_exchange",
        Phase::CommandAttributes => "command_attributes",
        Phase::Command => "command",
        Phase::Program => "program",
        Phase::Definition => "definition",
        Phase::Queue => "queue",
        Phase::Pcml => "pcml",
        Phase::Close => "close",
    }
}

const fn delivery_name(delivery: Delivery) -> &'static str {
    match delivery {
        Delivery::NotSent => "not_sent",
        Delivery::PossiblySent => "possibly_sent",
        Delivery::ReplyReceived => "reply_received",
    }
}

const fn database_stage_name(stage: DatabaseStage) -> &'static str {
    match stage {
        DatabaseStage::Initialize => "database_initialize",
        DatabaseStage::SetAttributes => "database_set_attributes",
        DatabaseStage::RetrieveAttributes => "database_retrieve_attributes",
        DatabaseStage::PrepareInput => "database_prepare_input",
        DatabaseStage::CreateRpb => "database_create_rpb",
        DatabaseStage::Prepare => "database_prepare",
        DatabaseStage::CreateInputLob => "database_create_input_lob",
        DatabaseStage::LobLength => "database_lob_length",
        DatabaseStage::LobRead => "database_lob_read",
        DatabaseStage::LobWrite => "database_lob_write",
        DatabaseStage::LobWriteLength => "database_lob_write_length",
        DatabaseStage::LobFree => "database_lob_free",
        DatabaseStage::LobTextOpen => "database_lob_text_open",
        DatabaseStage::LobTextDecode => "database_lob_text_decode",
        DatabaseStage::Commit => "database_commit",
        DatabaseStage::Rollback => "database_rollback",
        DatabaseStage::CancelAuthority => "database_cancel_authority",
        DatabaseStage::CancelControl => "database_cancel_control",
        DatabaseStage::CancelSetup => "database_cancel_setup",
        DatabaseStage::CancelRequest => "database_cancel_request",
        DatabaseStage::ExecuteInput => "database_execute_input",
        DatabaseStage::Descriptor => "database_descriptor",
        DatabaseStage::Execute => "database_execute",
        DatabaseStage::FirstResult => "database_first_result",
        DatabaseStage::FetchInput => "database_fetch_input",
        DatabaseStage::Fetch => "database_fetch",
        DatabaseStage::NextResult => "database_next_result",
        DatabaseStage::CleanupInput => "database_cleanup_input",
        DatabaseStage::CloseCursor => "database_close_cursor",
        DatabaseStage::CloseDescriptor => "database_close_descriptor",
        DatabaseStage::DeleteParameterBlock => "database_delete_parameter_block",
        DatabaseStage::DeleteStoredResults => "database_delete_stored_results",
        DatabaseStage::LocalClose => "database_local_close",
    }
}

const fn ifs_stage_name(stage: IfsStage) -> &'static str {
    match stage {
        IfsStage::Attributes => "ifs_attributes",
        IfsStage::Stat => "ifs_stat",
        IfsStage::List => "ifs_list",
        IfsStage::Open => "ifs_open",
        IfsStage::ContentAttributes => "ifs_content_attributes",
        IfsStage::Read => "ifs_read",
        IfsStage::Write => "ifs_write",
        IfsStage::Close => "ifs_close",
        IfsStage::CreateDirectory => "ifs_create_directory",
        IfsStage::DeleteFile => "ifs_delete_file",
        IfsStage::RemoveDirectory => "ifs_remove_directory",
        IfsStage::Rename => "ifs_rename",
    }
}

const fn print_stage_name(stage: PrintStage) -> &'static str {
    match stage {
        PrintStage::Ccsid => "print_ccsid",
        PrintStage::Language => "print_language",
        PrintStage::ServerDetails => "print_server_details",
        PrintStage::SpoolAttributes => "print_spool_attributes",
        PrintStage::SpoolOpen => "print_spool_open",
        PrintStage::SpoolRead => "print_spool_read",
        PrintStage::SpoolClose => "print_spool_close",
        PrintStage::SpoolMessage => "print_spool_message",
        PrintStage::SpoolAnswer => "print_spool_answer",
        PrintStage::SpoolDelete => "print_spool_delete",
    }
}

const fn dtaq_stage_name(stage: DataQueueStage) -> &'static str {
    match stage {
        DataQueueStage::Exchange => "dtaq_exchange",
        DataQueueStage::Attributes => "dtaq_attributes",
        DataQueueStage::Peek => "dtaq_peek",
        DataQueueStage::Receive => "dtaq_receive",
        DataQueueStage::Send => "dtaq_send",
        DataQueueStage::Create => "dtaq_create",
        DataQueueStage::Delete => "dtaq_delete",
        DataQueueStage::ClearAll => "dtaq_clear_all",
        DataQueueStage::ClearKey => "dtaq_clear_key",
    }
}
