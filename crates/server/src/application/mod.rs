//! The HTTP boundary validates the loopback origin before minting a request identity.
//! Managed writes own their work independently of the caller's response channel.
mod access;
mod accounts;
mod admin;
mod hllapi;
mod host;
mod macros;
pub(crate) mod mcp;
mod printers;
mod settings;
pub(crate) mod terminals;
mod watches;
mod writes;

pub(super) use settings::{HostTrust, SettingsApi};
pub(super) use writes::Writes;

use crate::{
    authority::{Authority, CookieRevocation, Error, GrantId, Principal},
    json_error, printer,
    settings::{CommitStatus, SettingsError},
    terminal::{Registry, Terminal},
};
use axum::{
    Json, Router,
    body::{Bytes, to_bytes},
    extract::Request,
    http::{HeaderValue, StatusCode, header},
    middleware,
    response::{IntoResponse, Response},
};
use serde::{Serialize, de::DeserializeOwned};
use std::{net::SocketAddr, sync::Arc, time::Duration};
use tokio::sync::{OwnedSemaphorePermit, oneshot};

const MAX_ACCOUNT_BODY: usize = 8192;
const EFFECT_WAIT: Duration = Duration::from_secs(5);
const RETIRE_WAIT: Duration = Duration::from_secs(2);

#[derive(Clone)]
pub(super) struct Api {
    authority: Authority,
    boundary: Arc<access::Boundary>,
    writes: Arc<Writes>,
    settings: Option<SettingsApi>,
    terminals: Arc<Registry>,
    printers: Arc<printer::Registry>,
    host: Arc<host::Registry>,
    hllapi: Arc<hllapi::State>,
    audit: Arc<admin::AuditLog>,
    watches: Arc<watches::Registry>,
    pub(crate) mcp_sessions: Arc<mcp::StreamableStore>,
}

impl Api {
    pub(super) fn new(
        address: SocketAddr,
        authority: Authority,
        writes: Arc<Writes>,
        settings: Option<SettingsApi>,
    ) -> Self {
        let printers = Arc::new(printer::Registry::default());
        Self {
            authority,
            boundary: Arc::new(access::Boundary::new(address)),
            writes,
            settings,
            terminals: Arc::new(Registry::with_printers(printers.clone())),
            printers,
            host: Arc::new(host::Registry::default()),
            hllapi: Arc::new(hllapi::State::default()),
            audit: Arc::new(admin::AuditLog::default()),
            watches: Arc::new(watches::Registry::default()),
            mcp_sessions: Arc::new(mcp::StreamableStore::default()),
        }
    }

    pub(super) fn routes(&self, direct_terminal: Option<Arc<Terminal>>) -> Router {
        let mut routes = access::routes(self.clone())
            .merge(accounts::routes(self.clone()))
            .merge(admin::routes(self.clone()))
            .merge(settings::routes(self.clone()))
            .merge(macros::routes(self.clone()))
            .merge(printers::routes(self.clone()))
            .merge(watches::routes(self.clone()))
            .merge(terminals::routes(self.clone()))
            .merge(host::routes(self.clone()))
            .merge(hllapi::routes(self.clone()))
            .merge(mcp::routes(self.clone()));
        // Raw endpoint parameters are reserved for the trusted local form.
        if let Some(terminal) = direct_terminal.filter(|_| self.authority.is_local()) {
            routes = routes.merge(terminal.routes());
        }
        routes
            .fallback(|| async { ApiError::Missing.into_response() })
            .layer(middleware::from_fn_with_state(self.clone(), access::check))
    }

    pub(super) fn mcp_streamable_routes(&self) -> Router {
        mcp::streamable_routes(self.clone())
            .layer(middleware::from_fn_with_state(
                self.clone(),
                access::check_streamable_mcp,
            ))
    }

