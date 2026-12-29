//! Managed background watch registry (`/api/watches`) for DTAQ and Message Queue monitoring.
use super::{Api, ApiError, access::Access, decode_with_limit, json};
use crate::{
    authority::{GrantId, Principal},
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
use rustls::{
    ClientConfig as RustlsClientConfig, RootCertStore,
    pki_types::{CertificateDer, ServerName},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet, VecDeque},
    num::{NonZeroU16, NonZeroU32},
    sync::{Arc, Mutex},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    net::TcpStream,
    task::AbortHandle,
};
use tokio_rustls::TlsConnector;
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
    program::{
        limits::{Budget, ProgramLimits},
        names::ObjectName,
        values::{Padding, Value as ProgramValue, ValueType},
    },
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
    pub seq: u64,
    pub timestamp_ms: u64,
    pub summary: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sender: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<serde_json::Value>,
}

#[derive(Clone, Serialize)]
pub(super) struct WatchRow {
    pub(super) id: String,
    pub(super) kind: WatchKind,
    pub(super) label: String,
    pub(super) system: String,
    #[serde(rename = "ref", skip_serializing_if = "Option::is_none")]
    pub ref_id: Option<String>,
    pub(super) library: String,
    pub(super) name: String,
    pub(super) interval_ms: u64,
    pub(super) state: &'static str,
    pub(super) event_count: u64,
    pub(super) undelivered: u64,
    #[serde(rename = "hasWebhook", skip_serializing_if = "std::ops::Not::not")]
    pub(super) has_webhook: bool,
    pub(super) created_at_ms: u64,
}

#[derive(Clone)]
struct WebhookConfig {
    url: String,
    secret_header: String,
    secret: Option<Zeroizing<String>>,
    timeout: Duration,
    max_attempts: u32,
    extra_ca_der: Option<Arc<[u8]>>,
}

#[derive(Clone)]
struct PollConfig {
    host: Host,
    port: Option<u16>,
    tls: bool,
    tls_trust: Option<TlsTrust>,
    user: String,
    password: Zeroizing<String>,
    kind: WatchKind,
    library: String,
    name: String,
    name_ccsid: u32,
    decode_ccsid: u32,
    base64: bool,
    only_inquiry: bool,
    include_existing: bool,
    interval_ms: u64,
    webhook: Option<WebhookConfig>,
}

struct WatchEntry {
    row: WatchRow,
    owner: Actor,
    grant: Option<GrantId>,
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

    /// Abort and remove all watches owned by any of the given grants.
    pub fn retire(&self, ids: &[GrantId]) {
        if ids.is_empty() {
            return;
        }
        if let Ok(mut entries) = self.entries.lock() {
            entries.retain(|_, entry| {
                if entry.grant.is_some_and(|grant| ids.contains(&grant)) {
                    if let Some(handle) = entry.abort_handle.take() {
                        handle.abort();
                    }
                    false
                } else {
                    true
                }
            });
        }
    }

