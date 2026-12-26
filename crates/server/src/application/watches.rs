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
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet, VecDeque},
    num::{NonZeroU16, NonZeroU32},
    sync::{Arc, Mutex},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    task::AbortHandle,
};
use ts5250_hostserver::{
    auth::{Credentials, Password, UserId},
    client::{
        Client, ClientConfig, DataQueueClient, DataQueueOptions, Host, PortSelection, Timeouts,
        TlsTrust,
        database::{Database, DatabaseOptions, Deadline, FetchState, ResultCell},
    },
    data_queue::{DataQueueName, DataQueueRead, DataQueueSelector, DataQueueWait},
    database::{
        attributes::CommitmentControl,
        cell::CellRef,
        limits::{DatabaseLimits, RetainedLedger, WorkBudget},
        request::{SqlText, StatementKind, TextMode},
        value::ValueRef,
    },
    handshake::Service,
    program::names::ObjectName,
};
use zeroize::Zeroizing;

const MAX_WATCHES: usize = 16;
const MAX_WATCH_EVENTS: usize = 200;
const MAX_WATCH_BODY: usize = 16 * 1024;
const MAX_SEEN_KEYS: usize = 2048;
const DEFAULT_DTAQ_CCSID: u32 = 37;
const SQL_CCSID: u16 = 1208;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum WatchKind {
    #[default]
    Dtaq,
    Msgq,
}

impl WatchKind {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Dtaq => "dtaq",
            Self::Msgq => "msgq",
        }
    }
}

#[derive(Clone, Serialize)]
pub(super) struct WatchEvent {
    timestamp_ms: u64,
    summary: String,
}

#[derive(Clone, Serialize)]
pub(super) struct WatchRow {
    pub(super) id: String,
    pub(super) kind: WatchKind,
    pub(super) label: String,
    pub(super) system: String,
    pub(super) library: String,
    pub(super) name: String,
    pub(super) interval_ms: u64,
    pub(super) state: &'static str,
    pub(super) event_count: usize,
    pub(super) created_at_ms: u64,
}

#[derive(Clone)]
struct PollConfig {
    host: String,
    port: Option<u16>,
    tls: bool,
    tls_trust: Option<TlsTrust>,
    user: String,
    password: Zeroizing<String>,
    kind: WatchKind,
    library: String,
    name: String,
    ccsid: u32,
    only_inquiry: bool,
    interval_ms: u64,
    webhook_url: Option<String>,
}

struct WatchEntry {
    row: WatchRow,
    owner: Actor,
    events: VecDeque<WatchEvent>,
    poll_config: Option<PollConfig>,
    abort_handle: Option<AbortHandle>,
}

impl Drop for WatchEntry {
    fn drop(&mut self) {
        if let Some(handle) = self.abort_handle.take() {
            handle.abort();
        }
    }
}

/// Bounded in-memory registry of active DTAQ / Message Queue watches.
#[derive(Default)]
pub(super) struct Registry {
    entries: Mutex<BTreeMap<String, WatchEntry>>,
}

impl Registry {
    pub(super) fn shutdown(&self) {
        if let Ok(mut entries) = self.entries.lock() {
            for entry in entries.values_mut() {
                if let Some(handle) = entry.abort_handle.take() {
                    handle.abort();
                }
            }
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

    pub(super) fn list_all_for_admin(&self) -> Vec<(WatchRow, Actor)> {
        let Ok(entries) = self.entries.lock() else {
            return Vec::new();
        };
        entries
            .values()
            .map(|e| (e.row.clone(), e.owner.clone()))
            .collect()
    }

    fn create(
        &self,
        actor: Actor,
        req: CreateWatchRequest,
        tls_trust: Option<TlsTrust>,
    ) -> Result<(WatchRow, Option<PollConfig>), ApiError> {
        let id = random_handle().map_err(|_| ApiError::Unavailable)?;
        let interval_ms = req
            .poll_interval_ms
            .or(req.interval_ms)
            .unwrap_or(5_000)
            .clamp(1_000, 60_000);
        let library = if req.library.trim().is_empty() && req.kind == WatchKind::Msgq {
            "QSYS".to_owned()
        } else {
            req.library.trim().to_owned()
        };
        let name = req.name.trim().to_owned();
        let label = req
            .label
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("{library}/{name}"));
        let system = req
            .system
            .as_ref()
            .map(|s| s.as_str().to_owned())
            .or_else(|| req.host.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned))
            .unwrap_or_else(|| "direct".to_owned());
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);

