//! Managed background watch registry (`/api/watches`) for DTAQ and Message Queue monitoring.
use super::{Api, ApiError, access::Access, decode_with_limit, json};
use crate::{
    settings::{Actor, Identifier},
    terminal::random_handle,
};
use axum::{
    Extension, Router,
    extract::{Path, Request, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::get,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, VecDeque},
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

const MAX_WATCHES: usize = 16;
const MAX_WATCH_EVENTS: usize = 200;
const MAX_WATCH_BODY: usize = 16 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum WatchKind {
    Dtaq,
    Msgq,
}

#[derive(Clone, Serialize)]
pub(super) struct WatchEvent {
    timestamp_ms: u64,
    summary: String,
}

#[derive(Clone, Serialize)]
pub(super) struct WatchRow {
    id: String,
    kind: WatchKind,
    label: String,
    system: String,
    library: String,
    name: String,
    interval_ms: u64,
    state: &'static str,
    event_count: usize,
    created_at_ms: u64,
}

struct WatchEntry {
    row: WatchRow,
    owner: Actor,
    events: VecDeque<WatchEvent>,
}

/// Bounded in-memory registry of active DTAQ / Message Queue watches.
#[derive(Default)]
pub(super) struct Registry {
    entries: Mutex<BTreeMap<String, WatchEntry>>,
}

impl Registry {
    pub(super) fn shutdown(&self) {
        if let Ok(mut entries) = self.entries.lock() {
            entries.clear();
        }
    }

    fn list_for(&self, actor: &Actor) -> Vec<WatchRow> {
        let Ok(entries) = self.entries.lock() else {
            return Vec::new();
        };
        let is_privileged = matches!(actor, Actor::Local | Actor::Administrator(_));
        entries
            .values()
            .filter(|e| is_privileged || e.owner == *actor)
            .map(|e| e.row.clone())
            .collect()
    }

    fn create(&self, actor: Actor, req: CreateWatchRequest) -> Result<WatchRow, ApiError> {
        let id = random_handle().map_err(|_| ApiError::Unavailable)?;
        let interval_ms = req.interval_ms.unwrap_or(5_000).clamp(1_000, 60_000);
        let label = req
            .label
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("{}/{}", req.library, req.name));
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let row = WatchRow {
            id: id.clone(),
            kind: req.kind,
            label,
            system: req.system.as_str().to_owned(),
            library: req.library,
            name: req.name,
            interval_ms,
            state: "running",
            event_count: 0,
            created_at_ms: now_ms,
        };
        let mut entries = self.entries.lock().map_err(|_| ApiError::Unavailable)?;
        if entries.len() >= MAX_WATCHES {
            return Err(ApiError::Capacity);
        }
        entries.insert(
            id,
            WatchEntry {
                row: row.clone(),
                owner: actor,
                events: VecDeque::with_capacity(16),
            },
        );
        Ok(row)
    }

    fn get_for(&self, actor: &Actor, id: &str) -> Result<(WatchRow, Vec<WatchEvent>), ApiError> {
        let entries = self.entries.lock().map_err(|_| ApiError::Unavailable)?;
        let entry = entries.get(id).ok_or(ApiError::Missing)?;
        let is_privileged = matches!(actor, Actor::Local | Actor::Administrator(_));
        if !is_privileged && entry.owner != *actor {
            return Err(ApiError::Forbidden);
        }
        Ok((entry.row.clone(), entry.events.iter().cloned().collect()))
    }

    #[allow(dead_code)]
    pub(super) fn push_event(&self, id: &str, summary: String) {
        let Ok(mut entries) = self.entries.lock() else {
            return;
        };
        let Some(entry) = entries.get_mut(id) else {
            return;
        };
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        if entry.events.len() >= MAX_WATCH_EVENTS {
            entry.events.pop_front();
        }
        entry.events.push_back(WatchEvent {
            timestamp_ms: now_ms,
            summary,
        });
        entry.row.event_count = entry.events.len();
    }

    fn delete_for(&self, actor: &Actor, id: &str) -> Result<(), ApiError> {
        let mut entries = self.entries.lock().map_err(|_| ApiError::Unavailable)?;
        let entry = entries.get(id).ok_or(ApiError::Missing)?;
        let is_privileged = matches!(actor, Actor::Local | Actor::Administrator(_));
        if !is_privileged && entry.owner != *actor {
            return Err(ApiError::Forbidden);
        }
        entries.remove(id);
        Ok(())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateWatchRequest {
    kind: WatchKind,
    system: Identifier,
    library: String,
    name: String,
    #[serde(default)]
    label: Option<String>,
    #[serde(default)]
    interval_ms: Option<u64>,
}

#[derive(Serialize)]
struct WatchListResponse {
    watches: Vec<WatchRow>,
    editable: bool,
}

#[derive(Serialize)]
struct WatchDetailResponse {
    watch: WatchRow,
    events: Vec<WatchEvent>,
}

pub(super) fn routes(api: Api) -> Router {
    Router::new()
        .route("/watches", get(list).post(create))
        .route("/watches/{id}", get(detail).delete(remove))
        .with_state(api)
}

async fn list(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
) -> Result<Response, ApiError> {
    let principal = access.require()?;
    let actor = api.authority.actor(&principal)?;
    let editable = matches!(actor, Actor::Local | Actor::Administrator(_));
    let watches = api.watches.list_for(&actor);
    Ok(api.publish(
        &principal,
        json(StatusCode::OK, WatchListResponse { watches, editable }),
    ))
}

async fn create(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    request: Request,
) -> Result<Response, ApiError> {
    let principal = access.require()?;
    let actor = api.authority.actor(&principal)?;
    let body: CreateWatchRequest = decode_with_limit(request, MAX_WATCH_BODY).await?;
    if body.library.trim().is_empty() || body.name.trim().is_empty() {
        return Err(ApiError::BadRequest);
    }
    let row = api.watches.create(actor, body)?;
    Ok(api.publish(
        &principal,
        json(StatusCode::CREATED, serde_json::json!({ "watch": row })),
    ))
}

async fn detail(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    Path(id): Path<String>,
) -> Result<Response, ApiError> {
    let principal = access.require()?;
    let actor = api.authority.actor(&principal)?;
    let (watch, events) = api.watches.get_for(&actor, &id)?;
    Ok(api.publish(
        &principal,
        json(StatusCode::OK, WatchDetailResponse { watch, events }),
    ))
}

async fn remove(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    Path(id): Path<String>,
) -> Result<Response, ApiError> {
    let principal = access.require()?;
    let actor = api.authority.actor(&principal)?;
    api.watches.delete_for(&actor, &id)?;
    Ok(api.publish(
        &principal,
        json(StatusCode::OK, serde_json::json!({ "status": "stopped" })).into_response(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_creates_lists_pushes_events_and_deletes_watches() {
        let reg = Registry::default();
        let sys: Identifier = serde_json::from_str("\"sys1\"").unwrap();
        let row = reg
            .create(
                Actor::Local,
                CreateWatchRequest {
                    kind: WatchKind::Dtaq,
                    system: sys,
                    library: "QGPL".into(),
                    name: "MYDTAQ".into(),
                    label: None,
                    interval_ms: Some(3000),
                },
            )
            .unwrap();
        assert_eq!(row.label, "QGPL/MYDTAQ");
        assert_eq!(reg.list_for(&Actor::Local).len(), 1);

        reg.push_event(&row.id, "received entry".into());
        let (detail, events) = reg.get_for(&Actor::Local, &row.id).unwrap();
        assert_eq!(detail.event_count, 1);
        assert_eq!(events.len(), 1);

        reg.delete_for(&Actor::Local, &row.id).unwrap();
        assert!(reg.list_for(&Actor::Local).is_empty());
    }
}