    fn install_abort_handle(&self, id: &str, handle: AbortHandle) {
        match self.entries.lock() {
            Ok(mut entries) => {
                if let Some(entry) = entries.get_mut(id)
                    && entry.row.state == "running"
                {
                    if let Some(old) = entry.abort_handle.replace(handle) {
                        old.abort();
                    }
                } else {
                    handle.abort();
                }
            }
            Err(_) => {
                handle.abort();
            }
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

    #[allow(clippy::too_many_arguments)]
    fn create(
        &self,
        actor: Actor,
        grant: Option<GrantId>,
        req: CreateWatchRequest,
        resolved_host: Option<Host>,
        tls_trust: Option<TlsTrust>,
        resolved_password: Option<Zeroizing<String>>,
        system_ccsid: Option<u32>,
        resolved_webhook_secret: Option<Zeroizing<String>>,
        extra_ca_der: Option<Arc<[u8]>>,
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
        let ref_id = req
            .ref_id
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty());
        let has_explicit_system = req.system.is_some();
        let has_explicit_host = req
            .host
            .as_deref()
            .map(str::trim)
            .is_some_and(|s| !s.is_empty());
        let system = req
            .system
            .as_ref()
            .map(|s| s.as_str().to_owned())
            .or_else(|| {
                req.host
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
            })
            .unwrap_or_else(|| "direct".to_owned());
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);

        let effective_host = req
            .host
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .and_then(|h| Host::new(h).ok())
            .or(resolved_host);

        let effective_password = req
            .password
            .filter(|s| !s.is_empty())
            .map(Zeroizing::new)
            .or(resolved_password);

        if let Some(env_name) = req
            .webhook_secret_env
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            && !is_valid_webhook_secret_env(env_name)
        {
            return Err(ApiError::BadRequest);
        }

        let webhook = match req
            .webhook_url
            .map(|u| u.trim().to_owned())
            .filter(|u| !u.is_empty())
        {
            Some(url) => {
                parse_webhook_url(&url).map_err(|()| ApiError::BadRequest)?;
                let secret_header = req
                    .webhook_secret_header
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("Authorization")
                    .to_owned();
                if !is_valid_header_name(&secret_header) {
                    return Err(ApiError::BadRequest);
                }
                if let Some(secret) = &resolved_webhook_secret
                    && !is_valid_header_value(secret)
                {
                    return Err(ApiError::BadRequest);
                }
                Some(WebhookConfig {
                    url,
                    secret_header,
                    secret: resolved_webhook_secret,
                    timeout: Duration::from_secs(u64::from(
                        req.webhook_timeout_sec.unwrap_or(10).clamp(1, 60),
                    )),
                    max_attempts: req.webhook_max_attempts.unwrap_or(5).clamp(1, 20),
                    extra_ca_der,
                })
            }
            None => None,
        };
        let has_webhook = webhook.is_some();

        let poll_config = match (
            effective_host,
            req.user.as_deref().map(str::trim).filter(|s| !s.is_empty()),
            effective_password,
        ) {
            (Some(host), Some(user), Some(password)) if !name.is_empty() => {
                let decode_ccsid = resolve_ccsid(req.ccsid, req.encoding.as_deref(), system_ccsid);
                let name_ccsid = system_ccsid
                    .filter(|&c| DataQueueOptions::new(c).is_ok())
                    .unwrap_or(DEFAULT_DTAQ_CCSID);
                let base64 = req
                    .encoding
                    .as_deref()
                    .map(|s| s.trim().eq_ignore_ascii_case("base64"))
                    .unwrap_or(false);
                Some(PollConfig {
                    host,
                    port: req.port,
                    tls: req.tls.unwrap_or(false),
                    tls_trust,
                    user: user.to_owned(),
                    password,
                    kind: req.kind,
                    library: library.clone(),
                    name: name.clone(),
                    name_ccsid,
                    decode_ccsid,
                    base64,
                    only_inquiry: req.only_inquiry.unwrap_or(false),
                    include_existing: req.include_existing.unwrap_or(false),
                    interval_ms,
                    webhook,
                })
            }
            _ => None,
        };

        if (has_explicit_system || has_explicit_host) && poll_config.is_none() {
            return Err(ApiError::BadRequest);
        }

        let row = WatchRow {
            id: id.clone(),
            kind: req.kind,
            label,
            system,
            ref_id,
            library,
            name,
            interval_ms,
            state: "running",
            event_count: 0,
            undelivered: 0,
            has_webhook,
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
                grant,
                events: VecDeque::with_capacity(16),
                poll_config: poll_config.clone(),
                abort_handle: None,
            },
        );
        Ok((row, poll_config))
    }

    #[allow(clippy::too_many_arguments)]
    fn create_and_start(
        self: &Arc<Self>,
        actor: Actor,
        grant: Option<GrantId>,
        req: CreateWatchRequest,
        resolved_host: Option<Host>,
        tls_trust: Option<TlsTrust>,
        resolved_password: Option<Zeroizing<String>>,
        system_ccsid: Option<u32>,
        resolved_webhook_secret: Option<Zeroizing<String>>,
        extra_ca_der: Option<Arc<[u8]>>,
    ) -> Result<WatchRow, ApiError> {
        let (row, poll_config) = self.create(
            actor,
            grant,
            req,
            resolved_host,
            tls_trust,
            resolved_password,
            system_ccsid,
            resolved_webhook_secret,
            extra_ca_der,
        )?;
        if let Some(config) = poll_config {
            let handle = spawn_poller(Arc::clone(self), row.id.clone(), config);
            self.install_abort_handle(&row.id, handle);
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

    #[cfg(test)]
    fn push_event(&self, id: &str, summary: String) {
        self.push_rich_event(id, summary, None, None);
    }

    fn push_rich_event(
        &self,
        id: &str,
        summary: String,
        sender: Option<String>,
        message: Option<serde_json::Value>,
    ) {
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
        entry.row.event_count = entry.row.event_count.saturating_add(1);
        let seq = entry.row.event_count;
        if entry.events.len() >= MAX_WATCH_EVENTS {
            entry.events.pop_front();
        }
        entry.events.push_back(WatchEvent {
            seq,
            timestamp_ms: now_ms,
            summary,
            sender,
            message,
        });
    }

    fn set_state(&self, id: &str, state: &'static str) {
        if let Ok(mut entries) = self.entries.lock()
            && let Some(entry) = entries.get_mut(id)
        {
            entry.row.state = state;
        }
    }

    fn increment_undelivered(&self, id: &str) {
        if let Ok(mut entries) = self.entries.lock()
            && let Some(entry) = entries.get_mut(id)
        {
            entry.row.undelivered = entry.row.undelivered.saturating_add(1);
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
            self.install_abort_handle(&row.id, handle);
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

fn resolve_ccsid(ccsid: Option<u32>, encoding: Option<&str>, system_ccsid: Option<u32>) -> u32 {
    if let Some(code) = ccsid {
        return code;
    }
    if let Some(enc) = encoding {
        let lower = enc.trim().to_ascii_lowercase();
        if matches!(lower.as_str(), "utf8" | "utf-8") {
            return 1208;
        }
        if lower == "ebcdic" {
            return system_ccsid.unwrap_or(DEFAULT_DTAQ_CCSID);
        }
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
    system_ccsid.unwrap_or(DEFAULT_DTAQ_CCSID)
}

fn resolve_msgq_watch_target(library: &str, name: &str) -> Option<(String, String)> {
    let lib_upper = library.trim().to_ascii_uppercase();
    let lib = match lib_upper.as_str() {
        "*LIBL" | "*CURLIB" => lib_upper,
        other => ObjectName::new(other).ok()?.expose().to_owned(),
    };
    let q_upper = name.trim().to_ascii_uppercase();
    let q = match q_upper.as_str() {
        "*SYSOPR" => "QSYSOPR".to_owned(),
        "*REQUESTER" => q_upper,
        other => ObjectName::new(other).ok()?.expose().to_owned(),
    };
    Some((lib, q))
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
    let host = config.host.clone();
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
            let lib = config.library.trim().to_ascii_uppercase();
            let name = config.name.trim().to_ascii_uppercase();
            let queue = match (ObjectName::new(&lib), ObjectName::new(&name)) {
                (Ok(lib), Ok(name)) => DataQueueName::new(lib, name),
                _ => {
                    registry.set_state(&id, "error");
                    return;
                }
            };
            let opts =
                match DataQueueOptions::new(config.name_ccsid).and_then(|o| o.with_timeout(timeout))
                {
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
            let Some((lib, q)) = resolve_msgq_watch_target(&config.library, &config.name) else {
                registry.set_state(&id, "error");
                return;
            };
            let client = match build_watch_client(&config, Service::Database, timeout) {
                Ok(c) => c,
                Err(_) => {
                    registry.set_state(&id, "error");
                    return;
                }
            };
            let mut seen_keys = SeenKeys::new(MAX_SEEN_KEYS);
            let mut initialized = false;
            loop {
                let creds = match build_watch_credentials(&config) {
                    Ok(c) => c,
                    Err(_) => {
                        registry.set_state(&id, "error");
                        return;
                    }
                };
                let seed_only = !initialized && !config.include_existing;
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
                    seed_only,
                )
                .await
                {
                    Ok(()) => {
                        initialized = true;
                        registry.set_state(&id, "running");
                    }
                    Err(()) => registry.set_state(&id, "reconnecting"),
                }
                tokio::time::sleep(interval).await;
            }
        }
    }
}

/// Bounded FIFO/LRU deduplication set that evicts only the oldest key when full.
struct SeenKeys {
    set: HashSet<String>,
    order: VecDeque<String>,
    capacity: usize,
}

impl SeenKeys {
    fn new(capacity: usize) -> Self {
        let cap = capacity.max(1);
        Self {
            set: HashSet::with_capacity(cap.min(256)),
            order: VecDeque::with_capacity(cap.min(256)),
            capacity: cap,
        }
    }

    fn contains(&self, key: &str) -> bool {
        self.set.contains(key)
    }

    fn insert(&mut self, key: String) -> bool {
        if self.set.contains(&key) {
            return false;
        }
        while self.order.len() >= self.capacity {
            if let Some(oldest) = self.order.pop_front() {
                self.set.remove(&oldest);
            }
        }
        self.order.push_back(key.clone());
        self.set.insert(key);
        true
    }
}

/// Decode DTAQ bytes using `ts5250_ebcdic` (via `ts5250_hostserver` strict codec) for EBCDIC CCSIDs,
/// falling back to UTF-8 when `ccsid == 1208` or EBCDIC decoding fails.
fn decode_dtaq_text(bytes: &[u8], ccsid: u32) -> Option<String> {
    if bytes.is_empty() {
        return Some(String::new());
    }
    if ccsid == 1208 {
        return std::str::from_utf8(bytes).ok().map(str::to_owned);
    }
    let mut budget = Budget::new(ProgramLimits::default());
    let vt = ValueType::Text {
        ccsid,
        width: bytes.len(),
        padding: Padding::Exact,
    };
    if let Ok(ProgramValue::Text(ref text)) = vt.decode(bytes, &mut budget) {
        return Some(text.to_string());
    }
    std::str::from_utf8(bytes).ok().map(str::to_owned)
}

/// Standard RFC 4648 base64 encoder for raw DTAQ entry payloads.
fn encode_base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0];
        let b1 = chunk.get(1).copied().unwrap_or(0);
        let b2 = chunk.get(2).copied().unwrap_or(0);
        let n = (u32::from(b0) << 16) | (u32::from(b1) << 8) | u32::from(b2);
        out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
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
        let summary = if config.base64 {
            encode_base64(body)
        } else {
            match decode_dtaq_text(body, config.decode_ccsid) {
                Some(text) => text.trim_end().to_owned(),
                None => format!("binary entry ({} bytes)", body.len()),
            }
        };
        let sender = entry.expose_sender().and_then(|raw| {
            decode_dtaq_text(raw, config.name_ccsid)
                .or_else(|| {
                    (config.name_ccsid != DEFAULT_DTAQ_CCSID)
                        .then(|| decode_dtaq_text(raw, DEFAULT_DTAQ_CCSID))
                        .flatten()
                })
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
        });
        registry.push_rich_event(id, summary.clone(), sender.clone(), None);
        if let Some(webhook) = &config.webhook {
            let payload = serde_json::json!({
                "watch_id": id,
                "kind": "dtaq",
                "library": config.library,
                "name": config.name,
                "summary": summary,
                "sender": sender,
            });
            if deliver_webhook(webhook, &payload).await.is_err() {
                registry.increment_undelivered(id);
            }
        }
    }
    Ok(())
}