        let poll_config = match (
            req.host.as_deref().map(str::trim).filter(|s| !s.is_empty()),
            req.user.as_deref().map(str::trim).filter(|s| !s.is_empty()),
            req.password.as_deref().filter(|s| !s.is_empty()),
        ) {
            (Some(host), Some(user), Some(password)) if !name.is_empty() => {
                let ccsid = resolve_ccsid(req.ccsid, req.encoding.as_deref());
                Some(PollConfig {
                    host: host.to_owned(),
                    port: req.port,
                    tls: req.tls.unwrap_or(false),
                    tls_trust,
                    user: user.to_owned(),
                    password: Zeroizing::new(password.to_owned()),
                    kind: req.kind,
                    library: library.clone(),
                    name: name.clone(),
                    ccsid,
                    only_inquiry: req.only_inquiry.unwrap_or(false),
                    interval_ms,
                    webhook_url: req
                        .webhook_url
                        .map(|u| u.trim().to_owned())
                        .filter(|u| !u.is_empty()),
                })
            }
            _ => None,
        };

        let row = WatchRow {
            id: id.clone(),
            kind: req.kind,
            label,
            system,
            library,
            name,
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
                poll_config: poll_config.clone(),
                abort_handle: None,
            },
        );
        Ok((row, poll_config))
    }

    fn create_and_start(
        self: &Arc<Self>,
        actor: Actor,
        req: CreateWatchRequest,
        tls_trust: Option<TlsTrust>,
    ) -> Result<WatchRow, ApiError> {
        let (row, poll_config) = self.create(actor, req, tls_trust)?;
        if let Some(config) = poll_config {
            let handle = spawn_poller(Arc::clone(self), row.id.clone(), config);
            if let Ok(mut entries) = self.entries.lock()
                && let Some(entry) = entries.get_mut(&row.id)
            {
                entry.abort_handle = Some(handle);
            }
        }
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

    fn set_state(&self, id: &str, state: &'static str) {
        if let Ok(mut entries) = self.entries.lock()
            && let Some(entry) = entries.get_mut(id)
        {
            entry.row.state = state;
        }
    }

    fn stop_for(&self, actor: &Actor, id: &str) -> Result<WatchRow, ApiError> {
        let mut entries = self.entries.lock().map_err(|_| ApiError::Unavailable)?;
        let entry = entries.get_mut(id).ok_or(ApiError::Missing)?;
        let is_privileged = matches!(actor, Actor::Local | Actor::Administrator(_));
        if !is_privileged && entry.owner != *actor {
            return Err(ApiError::Forbidden);
        }
        if let Some(handle) = entry.abort_handle.take() {
            handle.abort();
        }
        entry.row.state = "stopped";
        Ok(entry.row.clone())
    }

    fn resume_for(self: &Arc<Self>, actor: &Actor, id: &str) -> Result<WatchRow, ApiError> {
        let (row, config_to_spawn) = {
            let mut entries = self.entries.lock().map_err(|_| ApiError::Unavailable)?;
            let entry = entries.get_mut(id).ok_or(ApiError::Missing)?;
            let is_privileged = matches!(actor, Actor::Local | Actor::Administrator(_));
            if !is_privileged && entry.owner != *actor {
                return Err(ApiError::Forbidden);
            }
            if entry.row.state == "running" && entry.abort_handle.is_some() {
                return Ok(entry.row.clone());
            }
            if let Some(handle) = entry.abort_handle.take() {
                handle.abort();
            }
            entry.row.state = "running";
            (entry.row.clone(), entry.poll_config.clone())
        };
        if let Some(config) = config_to_spawn {
            let handle = spawn_poller(Arc::clone(self), row.id.clone(), config);
            if let Ok(mut entries) = self.entries.lock()
                && let Some(entry) = entries.get_mut(&row.id)
                && entry.row.state == "running"
            {
                entry.abort_handle = Some(handle);
            }
        }
        Ok(row)
    }

    fn delete_for(&self, actor: &Actor, id: &str) -> Result<(), ApiError> {
        let mut entries = self.entries.lock().map_err(|_| ApiError::Unavailable)?;
        let entry = entries.get(id).ok_or(ApiError::Missing)?;
        let is_privileged = matches!(actor, Actor::Local | Actor::Administrator(_));
        if !is_privileged && entry.owner != *actor {
            return Err(ApiError::Forbidden);
        }
        if let Some(mut removed) = entries.remove(id)
            && let Some(handle) = removed.abort_handle.take()
        {
            handle.abort();
        }
        Ok(())
    }

    pub(super) fn force_delete(&self, id: &str) -> Result<(), ApiError> {
        let mut entries = self.entries.lock().map_err(|_| ApiError::Unavailable)?;
        let mut removed = entries.remove(id).ok_or(ApiError::Missing)?;
        if let Some(handle) = removed.abort_handle.take() {
            handle.abort();
        }
        Ok(())
    }
}

