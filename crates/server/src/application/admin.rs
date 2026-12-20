//! Server version, beacon-friendly session close, and administrator inspection endpoints
//! (`/api/version`, `/api/sessions/{handle}/close`, `/api/admin/{sessions,logs}`).

use super::{Api, ApiError, access::Access, json, terminals};
use crate::{authority::Principal, settings::Actor};
use axum::{
    Extension, Router,
    extract::{Path, State, rejection::PathRejection},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{delete, get, post},
};
use serde::Serialize;
use std::{
    collections::VecDeque,
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

const MAX_AUDIT_ENTRIES: usize = 512;

#[derive(Clone, Serialize)]
pub(crate) struct AuditEntry {
    pub(crate) timestamp_ms: u64,
    pub(crate) actor: String,
    pub(crate) action: String,
    pub(crate) target: Option<String>,
    pub(crate) outcome: &'static str,
}

#[derive(Default)]
pub(super) struct AuditLog {
    entries: Mutex<VecDeque<AuditEntry>>,
}

impl AuditLog {
    pub(crate) fn record(
        &self,
        actor: &Actor,
        action: impl Into<String>,
        target: Option<String>,
        outcome: &'static str,
    ) {
        let timestamp_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let actor_label = match actor {
            Actor::Local => "local".to_owned(),
            Actor::User(id) => format!("user:{}", id.as_str()),
            Actor::Administrator(id) => format!("admin:{}", id.as_str()),
        };
        if let Ok(mut guard) = self.entries.lock() {
            if guard.len() >= MAX_AUDIT_ENTRIES {
                guard.pop_front();
            }
            guard.push_back(AuditEntry {
                timestamp_ms,
                actor: actor_label,
                action: action.into(),
                target,
                outcome,
            });
        }
    }

    pub(crate) fn snapshot(&self) -> Vec<AuditEntry> {
        self.entries
            .lock()
            .map(|guard| guard.iter().cloned().collect())
            .unwrap_or_default()
    }
}

pub(super) fn routes(api: Api) -> Router {
    Router::new()
        .route("/version", get(version))
        .route("/sessions/{handle}/close", post(beacon_close))
        .route("/admin/sessions", get(admin_sessions))
        .route("/admin/sessions/{handle}", delete(admin_close_session))
        .route("/admin/logs", get(admin_logs))
        .with_state(api)
}

#[derive(Serialize)]
struct VersionView {
    name: &'static str,
    version: &'static str,
}

async fn version() -> Response {
    json(
        StatusCode::OK,
        VersionView {
            name: "ts5250-server",
            version: env!("CARGO_PKG_VERSION"),
        },
    )
}

type HandlePath = Result<Path<String>, PathRejection>;

fn require_admin_or_local(api: &Api, access: Access) -> Result<(Principal, Actor), ApiError> {
    let principal = access.require()?;
    let actor = api.authority.actor(&principal)?;
    match actor {
        Actor::Administrator(_) | Actor::Local => Ok((principal, actor)),
        Actor::User(_) => Err(ApiError::Forbidden),
    }
}

async fn beacon_close(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    handle: HandlePath,
) -> Result<Response, ApiError> {
    let principal = access.require()?;
    let actor = api.authority.actor(&principal)?;
    let Path(handle) = handle.map_err(|_| ApiError::Missing)?;
    let response = terminals::call_disconnect(api.clone(), principal, handle.clone()).await;
    api.audit.record(
        &actor,
        "session.beacon_close",
        Some(handle),
        if response.status().is_success() {
            "ok"
        } else {
            "error"
        },
    );
    Ok(response)
}

async fn admin_sessions(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
) -> Result<Response, ApiError> {
    let (principal, actor) = require_admin_or_local(&api, access)?;
    api.audit.record(&actor, "admin.sessions.list", None, "ok");
    Ok(terminals::call_list(api, principal).await)
}

async fn admin_close_session(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    handle: HandlePath,
) -> Result<Response, ApiError> {
    let (principal, actor) = require_admin_or_local(&api, access)?;
    let Path(handle) = handle.map_err(|_| ApiError::Missing)?;
    let response = terminals::call_disconnect(api.clone(), principal, handle.clone()).await;
    api.audit.record(
        &actor,
        "admin.sessions.delete",
        Some(handle),
        if response.status().is_success() {
            "ok"
        } else {
            "error"
        },
    );
    Ok(response)
}

async fn admin_logs(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
) -> Result<Response, ApiError> {
    let (principal, actor) = require_admin_or_local(&api, access)?;
    let entries = api.audit.snapshot();
    let reply = json(
        StatusCode::OK,
        serde_json::json!({
            "logs": entries,
        }),
    );
    let _ = actor;
    Ok(api.publish(&principal, reply).into_response())
}