fn fresh_cleanup_deadline(timeout: Duration) -> Deadline {
    let clamped = timeout.clamp(Duration::from_millis(1), Duration::from_secs(5));
    Deadline::after(clamped).expect("clamped cleanup duration is within valid Deadline bounds")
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
    seen_keys: &mut SeenKeys,
    seed_only: bool,
) -> Result<(), ()> {
    let filter = if config.only_inquiry {
        " WHERE MESSAGE_TYPE = 'INQUIRY'"
    } else {
        ""
    };
    let query = format!(
        "SELECT COALESCE(HEX(MESSAGE_KEY), ''), COALESCE(MESSAGE_ID, ''), COALESCE(MESSAGE_TYPE, ''), SEVERITY, COALESCE(MESSAGE_TEXT, ''), COALESCE(FROM_USER, '') \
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
            let cleanup = fresh_cleanup_deadline(timeout);
            let _ = db.close_statement(&stmt, cleanup).await;
            let _ = db.close(cleanup).await;
            return Err(());
        }
    };
    let mut new_entries = Vec::new();
    let mut fetch_failed = false;
    if let Some(result) = exec.current_result() {
        const MAX_MSGQ_ROWS: usize = 20;
        const MAX_MSGQ_BATCHES: usize = 10;
        let mut fetched_rows = 0usize;
        let mut batch_seen = HashSet::new();
        for _ in 0..MAX_MSGQ_BATCHES {
            let remaining = MAX_MSGQ_ROWS.saturating_sub(fetched_rows);
            let Some(batch_size) = NonZeroU32::new(remaining as u32) else {
                break;
            };
            let Ok(pf) = db.start_fetch(result, batch_size) else {
                fetch_failed = true;
                break;
            };
            let Ok(batch) = pf.run(deadline).await else {
                fetch_failed = true;
                break;
            };
            let row_count = batch.row_count();
            fetched_rows = fetched_rows.saturating_add(row_count);
            for r in 0..row_count {
                let msg_key = cell_to_string(batch.cell(r, 0));
                let msg_id = cell_to_string(batch.cell(r, 1));
                let msg_type = cell_to_string(batch.cell(r, 2));
                let severity = cell_to_i64(batch.cell(r, 3));
                let msg_text = cell_to_string(batch.cell(r, 4));
                let from_user = cell_to_string(batch.cell(r, 5));
                let inquiry = msg_type.eq_ignore_ascii_case("INQUIRY");
                let dedup = if msg_key.is_empty() {
                    format!("{msg_id}:{msg_type}:{msg_text}")
                } else {
                    msg_key.clone()
                };
                if !seen_keys.contains(&dedup) && batch_seen.insert(dedup.clone()) {
                    let summary = if msg_id.is_empty() {
                        msg_text.clone()
                    } else {
                        format!("[{msg_id} {msg_type}] {msg_text}")
                    };
                    let message = serde_json::json!({
                        "key": msg_key,
                        "id": msg_id,
                        "type": msg_type,
                        "severity": severity,
                        "inquiry": inquiry,
                        "text": msg_text,
                    });
                    let sender = if from_user.is_empty() {
                        None
                    } else {
                        Some(from_user)
                    };
                    new_entries.push((dedup, summary, sender, message));
                }
            }
            if batch.state() != FetchState::More || row_count == 0 {
                break;
            }
        }
        let _ = db.close_result(result, fresh_cleanup_deadline(timeout)).await;
    }
    let cleanup = fresh_cleanup_deadline(timeout);
    let _ = db.close_statement(&stmt, cleanup).await;
    let _ = db.close(cleanup).await;
    if fetch_failed {
        return Err(());
    }

    let committed: Vec<_> = new_entries
        .into_iter()
        .rev()
        .map(|(dedup, summary, sender, message)| {
            seen_keys.insert(dedup);
            (summary, sender, message)
        })
        .collect();

    if !seed_only {
        for (summary, sender, message) in committed {
            registry.push_rich_event(id, summary.clone(), sender.clone(), Some(message.clone()));
            if let Some(webhook) = &config.webhook {
                let payload = serde_json::json!({
                    "watch_id": id,
                    "kind": "msgq",
                    "library": config.library,
                    "name": config.name,
                    "summary": summary,
                    "sender": sender,
                    "message": message,
                });
                if deliver_webhook(webhook, &payload).await.is_err() {
                    registry.increment_undelivered(id);
                }
            }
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

fn cell_to_i64(cell: Option<ResultCell<'_>>) -> Option<i64> {
    let ResultCell::Scalar(scalar) = cell? else {
        return None;
    };
    let CellRef::Value { value: val, .. } = scalar.expose() else {
        return None;
    };
    match val.expose() {
        ValueRef::I16 { unscaled, scale: 0 } => Some(i64::from(*unscaled)),
        ValueRef::I32 { unscaled, scale: 0 } => Some(i64::from(*unscaled)),
        ValueRef::I64 { unscaled, scale: 0 } => Some(*unscaled),
        ValueRef::Decimal(d) => d.to_string().parse::<i64>().ok(),
        ValueRef::Text(s) => s.trim().parse::<i64>().ok(),
        _ => None,
    }
}

const RESERVED_SECRET_ENV_VARS: &[&str] = &[
    "TS5250_STATE_KEY",
    "RS5250_STATE_KEY",
    "RS5250_BEARER",
    "TS5250_BEARER",
    "RS5250_API_TOKEN",
    "TS5250_API_TOKEN",
];

fn is_reserved_secret_env(name: &str) -> bool {
    RESERVED_SECRET_ENV_VARS
        .iter()
        .any(|reserved| name.eq_ignore_ascii_case(reserved))
}

fn is_valid_webhook_secret_env(name: &str) -> bool {
    if name.is_empty() || name.len() > 128 || is_reserved_secret_env(name) {
        return false;
    }
    let mut bytes = name.bytes();
    bytes
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == b'_')
        && bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn is_valid_header_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name.bytes().all(|b| {
            b.is_ascii_alphanumeric()
                || matches!(
                    b,
                    b'!' | b'#' | b'$' | b'%' | b'&' | b'\'' | b'*' | b'+' | b'-' | b'.' | b'^'
                        | b'_' | b'`' | b'|' | b'~'
                )
        })
}

fn is_valid_header_value(value: &str) -> bool {
    !value.contains(['\r', '\n', '\0'])
}

struct ParsedWebhookUrl<'a> {
    https: bool,
    authority: &'a str,
    host: &'a str,
    port: u16,
    path: std::borrow::Cow<'a, str>,
}

fn parse_webhook_url(url: &str) -> Result<ParsedWebhookUrl<'_>, ()> {
    let (https, rest, default_port) = if let Some(rest) = url.strip_prefix("https://") {
        (true, rest, 443u16)
    } else if let Some(rest) = url.strip_prefix("http://") {
        (false, rest, 80u16)
    } else {
        return Err(());
    };
    let (authority, tail) = match rest.find(['/', '?', '#']) {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, ""),
    };
    if tail.contains('#') {
        return Err(());
    }
    let path = if tail.is_empty() {
        std::borrow::Cow::Borrowed("/")
    } else if tail.starts_with('?') {
        std::borrow::Cow::Owned(format!("/{tail}"))
    } else {
        std::borrow::Cow::Borrowed(tail)
    };
    if authority.is_empty()
        || authority
            .bytes()
            .any(|b| b <= 0x20 || b >= 0x7f || b == b'@' || b == b'\\')
        || path.bytes().any(|b| b <= 0x20 || b == 0x7f)
    {
        return Err(());
    }
    let (host, port) = if let Some(bracket_rest) = authority.strip_prefix('[') {
        let end = bracket_rest.find(']').ok_or(())?;
        let host = &bracket_rest[..end];
        let after = &bracket_rest[end + 1..];
        let port = if after.is_empty() {
            default_port
        } else {
            after
                .strip_prefix(':')
                .ok_or(())?
                .parse::<u16>()
                .map_err(|_| ())?
        };
        (host, port)
    } else if authority.contains(':') {
        let (h, p) = authority.split_once(':').ok_or(())?;
        if h.is_empty() || p.contains(':') {
            return Err(());
        }
        (h, p.parse::<u16>().map_err(|_| ())?)
    } else {
        (authority, default_port)
    };
    if host.is_empty() || port == 0 {
        return Err(());
    }
    Ok(ParsedWebhookUrl {
        https,
        authority,
        host,
        port,
        path,
    })
}

fn decode_base64_pem_body(input: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf: u32 = 0;
    let mut bits: u8 = 0;
    for b in input.bytes() {
        if b.is_ascii_whitespace() {
            continue;
        }
        if b == b'=' {
            break;
        }
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        buf = (buf << 6) | u32::from(val);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
            buf &= (1 << bits) - 1;
        }
    }
    Some(out)
}