fn resolve_ccsid(ccsid: Option<u32>, encoding: Option<&str>) -> u32 {
    if let Some(code) = ccsid {
        return code;
    }
    if let Some(enc) = encoding {
        let lower = enc.trim().to_ascii_lowercase();
        if let Some(digits) = lower
            .strip_prefix("cp")
            .or_else(|| lower.strip_prefix("ibm"))
            .or_else(|| lower.strip_prefix("ccsid"))
            && let Ok(parsed) = digits.trim_start_matches(['-', '_']).parse::<u32>()
            && parsed > 0
        {
            return parsed;
        }
        if let Ok(parsed) = lower.parse::<u32>()
            && parsed > 0
        {
            return parsed;
        }
    }
    DEFAULT_DTAQ_CCSID
}

fn spawn_poller(registry: Arc<Registry>, id: String, config: PollConfig) -> AbortHandle {
    let join = tokio::spawn(async move {
        run_poller(registry, id, config).await;
    });
    join.abort_handle()
}

fn build_watch_client(
    config: &PollConfig,
    service: Service,
    timeout: Duration,
) -> Result<Client, &'static str> {
    let host = Host::new(&config.host).map_err(|_| "invalid_host")?;
    let mut client_cfg = if config.tls {
        let trust = config.tls_trust.clone().ok_or("missing_tls_trust")?;
        ClientConfig::tls(host, trust).map_err(|_| "tls_config")?
    } else {
        ClientConfig::plaintext(host)
    };
    if let Some(port) = config.port.and_then(NonZeroU16::new) {
        client_cfg = client_cfg.with_service_port(service, PortSelection::Explicit(port));
    }
    let close = timeout.min(Duration::from_secs(5));
    let timeouts = Timeouts::new(timeout, timeout, timeout, timeout, timeout, timeout, close)
        .map_err(|_| "timeout")?;
    client_cfg = client_cfg.with_timeouts(timeouts);
    Client::prepare(client_cfg).map_err(|_| "prepare")
}

fn build_watch_credentials(config: &PollConfig) -> Result<Credentials, &'static str> {
    let user = UserId::new(&config.user).map_err(|_| "invalid_user")?;
    let password = Password::new(config.password.as_str().to_owned()).map_err(|_| "invalid_password")?;
    Ok(Credentials::new(user, password))
}

async fn run_poller(registry: Arc<Registry>, id: String, config: PollConfig) {
    let interval = Duration::from_millis(config.interval_ms);
    let timeout = Duration::from_secs(15);

    match config.kind {
        WatchKind::Dtaq => {
            let queue = match (ObjectName::new(&config.library), ObjectName::new(&config.name)) {
                (Ok(lib), Ok(name)) => DataQueueName::new(lib, name),
                _ => {
                    registry.set_state(&id, "error");
                    return;
                }
            };
            let opts = match DataQueueOptions::new(config.ccsid).and_then(|o| o.with_timeout(timeout)) {
                Ok(o) => o,
                Err(_) => {
                    registry.set_state(&id, "error");
                    return;
                }
            };
            let client = match build_watch_client(&config, Service::DataQueue, timeout) {
                Ok(c) => c,
                Err(_) => {
                    registry.set_state(&id, "error");
                    return;
                }
            };
            loop {
                let creds = match build_watch_credentials(&config) {
                    Ok(c) => c,
                    Err(_) => {
                        registry.set_state(&id, "error");
                        return;
                    }
                };
                match poll_dtaq_once(&registry, &id, &config, &client, creds, &queue, opts).await {
                    Ok(()) => registry.set_state(&id, "running"),
                    Err(()) => registry.set_state(&id, "reconnecting"),
                }
                tokio::time::sleep(interval).await;
            }
        }
        WatchKind::Msgq => {
            if ObjectName::new(&config.library).is_err() || ObjectName::new(&config.name).is_err() {
                registry.set_state(&id, "error");
                return;
            }
            let lib = config.library.trim().to_ascii_uppercase();
            let q = config.name.trim().to_ascii_uppercase();
            let client = match build_watch_client(&config, Service::Database, timeout) {
                Ok(c) => c,
                Err(_) => {
                    registry.set_state(&id, "error");
                    return;
                }
            };
            let mut seen_keys: HashSet<String> = HashSet::new();
            loop {
                let creds = match build_watch_credentials(&config) {
                    Ok(c) => c,
                    Err(_) => {
                        registry.set_state(&id, "error");
                        return;
                    }
                };
                match poll_msgq_once(
                    &registry,
                    &id,
                    &config,
                    &client,
                    creds,
                    &lib,
                    &q,
                    timeout,
                    &mut seen_keys,
                )
                .await
                {
                    Ok(()) => registry.set_state(&id, "running"),
                    Err(()) => registry.set_state(&id, "reconnecting"),
                }
                tokio::time::sleep(interval).await;
            }
        }
    }
}