    pub(super) async fn sweep(self) {
        let mut ticks = tokio::time::interval(Duration::from_secs(1));
        ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            ticks.tick().await;
            let _ = self.authority.resume_drained_quarantines();
            if let Ok(expired) = self.authority.begin_expirations() {
                for expiration in expired {
                    let api = self.clone();
                    tokio::spawn(async move {
                        let _ = api.finish_cookie(expiration, true).await;
                    });
                }
            }
        }
    }

    pub(super) async fn shutdown(&self) {
        self.mcp_sessions.shutdown();
        self.hllapi.clear_all();
        self.watches.shutdown();
        tokio::join!(
            self.terminals.shutdown(),
            self.printers.shutdown(),
            self.host.shutdown(),
        );
    }

    fn retire_grants(&self, ids: &[GrantId]) {
        self.terminals.retire(ids);
        self.printers.retire(ids);
        self.host.cancel(ids);
        self.watches.retire(ids);
        self.mcp_sessions.retire(ids);
        for handle in self.hllapi.retire_grants(ids) {
            let _ = self.terminals.set_reserved(&handle, None);
        }
    }

    async fn drain<F: Future<Output = Result<(), Error>>>(
        &self,
        ids: &[GrantId],
        wait: impl Fn(tokio::time::Instant) -> F,
    ) -> Result<(), Error> {
        self.terminals.cancel_startups(ids);
        self.printers.retire(ids);
        self.host.cancel(ids);
        self.watches.retire(ids);
        self.mcp_sessions.retire(ids);
        for handle in self.hllapi.retire_grants(ids) {
            let _ = self.terminals.set_reserved(&handle, None);
        }
        let first = tokio::time::Instant::now() + EFFECT_WAIT;
        match wait(first).await {
            Err(Error::Busy) => {
                self.terminals.force_effects(ids);
                self.printers.force_effects(ids);
                wait(first + RETIRE_WAIT).await
            }
            result => result,
        }
    }

    async fn finish_cookie(&self, change: CookieRevocation, expired: bool) -> Result<(), ApiError> {
        let id = change.grant();
        match self
            .drain(&[id], |deadline| change.wait_drained(deadline))
            .await
        {
            Ok(()) => {
                change.commit()?;
                self.retire_grants(&[id]);
                Ok(())
            }
            Err(Error::Busy) => {
                let api = self.clone();
                // Keep this grant stopped until all of its operations report a native settlement.
                tokio::spawn(async move {
                    loop {
                        match change
                            .wait_drained(tokio::time::Instant::now() + RETIRE_WAIT)
                            .await
                        {
                            Ok(()) => break,
                            Err(Error::Busy) => {}
                            Err(_) => return,
                        }
                    }
                    if expired && change.commit().is_ok() {
                        api.retire_grants(&[id]);
                    }
                });
                Err(ApiError::Unavailable)
            }
            Err(error) => Err(error.into()),
        }
    }

    fn publish(&self, actor: &Principal, reply: Response) -> Response {
        self.publish_for(actor, &[], reply)
    }

    fn publish_for(&self, actor: &Principal, creators: &[GrantId], reply: Response) -> Response {
        let (sender, mut receiver) = oneshot::channel();
        match self.authority.publish_many(actor, creators, reply, sender) {
            Ok(()) => receiver
                .try_recv()
                .unwrap_or_else(|_| ApiError::Unavailable.into_response()),
            Err(error) => ApiError::from(error).into_response(),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) enum ApiError {
    BadRequest,
    InvalidPassword,
    InvalidBoundary,
    Unauthorized,
    Forbidden,
    Missing,
    Conflict,
    DuplicateIdentifier,
    MissingKey,
    PrinterBusy,
    StaleJob,
    Capacity,
    Unavailable,
    Large,
}

impl From<Error> for ApiError {
    fn from(error: Error) -> Self {
        match error {
            Error::InvalidCredential => Self::Unauthorized,
            Error::Forbidden | Error::Settings(SettingsError::Forbidden) => Self::Forbidden,
            Error::AccountMissing | Error::Settings(SettingsError::SettingsNotFound) => {
                Self::Missing
            }
            Error::Settings(SettingsError::DuplicateIdentifier) => Self::DuplicateIdentifier,
            Error::Conflict | Error::Settings(SettingsError::InvalidStorage) => Self::Conflict,
            Error::Settings(SettingsError::MissingKey) => Self::MissingKey,
            Error::Capacity | Error::Settings(SettingsError::StorageLimit) => Self::Capacity,
            Error::Settings(SettingsError::InvalidPassword) => Self::InvalidPassword,
            Error::Settings(
                SettingsError::InvalidIdentifier
                | SettingsError::InvalidHost
                | SettingsError::InvalidPort
                | SettingsError::InvalidDevicePattern
                | SettingsError::InvalidDisplayOptions
                | SettingsError::InvalidPrinterOptions
                | SettingsError::InvalidAssociation
                | SettingsError::InvalidLabel
                | SettingsError::InvalidAppearance
                | SettingsError::MissingSystem
                | SettingsError::InvalidTrustedSetting
                | SettingsError::InvalidProviderName,
            ) => Self::BadRequest,
            Error::Busy | Error::Unavailable | Error::Settings(_) => Self::Unavailable,
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, code, message) = match self {
            Self::BadRequest => (
                StatusCode::BAD_REQUEST,
                "INVALID_REQUEST",
                "要求の形式が不正です",
            ),
            Self::InvalidPassword => (
                StatusCode::BAD_REQUEST,
                "INVALID_REQUEST",
                "パスワードは15文字以上で入力してください",
            ),
            Self::InvalidBoundary => (StatusCode::FORBIDDEN, "FORBIDDEN", "要求元を確認できません"),
            Self::Unauthorized => (
                StatusCode::UNAUTHORIZED,
                "AUTH_REQUIRED",
                "利用者を確認できません",
            ),
            Self::Forbidden => (
                StatusCode::FORBIDDEN,
                "FORBIDDEN",
                "この操作の権限がありません",
            ),
            Self::Missing => (
                StatusCode::NOT_FOUND,
                "NOT_FOUND",
                "要求された対象がありません",
            ),
            Self::Conflict => (
                StatusCode::CONFLICT,
                "CONFLICT",
                "現在の設定では変更できません",
            ),
            Self::DuplicateIdentifier => (
                StatusCode::CONFLICT,
                "CONFLICT",
                "このIDはすでに登録されています",
            ),
            Self::MissingKey => (
                StatusCode::CONFLICT,
                "MISSING_KEY",
                "暗号鍵が設定されていないため保存できません",
            ),
            Self::PrinterBusy => (
                StatusCode::CONFLICT,
                "PRINTER_BUSY",
                "プリンターは現在使用中です",
            ),
            Self::StaleJob => (
                StatusCode::CONFLICT,
                "STALE_JOB",
                "この帳票は出力判断を受け付けていません",
            ),
            Self::Capacity => (
                StatusCode::TOO_MANY_REQUESTS,
                "CAPACITY",
                "利用できる枠の上限に達しました",
            ),
            Self::Unavailable => (
                StatusCode::SERVICE_UNAVAILABLE,
                "UNAVAILABLE",
                "現在この操作を完了できません",
            ),
            Self::Large => (
                StatusCode::PAYLOAD_TOO_LARGE,
                "TOO_LARGE",
                "要求が大きすぎます",
            ),
        };
        json_error(status, code, message)
    }
}

fn json(status: StatusCode, value: impl Serialize) -> Response {
    (status, Json(value)).into_response()
}

struct LeasedBody {
    bytes: Bytes,
    _permit: OwnedSemaphorePermit,
}

impl AsRef<[u8]> for LeasedBody {
    fn as_ref(&self) -> &[u8] {
        &self.bytes
    }
}

fn leased_bytes(bytes: Bytes, permit: OwnedSemaphorePermit) -> Bytes {
    // Ownership of the response frame follows all references retained by HTTP I/O.
    Bytes::from_owner(LeasedBody {
        bytes,
        _permit: permit,
    })
}

fn commit_label(status: CommitStatus) -> &'static str {
    match status {
        CommitStatus::DirectorySynced => "directory_synced",
        CommitStatus::DirectorySyncUnconfirmed => "directory_sync_unconfirmed",
    }
}

async fn decode<T: DeserializeOwned>(request: Request) -> Result<T, ApiError> {
    decode_with_limit(request, MAX_ACCOUNT_BODY).await
}

async fn decode_with_limit<T: DeserializeOwned>(
    request: Request,
    max: usize,
) -> Result<T, ApiError> {
    let content_type = access::one_header(request.headers(), header::CONTENT_TYPE)
        .map_err(|_| ApiError::BadRequest)?
        .and_then(|value| value.split(';').next());
    if !content_type.is_some_and(|value| value.trim().eq_ignore_ascii_case("application/json")) {
        return Err(ApiError::BadRequest);
    }
    let bytes = to_bytes(request.into_body(), max)
        .await
        .map_err(|_| ApiError::Large)?;
    if bytes.iter().find(|byte| !byte.is_ascii_whitespace()) != Some(&b'{') {
        return Err(ApiError::BadRequest);
    }
    serde_json::from_slice(&bytes).map_err(|_| ApiError::BadRequest)
}

fn protect_headers(reply: &mut Response) {
    reply
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    reply.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
}