fn parse_pem_certs(pem: &str) -> Vec<CertificateDer<'static>> {
    const BEGIN: &str = "-----BEGIN CERTIFICATE-----";
    const END: &str = "-----END CERTIFICATE-----";
    let mut certs = Vec::new();
    let mut rest = pem;
    while let Some(start) = rest.find(BEGIN) {
        let after_begin = &rest[start + BEGIN.len()..];
        let Some(end) = after_begin.find(END) else {
            break;
        };
        if let Some(der) = decode_base64_pem_body(&after_begin[..end])
            && !der.is_empty()
        {
            certs.push(CertificateDer::from(der));
        }
        rest = &after_begin[end + END.len()..];
    }
    certs
}

fn load_webhook_root_store(extra_ca_der: Option<&[u8]>, candidates: &[String]) -> RootCertStore {
    let mut roots = RootCertStore::empty();
    if let Some(der) = extra_ca_der {
        let _ = roots.add(CertificateDer::from(der.to_vec()));
    }
    for path in candidates {
        if let Ok(text) = std::fs::read_to_string(path) {
            let before = roots.len();
            for cert in parse_pem_certs(&text) {
                let _ = roots.add(cert);
            }
            if roots.len() > before {
                break;
            }
        }
    }
    roots
}

fn build_webhook_tls_config_from_candidates(
    extra_ca_der: Option<&[u8]>,
    candidates: &[String],
) -> Result<Arc<RustlsClientConfig>, ()> {
    let roots = load_webhook_root_store(extra_ca_der, candidates);
    if roots.is_empty() {
        return Err(());
    }
    let config = RustlsClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .map_err(|_| ())?
    .with_root_certificates(roots)
    .with_no_client_auth();
    Ok(Arc::new(config))
}

fn build_webhook_tls_config(extra_ca_der: Option<&[u8]>) -> Result<Arc<RustlsClientConfig>, ()> {
    let mut candidates = Vec::new();
    if let Ok(env_path) = std::env::var("SSL_CERT_FILE")
        && !env_path.trim().is_empty()
    {
        candidates.push(env_path);
    }
    for path in [
        "/etc/ssl/certs/ca-certificates.crt",
        "/etc/pki/tls/certs/ca-bundle.crt",
        "/etc/ssl/ca-bundle.pem",
        "/etc/ssl/cert.pem",
    ] {
        candidates.push(path.to_owned());
    }
    build_webhook_tls_config_from_candidates(extra_ca_der, &candidates)
}

async fn send_http_post<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    request_head: &[u8],
    body: &[u8],
) -> Result<(), ()> {
    stream.write_all(request_head).await.map_err(|_| ())?;
    stream.write_all(body).await.map_err(|_| ())?;
    stream.flush().await.map_err(|_| ())?;
    let mut buf = [0u8; 256];
    let mut filled = 0usize;
    while filled < buf.len() && !buf[..filled].contains(&b'\n') {
        let n = stream.read(&mut buf[filled..]).await.map_err(|_| ())?;
        if n == 0 {
            break;
        }
        filled += n;
    }
    let line_end = buf[..filled]
        .iter()
        .position(|&b| b == b'\n')
        .unwrap_or(filled);
    let status_line = std::str::from_utf8(&buf[..line_end])
        .ok()
        .map(|s| s.trim_end_matches('\r'))
        .ok_or(())?;
    let code = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or(())?;
    if (200..=299).contains(&code) {
        Ok(())
    } else {
        Err(())
    }
}

async fn deliver_webhook_once(
    parsed: &ParsedWebhookUrl<'_>,
    request_head: &[u8],
    body: &[u8],
    timeout: Duration,
    extra_ca_der: Option<&[u8]>,
) -> Result<(), ()> {
    let tcp = tokio::time::timeout(timeout, TcpStream::connect((parsed.host, parsed.port)))
        .await
        .map_err(|_| ())?
        .map_err(|_| ())?;
    if parsed.https {
        let tls_config = build_webhook_tls_config(extra_ca_der)?;
        let server_name = ServerName::try_from(parsed.host.to_owned()).map_err(|_| ())?;
        let connector = TlsConnector::from(tls_config);
        tokio::time::timeout(timeout, async {
            let mut tls_stream = connector.connect(server_name, tcp).await.map_err(|_| ())?;
            send_http_post(&mut tls_stream, request_head, body).await
        })
        .await
        .map_err(|_| ())?
    } else {
        let mut tcp = tcp;
        tokio::time::timeout(timeout, send_http_post(&mut tcp, request_head, body))
            .await
            .map_err(|_| ())?
    }
}

