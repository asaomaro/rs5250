//! Server version, beacon-friendly session close, and administrator inspection endpoints
//! (`/api/version`, `/api/sessions/{handle}/close`, `/api/admin/{sessions,logs}`).

use super::{Api, ApiError, access::Access, json, printers, terminals};
use crate::{authority::Principal, settings::Actor};
use axum::{
    Extension, Router,
    extract::{
        Path, Query, State,
        rejection::{PathRejection, QueryRejection},
    },
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{delete, get, post},
};
use serde::{Deserialize, Serialize};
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

    /// Returns audit entries newest-first.
    pub(crate) fn snapshot(&self) -> Vec<AuditEntry> {
        self.entries
            .lock()
            .map(|guard| guard.iter().rev().cloned().collect())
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
            name: "rs5250-server",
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

fn actor_owner(actor: &Actor) -> String {
    match actor {
        Actor::Local => "local".to_owned(),
        Actor::User(id) | Actor::Administrator(id) => id.as_str().to_owned(),
    }
}

#[derive(Serialize)]
struct AdminSessionRow {
    handle: String,
    id: String,
    kind: &'static str,
    label: String,
    state: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    protocol: Option<String>,
    owner: String,
    connected_at: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    reserved_by: Option<String>,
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

    let mut sessions = Vec::new();
    let mut grants = Vec::new();

    // 1. All display terminals across all users.
    let listed_terminals = match api.terminals.list_all(&api.authority, &principal) {
        Ok(listed) => listed,
        Err(error) => return Ok(error.into_response()),
    };
    for entry in &listed_terminals.entries {
        grants.push(entry.creator());
    }
    for row in listed_terminals.rows {
        let protocol = serde_json::to_value(row.protocol)
            .ok()
            .and_then(|v| v.as_str().map(str::to_owned));
        let label = serde_json::to_value(&row.label)
            .ok()
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_default();
        sessions.push(AdminSessionRow {
            id: row.handle.clone(),
            handle: row.handle,
            kind: "terminal",
            label,
            state: row.state.to_owned(),
            protocol,
            owner: row.owner,
            connected_at: row.connected_at,
            reserved_by: row.reserved_by,
        });
    }

    // 2. All running printers (including managed/associated printers) for administrator/local.
    if let Ok((printer_rows, printer_grants)) =
        api.printers.list_all(&api.authority, &principal, |rows, g| {
            (rows, g.to_vec())
        })
    {
        grants.extend(printer_grants);
        for summary in printer_rows {
            if let Ok(val) = serde_json::to_value(&summary) {
                let handle = val["handle"].as_str().unwrap_or_default().to_owned();
                let label = val["label"].as_str().unwrap_or_default().to_owned();
                let state = val["state"].as_str().unwrap_or("unknown").to_owned();
                sessions.push(AdminSessionRow {
                    id: handle.clone(),
                    handle,
                    kind: "printer",
                    label,
                    state,
                    protocol: Some("tn5250-printer".to_owned()),
                    owner: summary.owner,
                    connected_at: 0,
                    reserved_by: None,
                });
            }
        }
    }

    // 3. Managed DTAQ / MSGQ watches.
    for (watch, owner) in api.watches.list_all_for_admin() {
        sessions.push(AdminSessionRow {
            id: watch.id.clone(),
            handle: watch.id,
            kind: "watch",
            label: watch.label,
            state: watch.state.to_owned(),
            protocol: Some(watch.kind.as_str().to_owned()),
            owner: actor_owner(&owner),
            connected_at: watch.created_at_ms,
            reserved_by: None,
        });
    }

    let reply = json(StatusCode::OK, sessions);
    Ok(api.publish_for(&principal, &grants, reply))
}

async fn admin_close_session(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    handle: HandlePath,
) -> Result<Response, ApiError> {
    let (principal, actor) = require_admin_or_local(&api, access)?;
    let Path(handle) = handle.map_err(|_| ApiError::Missing)?;

    let term_resp =
        terminals::call_disconnect(api.clone(), principal.clone(), handle.clone()).await;
    let response = if term_resp.status() != StatusCode::NOT_FOUND {
        term_resp
    } else {
        let printer_resp =
            printers::call_disconnect_admin(api.clone(), principal.clone(), handle.clone()).await;
        if printer_resp.status() != StatusCode::NOT_FOUND {
            printer_resp
        } else {
            match api.watches.force_delete(&handle) {
                Ok(()) => api.publish(
                    &principal,
                    json(StatusCode::OK, serde_json::json!({ "status": "stopped" })),
                ),
                Err(error) => error.into_response(),
            }
        }
    };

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

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LogsQuery {
    #[serde(default)]
    limit: Option<usize>,
}

async fn admin_logs(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    query: Result<Query<LogsQuery>, QueryRejection>,
) -> Result<Response, ApiError> {
    let Query(query) = query.map_err(|_| ApiError::BadRequest)?;
    let (principal, _actor) = require_admin_or_local(&api, access)?;
    let mut entries = api.audit.snapshot();
    if let Some(limit) = query.limit {
        entries.truncate(limit.min(MAX_AUDIT_ENTRIES));
    }
    let reply = json(
        StatusCode::OK,
        serde_json::json!({
            "logs": entries,
        }),
    );
    Ok(api.publish(&principal, reply).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audit_log_snapshot_is_newest_first() {
        let log = AuditLog::default();
        log.record(&Actor::Local, "first.action", Some("a".into()), "ok");
        log.record(&Actor::Local, "second.action", Some("b".into()), "ok");
        log.record(&Actor::Local, "third.action", Some("c".into()), "error");

        let entries = log.snapshot();
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].action, "third.action");
        assert_eq!(entries[1].action, "second.action");
        assert_eq!(entries[2].action, "first.action");
    }
}