async fn poll_dtaq_once(
    registry: &Registry,
    id: &str,
    config: &PollConfig,
    client: &Client,
    creds: Credentials,
    queue: &DataQueueName,
    opts: DataQueueOptions,
) -> Result<(), ()> {
    let conn = client
        .connect(Service::DataQueue, creds, None)
        .await
        .map_err(|_| ())?;
    let mut dtaq = DataQueueClient::open(conn, opts).await.map_err(|_| ())?;
    let read = dtaq
        .receive(queue, DataQueueSelector::Unkeyed, DataQueueWait::IMMEDIATE)
        .await
        .map_err(|_| ())?;
    let _ = dtaq.close().await;
    if let DataQueueRead::Entry(entry) = read {
        let body = entry.expose_body();
        let summary = match std::str::from_utf8(body) {
            Ok(text) => text.trim_end().to_owned(),
            Err(_) => format!("binary entry ({} bytes)", body.len()),
        };
        registry.push_event(id, summary.clone());
        if let Some(url) = &config.webhook_url {
            let payload = serde_json::json!({
                "watch_id": id,
                "kind": "dtaq",
                "library": config.library,
                "name": config.name,
                "summary": summary,
            });
            let _ = deliver_webhook(url, &payload).await;
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn poll_msgq_once(
    registry: &Registry,
    id: &str,
    config: &PollConfig,
    client: &Client,
    creds: Credentials,
    lib: &str,
    q: &str,
    timeout: Duration,
    seen_keys: &mut HashSet<String>,
) -> Result<(), ()> {
    let filter = if config.only_inquiry {
        " WHERE MESSAGE_TYPE = 'INQUIRY'"
    } else {
        ""
    };
    let query = format!(
        "SELECT COALESCE(HEX(MESSAGE_KEY), ''), COALESCE(MESSAGE_ID, ''), COALESCE(MESSAGE_TYPE, ''), COALESCE(MESSAGE_TEXT, '') \
         FROM TABLE(QSYS2.MESSAGE_QUEUE_INFO(QUEUE_LIBRARY => '{lib}', QUEUE_NAME => '{q}')){filter} \
         ORDER BY MESSAGE_TIMESTAMP DESC FETCH FIRST 20 ROWS ONLY"
    );
    let sql = build_sql_text(&query).map_err(|_| ())?;
    let conn = client
        .connect(Service::Database, creds, None)
        .await
        .map_err(|_| ())?;
    let db_opts =
        DatabaseOptions::new(SQL_CCSID, DatabaseLimits::default(), CommitmentControl::None)
            .map_err(|_| ())?;
    let deadline = Deadline::after(timeout).map_err(|_| ())?;
    let cleanup_deadline =
        Deadline::after(timeout.min(Duration::from_secs(5))).map_err(|_| ())?;
    let mut db = Database::open(conn, db_opts, deadline)
        .await
        .map_err(|_| ())?;
    let stmt = db
        .prepare(sql, StatementKind::Query, deadline)
        .await
        .map_err(|_| ())?;
    let exec_res = match db.start_execute(&stmt, &[]) {
        Ok(op) => op.run(deadline).await.map_err(|_| ()),
        Err(_) => Err(()),
    };
    let exec = match exec_res {
        Ok(exec) => exec,
        Err(()) => {
            let _ = db.close_statement(&stmt, cleanup_deadline).await;
            let _ = db.close(cleanup_deadline).await;
            return Err(());
        }
    };
    let mut new_entries = Vec::new();
    if let Some(result) = exec.current_result() {
        if let Some(batch_size) = NonZeroU32::new(20)
            && let Ok(pf) = db.start_fetch(result, batch_size)
            && let Ok(batch) = pf.run(deadline).await
        {
            for r in 0..batch.row_count() {
                let msg_key = cell_to_string(batch.cell(r, 0));
                let msg_id = cell_to_string(batch.cell(r, 1));
                let msg_type = cell_to_string(batch.cell(r, 2));
                let msg_text = cell_to_string(batch.cell(r, 3));
                let dedup = if msg_key.is_empty() {
                    format!("{msg_id}:{msg_type}:{msg_text}")
                } else {
                    msg_key
                };
                if seen_keys.len() >= MAX_SEEN_KEYS {
                    seen_keys.clear();
                }
                if seen_keys.insert(dedup) {
                    let summary = if msg_id.is_empty() {
                        msg_text
                    } else {
                        format!("[{msg_id} {msg_type}] {msg_text}")
                    };
                    new_entries.push(summary);
                }
            }
            let _ = batch.state() == FetchState::More;
        }
        let _ = db.close_result(result, cleanup_deadline).await;
    }
    let _ = db.close_statement(&stmt, cleanup_deadline).await;
    let _ = db.close(cleanup_deadline).await;

    for summary in new_entries.into_iter().rev() {
        registry.push_event(id, summary.clone());
        if let Some(url) = &config.webhook_url {
            let payload = serde_json::json!({
                "watch_id": id,
                "kind": "msgq",
                "library": config.library,
                "name": config.name,
                "summary": summary,
            });
            let _ = deliver_webhook(url, &payload).await;
        }
    }
    Ok(())
}

fn build_sql_text(sql: &str) -> Result<SqlText, ()> {
    let limits = DatabaseLimits::default();
    let ledger = RetainedLedger::new(&limits);
    let mut session = WorkBudget::new(limits);
    let mut execution_budget = session.execution();
    let mut work = execution_budget.operation(&mut session).map_err(|_| ())?;
    SqlText::new(sql, SQL_CCSID, TextMode::Short, &ledger, &mut work).map_err(|_| ())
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
        _ => String::new(),
    }
}

/// Minimal bounded HTTP/1.1 JSON POST delivery for optional watch webhooks (stdlib + tokio).
async fn deliver_webhook(url: &str, payload: &serde_json::Value) -> Result<(), ()> {
    let rest = url.strip_prefix("http://").ok_or(())?;
    let (authority, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    if authority.is_empty() || authority.contains(['\r', '\n', ' ']) || path.contains(['\r', '\n', ' '])
    {
        return Err(());
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) if !h.is_empty() => (h, p.parse::<u16>().map_err(|_| ())?),
        _ => (authority, 80u16),
    };
    let body = serde_json::to_vec(payload).map_err(|_| ())?;
    let req = format!(
        "POST {path} HTTP/1.1\r\nHost: {authority}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let mut stream = tokio::time::timeout(Duration::from_secs(5), TcpStream::connect((host, port)))
        .await
        .map_err(|_| ())?
        .map_err(|_| ())?;
    tokio::time::timeout(Duration::from_secs(5), async {
        stream.write_all(req.as_bytes()).await?;
        stream.write_all(&body).await?;
        let mut buf = [0u8; 256];
        let _ = stream.read(&mut buf).await;
        Ok::<(), std::io::Error>(())
    })
    .await
    .map_err(|_| ())?
    .map_err(|_| ())?;
    Ok(())
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateWatchRequest {
    kind: WatchKind,
    #[serde(default)]
    system: Option<Identifier>,
    #[serde(default)]
    library: String,
    name: String,
    #[serde(default)]
    label: Option<String>,
    #[serde(default)]
    interval_ms: Option<u64>,
    #[serde(default)]
    poll_interval_ms: Option<u64>,
    #[serde(default)]
    host: Option<String>,
    #[serde(default)]
    port: Option<u16>,
    #[serde(default)]
    tls: Option<bool>,
    #[serde(default)]
    user: Option<String>,
    #[serde(default)]
    password: Option<String>,
    #[serde(default)]
    encoding: Option<String>,
    #[serde(default)]
    ccsid: Option<u32>,
    #[serde(default)]
    only_inquiry: Option<bool>,
    #[serde(default)]
    webhook_url: Option<String>,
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

#[derive(Serialize)]
struct WatchEventsResponse {
    watch_id: String,
    events: Vec<WatchEvent>,
}

pub(super) fn routes(api: Api) -> Router {
    Router::new()
        .route("/watches", get(list).post(create))
        .route("/watches/{id}", get(detail).delete(remove))
        .route("/watches/{id}/events", get(events))
        .route("/watches/{id}/stop", post(stop))
        .route("/watches/{id}/resume", post(resume))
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
    if body.name.trim().is_empty()
        || (body.kind == WatchKind::Dtaq && body.library.trim().is_empty())
    {
        return Err(ApiError::BadRequest);
    }
    let tls_trust = if body.tls.unwrap_or(false)
        && let Some(system_id) = body.system.clone()
    {
        match super::settings::resolve_host_target(
            &api,
            &principal,
            Default::default(),
            system_id,
            false,
        )
        .await
        {
            Ok(target) => match target.security {
                super::settings::HostSecurity::Tls(trust) => Some(trust),
                super::settings::HostSecurity::Plaintext => None,
            },
            Err(_) => None,
        }
    } else {
        None
    };
    let row = api.watches.create_and_start(actor.clone(), body, tls_trust)?;
    api.audit
        .record(&actor, "watch.create", Some(row.id.clone()), "ok");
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

async fn events(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    Path(id): Path<String>,
) -> Result<Response, ApiError> {
    let principal = access.require()?;
    let actor = api.authority.actor(&principal)?;
    let (_watch, events) = api.watches.get_for(&actor, &id)?;
    Ok(api.publish(
        &principal,
        json(
            StatusCode::OK,
            WatchEventsResponse {
                watch_id: id,
                events,
            },
        ),
    ))
}

async fn stop(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    Path(id): Path<String>,
) -> Result<Response, ApiError> {
    let principal = access.require()?;
    let actor = api.authority.actor(&principal)?;
    let res = api.watches.stop_for(&actor, &id);
    api.audit.record(
        &actor,
        "watch.stop",
        Some(id),
        if res.is_ok() { "ok" } else { "error" },
    );
    let watch = res?;
    Ok(api.publish(
        &principal,
        json(StatusCode::OK, serde_json::json!({ "watch": watch })),
    ))
}

async fn resume(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    Path(id): Path<String>,
) -> Result<Response, ApiError> {
    let principal = access.require()?;
    let actor = api.authority.actor(&principal)?;
    let res = api.watches.resume_for(&actor, &id);
    api.audit.record(
        &actor,
        "watch.resume",
        Some(id),
        if res.is_ok() { "ok" } else { "error" },
    );
    let watch = res?;
    Ok(api.publish(
        &principal,
        json(StatusCode::OK, serde_json::json!({ "watch": watch })),
    ))
}

async fn remove(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    Path(id): Path<String>,
) -> Result<Response, ApiError> {
    let principal = access.require()?;
    let actor = api.authority.actor(&principal)?;
    let res = api.watches.delete_for(&actor, &id);
    api.audit.record(
        &actor,
        "watch.delete",
        Some(id),
        if res.is_ok() { "ok" } else { "error" },
    );
    res?;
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
        let reg = Arc::new(Registry::default());
        let sys: Identifier = serde_json::from_str("\"sys1\"").unwrap();
        let (row, _) = reg
            .create(
                Actor::Local,
                CreateWatchRequest {
                    kind: WatchKind::Dtaq,
                    system: Some(sys),
                    library: "QGPL".into(),
                    name: "MYDTAQ".into(),
                    label: None,
                    interval_ms: Some(3000),
                    ..Default::default()
                },
                None,
            )
            .unwrap();
        assert_eq!(row.label, "QGPL/MYDTAQ");
        assert_eq!(reg.list_for(&Actor::Local).len(), 1);

        reg.push_event(&row.id, "received entry".into());
        let (detail, events) = reg.get_for(&Actor::Local, &row.id).unwrap();
        assert_eq!(detail.event_count, 1);
        assert_eq!(events.len(), 1);

        let stopped = reg.stop_for(&Actor::Local, &row.id).unwrap();
        assert_eq!(stopped.state, "stopped");

        let resumed = reg.resume_for(&Actor::Local, &row.id).unwrap();
        assert_eq!(resumed.state, "running");

        reg.delete_for(&Actor::Local, &row.id).unwrap();
        assert!(reg.list_for(&Actor::Local).is_empty());
    }
}