/// Bounded HTTP/1.1 + HTTPS JSON POST delivery for watch webhooks with optional secret header,
/// configurable timeout, and bounded retry backoff.
async fn deliver_webhook(config: &WebhookConfig, payload: &serde_json::Value) -> Result<(), ()> {
    let parsed = parse_webhook_url(&config.url)?;
    if !is_valid_header_name(&config.secret_header) {
        return Err(());
    }
    let mut auth_line = String::new();
    if let Some(secret) = &config.secret {
        if !is_valid_header_value(secret) {
            return Err(());
        }
        auth_line = format!("{}: {}\r\n", config.secret_header, secret.as_str());
    }
    let body = serde_json::to_vec(payload).map_err(|_| ())?;
    let request_head = format!(
        "POST {} HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n{}Connection: close\r\n\r\n",
        parsed.path,
        parsed.authority,
        body.len(),
        auth_line,
    );
    let attempts = config.max_attempts.clamp(1, 20);
    for attempt in 1..=attempts {
        match deliver_webhook_once(
            &parsed,
            request_head.as_bytes(),
            &body,
            config.timeout,
            config.extra_ca_der.as_deref(),
        )
        .await
        {
            Ok(()) => return Ok(()),
            Err(()) if attempt < attempts => {
                tokio::time::sleep(Duration::from_millis(200 * u64::from(attempt))).await;
            }
            Err(()) => return Err(()),
        }
    }
    Err(())
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateWatchRequest {
    kind: WatchKind,
    #[serde(default)]
    system: Option<Identifier>,
    #[serde(default)]
    selection: Option<serde_json::Value>,
    #[serde(default, rename = "ref")]
    ref_id: Option<String>,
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
    include_existing: Option<bool>,
    #[serde(default)]
    session_id: Option<String>,
    #[serde(default)]
    webhook_url: Option<String>,
    #[serde(default)]
    webhook_secret_header: Option<String>,
    #[serde(default)]
    webhook_secret_env: Option<String>,
    #[serde(default)]
    webhook_timeout_sec: Option<u32>,
    #[serde(default)]
    webhook_max_attempts: Option<u32>,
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

fn is_privileged(actor: &Actor) -> bool {
    matches!(actor, Actor::Local | Actor::Administrator(_))
}

async fn lookup_system_defaults(
    api: &Api,
    principal: &Principal,
    scope: crate::settings::Scope,
    system_id: Identifier,
) -> (Option<String>, Option<u32>) {
    let Some(owner) = api.settings.clone() else {
        return (None, None);
    };
    let Ok(access) = owner.admit(principal.clone()) else {
        return (None, None);
    };
    let authority = api.authority.clone();
    tokio::task::spawn_blocking(move || {
        let _slot = access._slot;
        let Ok(store) = owner.store.lock() else {
            return (None, None);
        };
        let Ok(actor) = authority.actor(&access.principal) else {
            return (None, None);
        };
        let Ok(Some(config)) = store.configuration(&actor, &scope) else {
            return (None, None);
        };
        let Some(sys) = config.systems.iter().find(|item| item.id == system_id) else {
            return (None, None);
        };
        let signon_user = sys
            .signon_user
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        (signon_user, sys.ccsid)
    })
    .await
    .unwrap_or((None, None))
}

fn scope_from_selection_json(
    raw: &serde_json::Value,
    actor: &Actor,
) -> Option<crate::settings::Scope> {
    let obj = raw.as_object()?;
    let scope = obj.get("scope").and_then(serde_json::Value::as_str);
    let owner = obj.get("owner").and_then(serde_json::Value::as_str);
    match (scope.unwrap_or("personal"), owner) {
        ("shared", None) => Some(crate::settings::Scope::Shared),
        ("personal", Some(owner_str)) => {
            let id: Identifier = serde_json::from_value(serde_json::Value::String(
                owner_str.to_owned(),
            ))
            .ok()?;
            Some(crate::settings::Scope::Owned(id))
        }
        ("personal", None) => Some(super::settings::personal_scope(actor)),
        _ => None,
    }
}

struct ResolvedWatchTarget {
    target: super::settings::HostTarget,
    signon_user: Option<String>,
    ccsid: Option<u32>,
}

async fn resolve_target_with_optional_credential(
    api: &Api,
    principal: &Principal,
    selection: super::settings::Selection,
    system_id: Identifier,
    want_stored_password: bool,
) -> Option<super::settings::HostTarget> {
    if want_stored_password {
        match super::settings::resolve_host_target(
            api,
            principal,
            selection.clone(),
            system_id.clone(),
            true,
        )
        .await
        {
            Ok(target) => Some(target),
            Err(ApiError::BadRequest | ApiError::Conflict) => {
                super::settings::resolve_host_target(api, principal, selection, system_id, false)
                    .await
                    .ok()
            }
            Err(_) => None,
        }
    } else {
        super::settings::resolve_host_target(api, principal, selection, system_id, false)
            .await
            .ok()
    }
}

async fn resolve_watch_target(
    api: &Api,
    principal: &Principal,
    selection: Option<serde_json::Value>,
    system_id: Identifier,
    want_stored_password: bool,
    want_signon_user: bool,
) -> Result<Option<ResolvedWatchTarget>, ApiError> {
    let actor = api.authority.actor(principal)?;
    if let Some(raw_selection) = selection {
        let scope = scope_from_selection_json(&raw_selection, &actor);
        let parsed: super::settings::Selection =
            serde_json::from_value(raw_selection).map_err(|_| ApiError::BadRequest)?;
        if let Some(target) = resolve_target_with_optional_credential(
            api,
            principal,
            parsed,
            system_id.clone(),
            want_stored_password,
        )
        .await
        {
            let (signon_user, ccsid) = match scope {
                Some(scope) => lookup_system_defaults(api, principal, scope, system_id).await,
                None => (None, None),
            };
            return Ok(Some(ResolvedWatchTarget {
                target,
                signon_user: want_signon_user.then_some(signon_user).flatten(),
                ccsid,
            }));
        }
        return Ok(None);
    }

    if let Some(target) = resolve_target_with_optional_credential(
        api,
        principal,
        super::settings::Selection::default(),
        system_id.clone(),
        want_stored_password,
    )
    .await
    {
        let (signon_user, ccsid) = lookup_system_defaults(
            api,
            principal,
            super::settings::personal_scope(&actor),
            system_id,
        )
        .await;
        return Ok(Some(ResolvedWatchTarget {
            target,
            signon_user: want_signon_user.then_some(signon_user).flatten(),
            ccsid,
        }));
    }

    if let Ok(shared_sel) = serde_json::from_value::<super::settings::Selection>(
        serde_json::json!({ "scope": "shared" }),
    ) && let Some(target) = resolve_target_with_optional_credential(
        api,
        principal,
        shared_sel,
        system_id.clone(),
        want_stored_password,
    )
    .await
    {
        let (signon_user, ccsid) = lookup_system_defaults(
            api,
            principal,
            crate::settings::Scope::Shared,
            system_id,
        )
        .await;
        return Ok(Some(ResolvedWatchTarget {
            target,
            signon_user: want_signon_user.then_some(signon_user).flatten(),
            ccsid,
        }));
    }

    Ok(None)
}

async fn list(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
) -> Result<Response, ApiError> {
    let principal = access.require()?;
    let actor = api.authority.actor(&principal)?;
    let editable = is_privileged(&actor);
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
    if !is_privileged(&actor) {
        return Err(ApiError::Forbidden);
    }
    let mut body: CreateWatchRequest = decode_with_limit(request, MAX_WATCH_BODY).await?;
    if body.name.trim().is_empty()
        || (body.kind == WatchKind::Dtaq && body.library.trim().is_empty())
    {
        return Err(ApiError::BadRequest);
    }
    let has_explicit_host = body
        .host
        .as_deref()
        .map(str::trim)
        .is_some_and(|s| !s.is_empty());
    let has_explicit_user = body
        .user
        .as_deref()
        .map(str::trim)
        .is_some_and(|s| !s.is_empty());
    let has_explicit_password = body.password.as_deref().is_some_and(|s| !s.is_empty());
    let mut resolved_host: Option<Host> = None;
    let mut tls_trust = None;
    let mut resolved_password: Option<Zeroizing<String>> = None;
    let mut system_ccsid: Option<u32> = None;

    if let Some(system_id) = body.system.clone()
        && (!has_explicit_host || body.tls.unwrap_or(false) || body.ccsid.is_none())
        && let Some(resolved) = resolve_watch_target(
            &api,
            &principal,
            body.selection.take(),
            system_id,
            !has_explicit_host && !has_explicit_password,
            !has_explicit_host && !has_explicit_user,
        )
        .await?
    {
        let target = resolved.target;
        system_ccsid = resolved.ccsid;
        if !has_explicit_host {
            resolved_host = Some(target.host);
            if body.tls.is_none() {
                body.tls = Some(matches!(
                    target.security,
                    super::settings::HostSecurity::Tls(_)
                ));
            }
            if !has_explicit_user
                && let Some(user) = resolved.signon_user
            {
                body.user = Some(user);
            }
            if !has_explicit_password
                && let Some(secret) = target.stored_password
                && let Ok(pw) = std::str::from_utf8(secret.as_bytes())
                && !pw.is_empty()
            {
                resolved_password = Some(Zeroizing::new(pw.to_owned()));
            }
        }
        if body.tls.unwrap_or(false)
            && let super::settings::HostSecurity::Tls(trust) = target.security
        {
            tls_trust = Some(trust);
        }
    }

    let mut resolved_webhook_secret: Option<Zeroizing<String>> = None;
    if let Some(raw_session_id) = body
        .session_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        && let Ok(session_id) = Identifier::new(raw_session_id)
        && let Ok(Some(secret)) =
            super::settings::resolve_webhook_secret(&api, &principal, session_id).await
        && let Ok(text) = std::str::from_utf8(secret.as_bytes())
        && !text.is_empty()
    {
        resolved_webhook_secret = Some(Zeroizing::new(text.to_owned()));
    }
    if let Some(env_name) = body
        .webhook_secret_env
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if !is_valid_webhook_secret_env(env_name) {
            return Err(ApiError::BadRequest);
        }
        if resolved_webhook_secret.is_none() {
            resolved_webhook_secret = std::env::var(env_name)
                .ok()
                .filter(|s| !s.is_empty())
                .map(Zeroizing::new);
        }
    }

    let extra_ca_der = api
        .settings
        .as_ref()
        .and_then(|settings| settings.host_trust_der());

    let row = api.watches.create_and_start(
        actor.clone(),
        Some(principal.grant()),
        body,
        resolved_host,
        tls_trust,
        resolved_password,
        system_ccsid,
        resolved_webhook_secret,
        extra_ca_der,
    )?;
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
    if !is_privileged(&actor) {
        return Err(ApiError::Forbidden);
    }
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
    if !is_privileged(&actor) {
        return Err(ApiError::Forbidden);
    }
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
    if !is_privileged(&actor) {
        return Err(ApiError::Forbidden);
    }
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
    use crate::authority::Authority;

    #[test]
    fn registry_creates_lists_pushes_events_and_deletes_watches() {
        let reg = Arc::new(Registry::default());
        let (row, _) = reg
            .create(
                Actor::Local,
                None,
                CreateWatchRequest {
                    kind: WatchKind::Dtaq,
                    ref_id: Some("ref-01".into()),
                    library: "QGPL".into(),
                    name: "MYDTAQ".into(),
                    label: None,
                    interval_ms: Some(3000),
                    ..Default::default()
                },
                None,
                None,
                None,
                None,
                None,
                None,
            )
            .unwrap();
        assert_eq!(row.label, "QGPL/MYDTAQ");
        assert_eq!(row.ref_id.as_deref(), Some("ref-01"));
        assert_eq!(row.undelivered, 0);
        assert_eq!(reg.list_for(&Actor::Local).len(), 1);

        reg.push_event(&row.id, "received entry".into());
        let (detail, events) = reg.get_for(&Actor::Local, &row.id).unwrap();
        assert_eq!(detail.event_count, 1);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].seq, 1);

        let stopped = reg.stop_for(&Actor::Local, &row.id).unwrap();
        assert_eq!(stopped.state, "stopped");

        let resumed = reg.resume_for(&Actor::Local, &row.id).unwrap();
        assert_eq!(resumed.state, "running");

        reg.delete_for(&Actor::Local, &row.id).unwrap();
        assert!(reg.list_for(&Actor::Local).is_empty());
    }

    #[test]
    fn missing_credentials_are_rejected_when_system_or_host_is_specified() {
        let reg = Arc::new(Registry::default());
        let sys: Identifier = serde_json::from_str("\"sys1\"").unwrap();
        assert!(matches!(
            reg.create(
                Actor::Local,
                None,
                CreateWatchRequest {
                    kind: WatchKind::Dtaq,
                    system: Some(sys),
                    library: "QGPL".into(),
                    name: "MYDTAQ".into(),
                    ..Default::default()
                },
                None,
                None,
                None,
                None,
                None,
                None,
            ),
            Err(ApiError::BadRequest)
        ));
        assert!(matches!(
            reg.create(
                Actor::Local,
                None,
                CreateWatchRequest {
                    kind: WatchKind::Dtaq,
                    host: Some("127.0.0.1".into()),
                    library: "QGPL".into(),
                    name: "MYDTAQ".into(),
                    ..Default::default()
                },
                None,
                None,
                None,
                None,
                None,
                None,
            ),
            Err(ApiError::BadRequest)
        ));
    }

    #[test]
    fn event_count_and_seq_increment_past_ring_buffer_cap() {
        let reg = Arc::new(Registry::default());
        let (row, _) = reg
            .create(
                Actor::Local,
                None,
                CreateWatchRequest {
                    kind: WatchKind::Msgq,
                    library: "QSYS".into(),
                    name: "QSYSOPR".into(),
                    ..Default::default()
                },
                None,
                None,
                None,
                None,
                None,
                None,
            )
            .unwrap();
        for i in 0..(MAX_WATCH_EVENTS + 5) {
            reg.push_event(&row.id, format!("msg {i}"));
        }
        let (detail, events) = reg.get_for(&Actor::Local, &row.id).unwrap();
        assert_eq!(detail.event_count, (MAX_WATCH_EVENTS + 5) as u64);
        assert_eq!(events.len(), MAX_WATCH_EVENTS);
        assert_eq!(events.first().unwrap().seq, 6);
        assert_eq!(events.last().unwrap().seq, (MAX_WATCH_EVENTS + 5) as u64);
    }

    #[test]
    fn retire_removes_only_matching_grants() {
        let auth1 = Authority::local().unwrap();
        let grant1 = auth1.local_principal().unwrap().grant();
        let auth2 = Authority::local().unwrap();
        let grant2 = auth2.local_principal().unwrap().grant();

        let reg = Arc::new(Registry::default());
        let (w1, _) = reg
            .create(
                Actor::Local,
                Some(grant1),
                CreateWatchRequest {
                    kind: WatchKind::Dtaq,
                    library: "QGPL".into(),
                    name: "Q1".into(),
                    ..Default::default()
                },
                None,
                None,
                None,
                None,
                None,
                None,
            )
            .unwrap();
        let (w2, _) = reg
            .create(
                Actor::Local,
                Some(grant2),
                CreateWatchRequest {
                    kind: WatchKind::Dtaq,
                    library: "QGPL".into(),
                    name: "Q2".into(),
                    ..Default::default()
                },
                None,
                None,
                None,
                None,
                None,
                None,
            )
            .unwrap();
        reg.retire(&[grant1]);
        assert!(matches!(reg.get_for(&Actor::Local, &w1.id), Err(ApiError::Missing)));
        assert!(reg.get_for(&Actor::Local, &w2.id).is_ok());
    }

    #[test]
    fn seen_keys_evicts_oldest_only() {
        let mut seen = SeenKeys::new(3);
        assert!(seen.insert("k1".into()));
        assert!(seen.insert("k2".into()));
        assert!(seen.insert("k3".into()));
        assert!(!seen.insert("k2".into()));
        // Inserting k4 should evict only k1, keeping k2 and k3.
        assert!(seen.insert("k4".into()));
        assert!(!seen.insert("k2".into()));
        assert!(!seen.insert("k3".into()));
        assert!(!seen.insert("k4".into()));
        assert!(seen.insert("k1".into()));
    }

    #[test]
    fn decode_dtaq_text_handles_ebcdic_and_utf8() {
        // EBCDIC CCSID 37 for "ABC" is 0xC1, 0xC2, 0xC3.
        assert_eq!(decode_dtaq_text(&[0xC1, 0xC2, 0xC3], 37).as_deref(), Some("ABC"));
        // UTF-8 CCSID 1208.
        assert_eq!(decode_dtaq_text(b"hello", 1208).as_deref(), Some("hello"));
    }

    #[test]
    fn resolve_ccsid_recognizes_utf8_aliases_and_ebcdic_system_fallback() {
        assert_eq!(resolve_ccsid(None, Some("utf8"), None), 1208);
        assert_eq!(resolve_ccsid(None, Some("UTF-8"), None), 1208);
        assert_eq!(resolve_ccsid(None, Some("cp37"), None), 37);
        assert_eq!(resolve_ccsid(Some(5035), Some("utf-8"), Some(930)), 5035);
        assert_eq!(resolve_ccsid(None, Some("ebcdic"), Some(930)), 930);
        assert_eq!(resolve_ccsid(None, Some("ebcdic"), None), 37);
        assert_eq!(resolve_ccsid(None, None, Some(5035)), 5035);
    }

    #[test]
    fn parse_webhook_url_supports_http_and_https_and_rejects_bad_headers() {
        let http = parse_webhook_url("http://127.0.0.1:8080/hook").unwrap();
        assert!(!http.https);
        assert_eq!(http.host, "127.0.0.1");
        assert_eq!(http.port, 8080);
        assert_eq!(http.path, "/hook");

        let https = parse_webhook_url("https://hooks.example.test/v1/notify").unwrap();
        assert!(https.https);
        assert_eq!(https.host, "hooks.example.test");
        assert_eq!(https.port, 443);
        assert_eq!(https.path, "/v1/notify");

        assert!(parse_webhook_url("ftp://example.test/hook").is_err());
        assert!(parse_webhook_url("file:///etc/passwd").is_err());
        assert!(parse_webhook_url("http://example.test\t/hook").is_err());
        assert!(parse_webhook_url("http://example.test/hook\x7f").is_err());
        assert!(parse_webhook_url("http://example.test/hook\x00").is_err());
        assert!(parse_webhook_url("http://user@example.test/hook").is_err());
        assert!(is_valid_header_name("X-Webhook-Secret"));
        assert!(!is_valid_header_name("Bad\r\nHeader"));
        assert!(!is_valid_header_name("Bad:Header"));
        assert!(is_valid_header_value("secret-123"));
        assert!(!is_valid_header_value("bad\r\nvalue"));
    }

    #[test]
    fn parse_webhook_url_handles_query_fragments_ports_and_authority_edges() {
        let query_only = parse_webhook_url("https://example.test?a=1").unwrap();
        assert!(query_only.https);
        assert_eq!(query_only.authority, "example.test");
        assert_eq!(query_only.host, "example.test");
        assert_eq!(query_only.port, 443);
        assert_eq!(query_only.path, "/?a=1");

        let with_query = parse_webhook_url("https://example.test/hook?a=1&b=2").unwrap();
        assert_eq!(with_query.path, "/hook?a=1&b=2");

        let root_only = parse_webhook_url("https://example.test").unwrap();
        assert_eq!(root_only.path, "/");

        let ipv6 = parse_webhook_url("http://[::1]:8080/hook").unwrap();
        assert_eq!(ipv6.host, "::1");
        assert_eq!(ipv6.port, 8080);
        assert_eq!(ipv6.path, "/hook");

        // Fragments must be rejected so they are never sent in HTTP/1.1 request-target.
        assert!(parse_webhook_url("https://example.test#frag").is_err());
        assert!(parse_webhook_url("https://example.test/hook#frag").is_err());
        assert!(parse_webhook_url("https://example.test?a=1#frag").is_err());

        // Backslash and non-ASCII bytes in authority must be rejected.
        assert!(parse_webhook_url("https://example.test\\evil/hook").is_err());
        assert!(parse_webhook_url("https://éxample.test/hook").is_err());

        // Malformed unbracketed colons / ports must be rejected.
        assert!(parse_webhook_url("http://example.test:8080:9090/hook").is_err());
        assert!(parse_webhook_url("http://::1/hook").is_err());
        assert!(parse_webhook_url("http://:8080/hook").is_err());
        assert!(parse_webhook_url("http://example.test:/hook").is_err());
        assert!(parse_webhook_url("http://example.test:0/hook").is_err());
    }

    #[test]
    fn build_webhook_tls_config_skips_empty_candidate_even_with_extra_ca() {
        const TEST_CA_1_PEM: &str = "\
-----BEGIN CERTIFICATE-----
MIIBfDCCASOgAwIBAgIUe0373AoVixlX4K9PAmlz8F9FuIQwCgYIKoZIzj0EAwIw
FDESMBAGA1UEAwwJdGVzdC1jYS0xMB4XDTI2MTIyOTA1MzAxMloXDTM2MTIyNjA1
MzAxMlowFDESMBAGA1UEAwwJdGVzdC1jYS0xMFkwEwYHKoZIzj0CAQYIKoZIzj0D
AQcDQgAEGuKU8ng/YoST0/oNhTWtgJroIZKIpMd/iVEmzUCloMUAXvBuouhNIYWi
RjjcSwESNb1SEC4fQhqQYgGDCR+5kKNTMFEwHQYDVR0OBBYEFFq9I4i0fK71tYTv
gKM2zyJJoiIPMB8GA1UdIwQYMBaAFFq9I4i0fK71tYTvgKM2zyJJoiIPMA8GA1Ud
EwEB/wQFMAMBAf8wCgYIKoZIzj0EAwIDRwAwRAIgJDhxbBC++xfTeThKgk+UQhbp
uzrn1OA+9QJBl7jYDAcCICx3fhE+plz53MM99CqSnRw15GfAQnRiYR3a9M+LeHVK
-----END CERTIFICATE-----";
        const TEST_CA_2_PEM: &str = "\
-----BEGIN CERTIFICATE-----
MIIBfDCCASOgAwIBAgIUXwpFtD4TRIJjPxl+vgCrk5gr43swCgYIKoZIzj0EAwIw
FDESMBAGA1UEAwwJdGVzdC1jYS0yMB4XDTI2MTIyOTA1MzAxMloXDTM2MTIyNjA1
MzAxMlowFDESMBAGA1UEAwwJdGVzdC1jYS0yMFkwEwYHKoZIzj0CAQYIKoZIzj0D
AQcDQgAEeCE/CySbjwlaBkhqdz+W9EYkXEKiCxVA/G5mG5t2eGk+QVvU5lGsaqJb
lmQUWxmjNa8OdxtUFrUP4TaakrXcdaNTMFEwHQYDVR0OBBYEFADMwBdOJTT9RBup
5YJBYbOTwraGMB8GA1UdIwQYMBaAFADMwBdOJTT9RBup5YJBYbOTwraGMA8GA1Ud
EwEB/wQFMAMBAf8wCgYIKoZIzj0EAwIDRwAwRAIgA7vHFlkU7kv+TOzBRwCjalNC
fNitLkljaLUYq2HEBc4CICpkOS0BmVZX8S5WWXqixUmvkHbtg/bWs0mBvTcFF8Zy
-----END CERTIFICATE-----";

        let extra_der = parse_pem_certs(TEST_CA_1_PEM).pop().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let empty_path = dir.path().join("empty.pem");
        let valid_path = dir.path().join("system.pem");
        std::fs::write(&empty_path, "not a certificate\n").unwrap();
        std::fs::write(&valid_path, TEST_CA_2_PEM).unwrap();

        let candidates = vec![
            empty_path.to_string_lossy().into_owned(),
            valid_path.to_string_lossy().into_owned(),
        ];
        // With extra_ca_der already loaded, an empty/unparseable first candidate
        // must not cause an early break before loading the fallback system bundle.
        let roots = load_webhook_root_store(Some(extra_der.as_ref()), &candidates);
        assert_eq!(roots.len(), 2);
        assert!(build_webhook_tls_config_from_candidates(Some(extra_der.as_ref()), &candidates).is_ok());

        // When neither extra_ca_der nor any candidate yields a cert, config fails.
        assert!(build_webhook_tls_config_from_candidates(None, &candidates[..1]).is_err());
    }

    #[test]
    fn webhook_secret_env_and_url_are_validated_at_creation() {
        assert!(is_valid_webhook_secret_env("MY_WEBHOOK_TOKEN"));
        assert!(is_valid_webhook_secret_env("_hook_secret_1"));
        assert!(!is_valid_webhook_secret_env(""));
        assert!(!is_valid_webhook_secret_env("1BAD"));
        assert!(!is_valid_webhook_secret_env("BAD-NAME"));
        assert!(!is_valid_webhook_secret_env(&"A".repeat(129)));
        for reserved in [
            "TS5250_STATE_KEY",
            "RS5250_STATE_KEY",
            "RS5250_BEARER",
            "TS5250_BEARER",
            "RS5250_API_TOKEN",
            "TS5250_API_TOKEN",
            "rs5250_bearer",
            "Ts5250_State_Key",
        ] {
            assert!(!is_valid_webhook_secret_env(reserved), "{reserved}");
        }

        let reg = Arc::new(Registry::default());
        assert!(matches!(
            reg.create(
                Actor::Local,
                None,
                CreateWatchRequest {
                    kind: WatchKind::Dtaq,
                    library: "QGPL".into(),
                    name: "MYDTAQ".into(),
                    webhook_url: Some("file:///etc/passwd".into()),
                    ..Default::default()
                },
                None,
                None,
                None,
                None,
                None,
                None,
            ),
            Err(ApiError::BadRequest)
        ));
        assert!(matches!(
            reg.create(
                Actor::Local,
                None,
                CreateWatchRequest {
                    kind: WatchKind::Dtaq,
                    library: "QGPL".into(),
                    name: "MYDTAQ".into(),
                    webhook_url: Some("http://127.0.0.1:8080/hook\x09extra".into()),
                    ..Default::default()
                },
                None,
                None,
                None,
                None,
                None,
                None,
            ),
            Err(ApiError::BadRequest)
        ));
        assert!(matches!(
            reg.create(
                Actor::Local,
                None,
                CreateWatchRequest {
                    kind: WatchKind::Dtaq,
                    library: "QGPL".into(),
                    name: "MYDTAQ".into(),
                    webhook_url: Some("http://127.0.0.1:8080/hook".into()),
                    webhook_secret_env: Some("RS5250_API_TOKEN".into()),
                    ..Default::default()
                },
                None,
                None,
                None,
                None,
                None,
                None,
            ),
            Err(ApiError::BadRequest)
        ));
    }

    #[test]
    fn deliver_webhook_sends_secret_header_retries_and_tracks_undelivered() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use tokio::net::TcpListener;

        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                // 1) Server fails first attempt with 500, succeeds second attempt with 200.
                let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
                let addr = listener.local_addr().unwrap();
                let attempts = Arc::new(AtomicUsize::new(0));
                let captured = Arc::new(Mutex::new(String::new()));
                let attempts_srv = attempts.clone();
                let captured_srv = captured.clone();
                let srv = tokio::spawn(async move {
                    for _ in 0..2 {
                        let (mut sock, _) = listener.accept().await.unwrap();
                        let mut buf = vec![0u8; 2048];
                        let n = sock.read(&mut buf).await.unwrap();
                        *captured_srv.lock().unwrap() =
                            String::from_utf8_lossy(&buf[..n]).into_owned();
                        let count = attempts_srv.fetch_add(1, Ordering::SeqCst);
                        let resp = if count == 0 {
                            b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\n\r\n"
                                .as_slice()
                        } else {
                            b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n".as_slice()
                        };
                        sock.write_all(resp).await.unwrap();
                    }
                });

                let cfg = WebhookConfig {
                    url: format!("http://{addr}/notify"),
                    secret_header: "X-Custom-Token".to_owned(),
                    secret: Some(Zeroizing::new("s3cr3t-token".to_owned())),
                    timeout: Duration::from_secs(2),
                    max_attempts: 2,
                    extra_ca_der: None,
                };
                deliver_webhook(&cfg, &serde_json::json!({"ok": true}))
                    .await
                    .unwrap();
                srv.await.unwrap();
                assert_eq!(attempts.load(Ordering::SeqCst), 2);
                let req_text = captured.lock().unwrap().clone();
                assert!(req_text.contains("X-Custom-Token: s3cr3t-token\r\n"));

                // 2) Exhausted retries return Err and increment undelivered.
                let fail_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
                let fail_addr = fail_listener.local_addr().unwrap();
                let fail_srv = tokio::spawn(async move {
                    let (mut sock, _) = fail_listener.accept().await.unwrap();
                    let mut buf = [0u8; 1024];
                    let _ = sock.read(&mut buf).await;
                    let _ = sock
                        .write_all(b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\n\r\n")
                        .await;
                });
                let fail_cfg = WebhookConfig {
                    url: format!("http://{fail_addr}/notify"),
                    secret_header: "X-Webhook-Secret".to_owned(),
                    secret: None,
                    timeout: Duration::from_secs(2),
                    max_attempts: 1,
                    extra_ca_der: None,
                };
                assert!(
                    deliver_webhook(&fail_cfg, &serde_json::json!({"ok": false}))
                        .await
                        .is_err()
                );
                fail_srv.await.unwrap();
            });
    }

    #[test]
    fn encode_base64_and_poll_config_flag_support_base64_encoding() {
        assert_eq!(encode_base64(b""), "");
        assert_eq!(encode_base64(b"f"), "Zg==");
        assert_eq!(encode_base64(b"fo"), "Zm8=");
        assert_eq!(encode_base64(b"foo"), "Zm9v");
        assert_eq!(encode_base64(&[0xC1, 0xC2, 0xC3]), "wcLD");

        let reg = Arc::new(Registry::default());
        let (_row, cfg) = reg
            .create(
                Actor::Local,
                None,
                CreateWatchRequest {
                    kind: WatchKind::Dtaq,
                    host: Some("127.0.0.1".into()),
                    user: Some("USER1".into()),
                    password: Some("SECRET".into()),
                    library: "QGPL".into(),
                    name: "MYDTAQ".into(),
                    encoding: Some(" BASE64 ".into()),
                    ..Default::default()
                },
                None,
                None,
                None,
                None,
                None,
                None,
            )
            .unwrap();
        assert!(cfg.unwrap().base64);

        let (_row2, cfg2) = reg
            .create(
                Actor::Local,
                None,
                CreateWatchRequest {
                    kind: WatchKind::Dtaq,
                    host: Some("127.0.0.1".into()),
                    user: Some("USER1".into()),
                    password: Some("SECRET".into()),
                    library: "QGPL".into(),
                    name: "MYDTAQ2".into(),
                    encoding: Some("utf-8".into()),
                    ..Default::default()
                },
                None,
                None,
                None,
                None,
                None,
                None,
            )
            .unwrap();
        assert!(!cfg2.unwrap().base64);
    }

    #[test]
    fn resolve_msgq_watch_target_allows_special_values_and_maps_sysopr() {
        assert_eq!(
            resolve_msgq_watch_target("*libl", "*sysopr"),
            Some(("*LIBL".into(), "QSYSOPR".into()))
        );
        assert_eq!(
            resolve_msgq_watch_target("*CURLIB", "MYMSGQ"),
            Some(("*CURLIB".into(), "MYMSGQ".into()))
        );
        assert_eq!(
            resolve_msgq_watch_target("QSYS", "QSYSOPR"),
            Some(("QSYS".into(), "QSYSOPR".into()))
        );
        assert_eq!(resolve_msgq_watch_target("*INVALID", "QSYSOPR"), None);
        assert_eq!(resolve_msgq_watch_target("QSYS", "*INVALID"), None);
    }

    #[test]
    fn utf8_watch_separates_ebcdic_name_ccsid_from_utf8_decode_ccsid() {
        let reg = Arc::new(Registry::default());

        // encoding: "utf-8" with no system_ccsid -> name_ccsid falls back to 37 (valid for DataQueueOptions),
        // decode_ccsid is 1208.
        let (_row, cfg) = reg
            .create(
                Actor::Local,
                None,
                CreateWatchRequest {
                    kind: WatchKind::Dtaq,
                    host: Some("127.0.0.1".into()),
                    user: Some("USER1".into()),
                    password: Some("SECRET".into()),
                    library: "QGPL".into(),
                    name: "UTF8Q".into(),
                    encoding: Some("utf-8".into()),
                    ..Default::default()
                },
                None,
                None,
                None,
                None,
                None,
                None,
            )
            .unwrap();
        let cfg = cfg.expect("poll config");
        assert_eq!(cfg.decode_ccsid, 1208);
        assert_eq!(cfg.name_ccsid, DEFAULT_DTAQ_CCSID);
        assert!(DataQueueOptions::new(cfg.name_ccsid).is_ok());

        // Explicit ccsid: 1208 with EBCDIC system_ccsid (5035) -> name_ccsid uses 5035, decode_ccsid is 1208.
        let (_row2, cfg2) = reg
            .create(
                Actor::Local,
                None,
                CreateWatchRequest {
                    kind: WatchKind::Dtaq,
                    host: Some("127.0.0.1".into()),
                    user: Some("USER1".into()),
                    password: Some("SECRET".into()),
                    library: "QGPL".into(),
                    name: "UTF8Q2".into(),
                    ccsid: Some(1208),
                    ..Default::default()
                },
                None,
                None,
                None,
                Some(5035),
                None,
                None,
            )
            .unwrap();
        let cfg2 = cfg2.expect("poll config");
        assert_eq!(cfg2.decode_ccsid, 1208);
        assert_eq!(cfg2.name_ccsid, 5035);
        assert!(DataQueueOptions::new(cfg2.name_ccsid).is_ok());

        // Non-EBCDIC system_ccsid (1208) is rejected by DataQueueOptions and falls back to DEFAULT_DTAQ_CCSID.
        let (_row3, cfg3) = reg
            .create(
                Actor::Local,
                None,
                CreateWatchRequest {
                    kind: WatchKind::Dtaq,
                    host: Some("127.0.0.1".into()),
                    user: Some("USER1".into()),
                    password: Some("SECRET".into()),
                    library: "QGPL".into(),
                    name: "UTF8Q3".into(),
                    ccsid: Some(1208),
                    ..Default::default()
                },
                None,
                None,
                None,
                Some(1208),
                None,
                None,
            )
            .unwrap();
        let cfg3 = cfg3.expect("poll config");
        assert_eq!(cfg3.decode_ccsid, 1208);
        assert_eq!(cfg3.name_ccsid, DEFAULT_DTAQ_CCSID);
        assert!(DataQueueOptions::new(cfg3.name_ccsid).is_ok());
    }

    #[test]
    fn send_http_post_handles_fragmented_status_line() {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                let (mut client, mut server) = tokio::io::duplex(64);
                let srv = tokio::spawn(async move {
                    let mut req = [0u8; 128];
                    let _ = server.read(&mut req).await;
                    server.write_all(b"HTTP/1.1 ").await.unwrap();
                    server.flush().await.unwrap();
                    tokio::task::yield_now().await;
                    server.write_all(b"204 No Content\r\n\r\n").await.unwrap();
                    server.flush().await.unwrap();
                });
                let res = send_http_post(
                    &mut client,
                    b"POST /hook HTTP/1.1\r\nHost: localhost\r\nContent-Length: 2\r\n\r\n",
                    b"{}",
                )
                .await;
                assert!(res.is_ok());
                srv.await.unwrap();
            });
    }
}
