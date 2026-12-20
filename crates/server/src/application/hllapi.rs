//! Native HLLAPI / EHLLAPI HTTP bridge (`POST /api/hllapi`).
//!
//! Enforces existing `Authority` / `Principal` ownership boundaries, projects only masked
//! `PublicScreen` cells (never exposing hidden/password field bytes), and routes all key/AID
//! edits through the single native `ts5250-tn5250` `Interaction` pipeline.

use super::{Api, access::Access, decode_with_limit, json};
use crate::{
    authority::Principal,
    settings::Actor,
    terminal::{DisplayProtocol, Publication, RegisteredTerminal, SavedAction},
};
use axum::{
    Extension, Router,
    extract::{Request, State as AxumState},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::post,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use ts5250_tn5250::{
    aid_keys::AidKey,
    datastream::input::{InputAction, InputKey},
    screen::{
        attributes::Color,
        field::{FieldSpec, Shift},
        limits::ScreenLimits,
        model::{PublicContent, PublicScreen},
    },
    session::{conversation::DisplayUpdate, interaction::Interaction},
};

const MAX_HLLAPI_BODY: usize = 256 * 1024;
const WAIT_TIMEOUT: Duration = Duration::from_secs(2);
const WAIT_POLL: Duration = Duration::from_millis(50);
const MAX_PAUSE_UNITS: i32 = 10; // 10 half-seconds = 5s max bound per HTTP call

// Standard EHLLAPI function numbers
const HF_CONNECT_PS: i32 = 1;
const HF_DISCONNECT_PS: i32 = 2;
const HF_SEND_KEY: i32 = 3;
const HF_WAIT: i32 = 4;
const HF_COPY_PS: i32 = 5;
const HF_SEARCH_PS: i32 = 6;
const HF_QUERY_CURSOR_LOC: i32 = 7;
const HF_COPY_PS_TO_STR: i32 = 8;
const HF_SET_SESSION_PARMS: i32 = 9;
const HF_QUERY_SESSIONS: i32 = 10;
const HF_RESERVE: i32 = 11;
const HF_RELEASE: i32 = 12;
const HF_COPY_OIA: i32 = 13;
const HF_QUERY_FIELD_ATTR: i32 = 14;
const HF_COPY_STR_TO_PS: i32 = 15;
const HF_PAUSE: i32 = 18;
const HF_QUERY_SYSTEM: i32 = 20;
const HF_RESET_SYSTEM: i32 = 21;
const HF_QUERY_SESSION_STATUS: i32 = 22;
const HF_START_HOST_NOTIFY: i32 = 23;
const HF_QUERY_HOST_UPDATE: i32 = 24;
const HF_STOP_HOST_NOTIFY: i32 = 25;
const HF_SEARCH_FIELD: i32 = 30;
const HF_FIND_FIELD_POS: i32 = 31;
const HF_FIND_FIELD_LEN: i32 = 32;
const HF_COPY_STR_TO_FIELD: i32 = 33;
const HF_COPY_FIELD_TO_STR: i32 = 34;
const HF_SET_CURSOR: i32 = 40;

// Standard EHLLAPI return codes
const HRC_OK: i32 = 0;
const HRC_NOT_CONNECTED: i32 = 1;
const HRC_PARAMETER_ERROR: i32 = 2;
const HRC_TIMEOUT: i32 = 4;
const HRC_INPUT_INHIBITED: i32 = 5;
const HRC_TRUNCATED: i32 = 6;
const HRC_SYSTEM_ERROR: i32 = 9;
const HRC_FUNCTION_UNAVAILABLE: i32 = 10;
const HRC_HOST_PS_UPDATED: i32 = 21;
const HRC_STRING_NOT_FOUND: i32 = 24;
const HRC_NO_FIELD: i32 = 24;
const HRC_NO_HOST_UPDATE: i32 = 24;
const HRC_HOST_EVENT: i32 = 26;

#[derive(Default)]
pub(super) struct State {
    users: Mutex<HashMap<String, UserState>>,
}

#[derive(Default)]
struct UserState {
    active: Option<char>,
    connections: HashMap<char, Connection>,
    parms: SessionParms,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct SessionParms {
    search_all: bool,
    search_forward: bool,
    wait_mode: WaitMode,
    interruptible_pause: bool,
    wait_timeout_secs: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WaitMode {
    Timed,
    Long,
    NoWait,
}

impl Default for SessionParms {
    fn default() -> Self {
        Self {
            search_all: true,
            search_forward: true,
            wait_mode: WaitMode::Timed,
            interruptible_pause: false,
            wait_timeout_secs: WAIT_TIMEOUT.as_secs(),
        }
    }
}

#[derive(Clone)]
struct Connection {
    handle: String,
    /// 1-based logical cursor position (`1..=rows*cols`).
    cursor: usize,
    /// True only when `HF_SET_CURSOR` requested an explicit cursor move not yet sent.
    cursor_dirty: bool,
    reserved: bool,
    notify_version: Option<u64>,
}

impl State {
    pub(super) fn clear_all(&self) {
        if let Ok(mut guard) = self.users.lock() {
            guard.clear();
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct HllapiRequest {
    function: i32,
    data_b64: String,
    length: i32,
    pos: i32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct HllapiResponse {
    rc: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    data_b64: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    length: Option<i32>,
}

impl HllapiResponse {
    fn code(rc: i32) -> Self {
        Self {
            rc,
            data_b64: None,
            length: None,
        }
    }

    fn bytes(data: &[u8]) -> Self {
        Self {
            rc: HRC_OK,
            data_b64: Some(b64_encode(data)),
            length: Some(data.len() as i32),
        }
    }

    fn with_length(length: i32) -> Self {
        Self {
            rc: HRC_OK,
            data_b64: None,
            length: Some(length),
        }
    }

    fn code_bytes(rc: i32, data: &[u8]) -> Self {
        Self {
            rc,
            data_b64: Some(b64_encode(data)),
            length: Some(data.len() as i32),
        }
    }
}

pub(super) fn routes(api: Api) -> Router {
    Router::new()
        .route("/hllapi", post(call))
        .with_state(api)
}

fn user_key(api: &Api, principal: &Principal) -> Option<String> {
    let actor = api.authority.actor(principal).ok()?;
    Some(match actor {
        Actor::Local => "local".to_owned(),
        Actor::Administrator(id) => format!("admin:{}", id.as_str()),
        Actor::User(id) => format!("user:{}", id.as_str()),
    })
}

async fn call(
    AxumState(api): AxumState<Api>,
    Extension(access): Extension<Access>,
    request: Request,
) -> Response {
    let actor = match access.require() {
        Ok(actor) => actor,
        Err(error) => return error.into_response(),
    };
    let req: HllapiRequest = match decode_with_limit(request, MAX_HLLAPI_BODY).await {
        Ok(req) => req,
        Err(error) => return error.into_response(),
    };
    let Some(owner_key) = user_key(&api, &actor) else {
        return json(StatusCode::OK, HllapiResponse::code(HRC_SYSTEM_ERROR));
    };
    let Some(input_bytes) = b64_decode(&req.data_b64) else {
        return json(StatusCode::OK, HllapiResponse::code(HRC_PARAMETER_ERROR));
    };

    let reply = dispatch(&api, &actor, &owner_key, &req, &input_bytes).await;
    json(StatusCode::OK, reply)
}

fn visible_tn5250_entries(api: &Api, actor: &Principal) -> Result<Vec<Arc<RegisteredTerminal>>, ()> {
    let listed = api.terminals.list(&api.authority, actor).map_err(|_| ())?;
    Ok(listed
        .entries
        .into_iter()
        .filter(|entry| entry.protocol() == DisplayProtocol::Tn5250)
        .take(26)
        .collect())
}

fn active_connection(state: &State, owner_key: &str) -> Option<(char, Connection)> {
    let guard = state.users.lock().ok()?;
    let user = guard.get(owner_key)?;
    let ps = user.active?;
    let conn = user.connections.get(&ps)?.clone();
    Some((ps, conn))
}

fn user_parms(state: &State, owner_key: &str) -> SessionParms {
    state
        .users
        .lock()
        .ok()
        .and_then(|guard| guard.get(owner_key).map(|u| u.parms.clone()))
        .unwrap_or_default()
}

fn current_display(entry: &RegisteredTerminal) -> Option<(Arc<DisplayUpdate>, u64)> {
    match entry.publication().ok()? {
        Some(Publication::Open(_, Some((display, version)), _)) => Some((display, version)),
        _ => None,
    }
}

/// Project only masked `PublicScreen` cells into flat cell characters (`rows * cols` slots).
/// `PublicContent::Trail` is represented as `None` so cell indexing stays exact while string
/// extraction skips trail placeholders instead of inserting extra spaces.
/// Non-display (password) cells are already masked to `PublicContent::Blank` by `Screen::snapshot`.
fn masked_ps_screen(
    display: &DisplayUpdate,
) -> Option<(PublicScreen, usize, usize, Vec<Option<char>>)> {
    let screen = display.screen.snapshot(&ScreenLimits::default()).ok()?;
    let geom = screen.geometry();
    let rows = geom.rows();
    let cols = geom.cols();
    let mut chars = Vec::with_capacity(rows * cols);
    for cell in screen.cells() {
        let ch = match cell.content {
            PublicContent::Glyph { ch, .. } => Some(ch),
            PublicContent::Trail => None,
            PublicContent::Blank
            | PublicContent::Null
            | PublicContent::Attribute
            | PublicContent::ShiftOut
            | PublicContent::ShiftIn
            | PublicContent::Control(_) => Some(' '),
        };
        chars.push(ch);
    }
    Some((screen, rows, cols, chars))
}

fn masked_ps_text(display: &DisplayUpdate) -> Option<(usize, usize, Vec<Option<char>>)> {
    let (_, rows, cols, chars) = masked_ps_screen(display)?;
    Some((rows, cols, chars))
}

fn cells_to_string(cells: &[Option<char>]) -> String {
    cells.iter().flatten().copied().collect()
}

async fn dispatch(
    api: &Api,
    actor: &Principal,
    owner_key: &str,
    req: &HllapiRequest,
    input: &[u8],
) -> HllapiResponse {
    match req.function {
        HF_QUERY_SESSIONS => {
            let Ok(entries) = visible_tn5250_entries(api, actor) else {
                return HllapiResponse::code(HRC_SYSTEM_ERROR);
            };
            let mut out = Vec::with_capacity(entries.len() * 12);
            for (idx, _) in entries.iter().enumerate() {
                let ps = (b'A' + idx as u8) as u8;
                // 12-byte fixed session record: [ps, ' ' x 8, 'H', ' ', ' ']
                let mut rec = [b' '; 12];
                rec[0] = ps;
                rec[9] = b'H';
                out.extend_from_slice(&rec);
            }
            HllapiResponse::bytes(&out)
        }
        HF_CONNECT_PS => {
            let Some(&raw_ps) = input.first() else {
                return HllapiResponse::code(HRC_PARAMETER_ERROR);
            };
            let ps = (raw_ps as char).to_ascii_uppercase();
            if !ps.is_ascii_uppercase() {
                return HllapiResponse::code(HRC_PARAMETER_ERROR);
            }
            let idx = (ps as u8 - b'A') as usize;
            let Ok(entries) = visible_tn5250_entries(api, actor) else {
                return HllapiResponse::code(HRC_SYSTEM_ERROR);
            };
            let Some(entry) = entries.get(idx) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let initial_cursor = current_display(entry)
                .map(|(d, _)| d.status.cursor.saturating_add(1))
                .unwrap_or(1);
            let Ok(mut guard) = api.hllapi.users.lock() else {
                return HllapiResponse::code(HRC_SYSTEM_ERROR);
            };
            let user = guard.entry(owner_key.to_owned()).or_default();
            user.connections.insert(
                ps,
                Connection {
                    handle: entry.handle().to_owned(),
                    cursor: initial_cursor,
                    cursor_dirty: false,
                    reserved: false,
                    notify_version: None,
                },
            );
            user.active = Some(ps);
            HllapiResponse::code(HRC_OK)
        }
        HF_DISCONNECT_PS => {
            let Ok(mut guard) = api.hllapi.users.lock() else {
                return HllapiResponse::code(HRC_SYSTEM_ERROR);
            };
            let Some(user) = guard.get_mut(owner_key) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Some(ps) = user.active.take() else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            user.connections.remove(&ps);
            HllapiResponse::code(HRC_OK)
        }
        HF_RESET_SYSTEM => {
            if let Ok(mut guard) = api.hllapi.users.lock() {
                guard.remove(owner_key);
            }
            HllapiResponse::code(HRC_OK)
        }
        HF_QUERY_SESSION_STATUS => {
            let Some((ps, conn)) = active_connection(&api.hllapi, owner_key) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Ok(entry) = api.terminals.find(&api.authority, actor, &conn.handle) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Some((display, _)) = current_display(&entry) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Some((rows, cols, _)) = masked_ps_text(&display) else {
                return HllapiResponse::code(HRC_SYSTEM_ERROR);
            };
            // 18-byte fixed record: [ps, 0 x 11, rows u16 LE, cols u16 LE, 0, 0]
            let mut rec = [0u8; 18];
            rec[0] = ps as u8;
            rec[12..14].copy_from_slice(&(rows as u16).to_le_bytes());
            rec[14..16].copy_from_slice(&(cols as u16).to_le_bytes());
            HllapiResponse::bytes(&rec)
        }
        HF_COPY_PS => {
            let Some((_, conn)) = active_connection(&api.hllapi, owner_key) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Ok(entry) = api.terminals.find(&api.authority, actor, &conn.handle) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Some((display, _)) = current_display(&entry) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Some((_, _, chars)) = masked_ps_text(&display) else {
                return HllapiResponse::code(HRC_SYSTEM_ERROR);
            };
            let text = cells_to_string(&chars);
            HllapiResponse::bytes(text.as_bytes())
        }
        HF_COPY_PS_TO_STR => {
            let Some((_, conn)) = active_connection(&api.hllapi, owner_key) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Ok(entry) = api.terminals.find(&api.authority, actor, &conn.handle) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Some((display, _)) = current_display(&entry) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Some((_, _, chars)) = masked_ps_text(&display) else {
                return HllapiResponse::code(HRC_SYSTEM_ERROR);
            };
            if req.pos < 1 || req.length <= 0 {
                return HllapiResponse::code(HRC_PARAMETER_ERROR);
            }
            let start = (req.pos - 1) as usize;
            let count = req.length as usize;
            if start >= chars.len() {
                return HllapiResponse::code(HRC_PARAMETER_ERROR);
            }
            let end = start.saturating_add(count).min(chars.len());
            let slice = cells_to_string(&chars[start..end]);
            HllapiResponse::bytes(slice.as_bytes())
        }
        HF_QUERY_CURSOR_LOC => {
            let Some((_, conn)) = active_connection(&api.hllapi, owner_key) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Ok(entry) = api.terminals.find(&api.authority, actor, &conn.handle) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Some((display, _)) = current_display(&entry) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            HllapiResponse::with_length(display.status.cursor.saturating_add(1) as i32)
        }
        HF_SET_CURSOR => {
            let Some((ps, conn)) = active_connection(&api.hllapi, owner_key) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Ok(entry) = api.terminals.find(&api.authority, actor, &conn.handle) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Some((display, _)) = current_display(&entry) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Some((rows, cols, _)) = masked_ps_text(&display) else {
                return HllapiResponse::code(HRC_SYSTEM_ERROR);
            };
            let total = rows * cols;
            if req.pos < 1 || (req.pos as usize) > total {
                return HllapiResponse::code(HRC_PARAMETER_ERROR);
            }
            if let Ok(mut guard) = api.hllapi.users.lock()
                && let Some(user) = guard.get_mut(owner_key)
                && let Some(slot) = user.connections.get_mut(&ps)
            {
                slot.cursor = req.pos as usize;
                slot.cursor_dirty = true;
            }
            HllapiResponse::code(HRC_OK)
        }
        HF_WAIT => {
            let Some((_, conn)) = active_connection(&api.hllapi, owner_key) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Ok(entry) = api.terminals.find(&api.authority, actor, &conn.handle) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let parms = user_parms(&api.hllapi, owner_key);
            let timeout = match parms.wait_mode {
                WaitMode::NoWait => Duration::ZERO,
                WaitMode::Timed | WaitMode::Long => {
                    Duration::from_secs(parms.wait_timeout_secs.clamp(1, 30))
                }
            };
            let deadline = Instant::now() + timeout;
            loop {
                let Some((display, _)) = current_display(&entry) else {
                    return HllapiResponse::code(HRC_NOT_CONNECTED);
                };
                if !display.status.locked {
                    return HllapiResponse::code(HRC_OK);
                }
                if Instant::now() >= deadline {
                    return HllapiResponse::code(HRC_TIMEOUT);
                }
                tokio::time::sleep(WAIT_POLL).await;
            }
        }
        HF_SEARCH_PS => {
            let Some((_, conn)) = active_connection(&api.hllapi, owner_key) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Ok(entry) = api.terminals.find(&api.authority, actor, &conn.handle) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Some((display, _)) = current_display(&entry) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Some((_, _, chars)) = masked_ps_text(&display) else {
                return HllapiResponse::code(HRC_SYSTEM_ERROR);
            };
            let Ok(needle_str) = std::str::from_utf8(input) else {
                return HllapiResponse::code(HRC_PARAMETER_ERROR);
            };
            let needle: Vec<char> = needle_str.chars().collect();
            if needle.is_empty() {
                return HllapiResponse::code(HRC_PARAMETER_ERROR);
            }
            let parms = user_parms(&api.hllapi, owner_key);
            let start_pos = if parms.search_all {
                if parms.search_forward { 1 } else { chars.len() }
            } else {
                if req.pos < 1 || (req.pos as usize) > chars.len() {
                    return HllapiResponse::code(HRC_PARAMETER_ERROR);
                }
                req.pos as usize
            };
            match search_ps_chars(&chars, &needle, start_pos, parms.search_forward) {
                Some(found_1based) => HllapiResponse::with_length(found_1based as i32),
                None => HllapiResponse::code(HRC_STRING_NOT_FOUND),
            }
        }
        HF_SET_SESSION_PARMS => {
            let Ok(text) = std::str::from_utf8(input) else {
                return HllapiResponse::code(HRC_PARAMETER_ERROR);
            };
            let Ok(mut guard) = api.hllapi.users.lock() else {
                return HllapiResponse::code(HRC_SYSTEM_ERROR);
            };
            let user = guard.entry(owner_key.to_owned()).or_default();
            match apply_session_parms(&mut user.parms, text) {
                Ok(applied) => HllapiResponse::with_length(applied as i32),
                Err(()) => HllapiResponse::code(HRC_PARAMETER_ERROR),
            }
        }
        HF_RESERVE => {
            let Some((ps, conn)) = active_connection(&api.hllapi, owner_key) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            if api.terminals.find(&api.authority, actor, &conn.handle).is_err() {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            }
            if let Ok(mut guard) = api.hllapi.users.lock()
                && let Some(user) = guard.get_mut(owner_key)
                && let Some(slot) = user.connections.get_mut(&ps)
            {
                slot.reserved = true;
            }
            HllapiResponse::code(HRC_OK)
        }
        HF_RELEASE => {
            let Some((ps, conn)) = active_connection(&api.hllapi, owner_key) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            if api.terminals.find(&api.authority, actor, &conn.handle).is_err() {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            }
            if let Ok(mut guard) = api.hllapi.users.lock()
                && let Some(user) = guard.get_mut(owner_key)
                && let Some(slot) = user.connections.get_mut(&ps)
            {
                slot.reserved = false;
            }
            HllapiResponse::code(HRC_OK)
        }
        HF_COPY_OIA => {
            let Some((_, conn)) = active_connection(&api.hllapi, owner_key) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Ok(entry) = api.terminals.find(&api.authority, actor, &conn.handle) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Some((display, _)) = current_display(&entry) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Some((_, cols, _)) = masked_ps_text(&display) else {
                return HllapiResponse::code(HRC_SYSTEM_ERROR);
            };
            let oia = build_oia(&display.status, cols);
            HllapiResponse::bytes(&oia)
        }
        HF_QUERY_FIELD_ATTR => {
            let Some((_, conn)) = active_connection(&api.hllapi, owner_key) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Ok(entry) = api.terminals.find(&api.authority, actor, &conn.handle) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Some((display, _)) = current_display(&entry) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Some((screen, rows, cols, _)) = masked_ps_screen(&display) else {
                return HllapiResponse::code(HRC_SYSTEM_ERROR);
            };
            let total = rows * cols;
            if req.pos < 1 || (req.pos as usize) > total {
                return HllapiResponse::code(HRC_PARAMETER_ERROR);
            }
            let zero = (req.pos - 1) as usize;
            let Some(field) = screen
                .fields()
                .iter()
                .find(|f| field_contains(f, zero, total))
            else {
                return HllapiResponse::code(HRC_NO_FIELD);
            };
            let attr = encode_field_attr(field);
            HllapiResponse {
                rc: HRC_OK,
                data_b64: Some(b64_encode(&[attr])),
                length: Some(i32::from(attr)),
            }
        }
        HF_COPY_STR_TO_PS => {
            let Some((ps, conn)) = active_connection(&api.hllapi, owner_key) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Ok(entry) = api.terminals.find(&api.authority, actor, &conn.handle) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Some((display, version)) = current_display(&entry) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Some((rows, cols, _)) = masked_ps_text(&display) else {
                return HllapiResponse::code(HRC_SYSTEM_ERROR);
            };
            let total = rows * cols;
            if req.pos < 1 || (req.pos as usize) > total || cols == 0 {
                return HllapiResponse::code(HRC_PARAMETER_ERROR);
            }
            let Ok(text) = std::str::from_utf8(input) else {
                return HllapiResponse::code(HRC_PARAMETER_ERROR);
            };
            if text.chars().any(char::is_control) {
                return HllapiResponse::code(HRC_PARAMETER_ERROR);
            }
            if text.is_empty() {
                return HllapiResponse::code(HRC_OK);
            }
            let zero = (req.pos - 1) as usize;
            let mut steps = Vec::with_capacity(text.chars().count() + 1);
            steps.push(Interaction::Input(InputAction::MoveTo {
                row: zero / cols,
                column: zero % cols,
            }));
            for ch in text.chars() {
                steps.push(Interaction::Input(InputAction::Character(ch)));
            }
            let pending = match entry.enqueue(
                &api.authority,
                actor.clone(),
                &version.to_string(),
                SavedAction::Tn5250(steps),
            ) {
                Ok(pending) => pending,
                Err(_) => return HllapiResponse::code(HRC_INPUT_INHIBITED),
            };
            let mutation = match pending.await {
                Ok(mutation) => mutation,
                Err(_) => return HllapiResponse::code(HRC_INPUT_INHIBITED),
            };
            if !mutation.is_accepted() {
                return HllapiResponse::code(HRC_INPUT_INHIBITED);
            }
            if let Some((next_display, _)) = current_display(&entry)
                && let Ok(mut guard) = api.hllapi.users.lock()
                && let Some(user) = guard.get_mut(owner_key)
                && let Some(slot) = user.connections.get_mut(&ps)
            {
                slot.cursor = next_display.status.cursor.saturating_add(1);
                slot.cursor_dirty = false;
            }
            HllapiResponse::code(HRC_OK)
        }
        HF_PAUSE => {
            if req.length < 0 {
                return HllapiResponse::code(HRC_PARAMETER_ERROR);
            }
            let units = req.length.min(MAX_PAUSE_UNITS) as u64;
            if units == 0 {
                return HllapiResponse::code(HRC_OK);
            }
            let duration = Duration::from_millis(units * 500);
            let parms = user_parms(&api.hllapi, owner_key);
            if parms.interruptible_pause
                && let Some((_, conn)) = active_connection(&api.hllapi, owner_key)
                && let Some(since_ver) = conn.notify_version
                && let Ok(entry) = api.terminals.find(&api.authority, actor, &conn.handle)
            {
                let deadline = Instant::now() + duration;
                loop {
                    if let Some((_, ver)) = current_display(&entry)
                        && ver != since_ver
                    {
                        return HllapiResponse::code(HRC_HOST_EVENT);
                    }
                    let now = Instant::now();
                    if now >= deadline {
                        break;
                    }
                    tokio::time::sleep(WAIT_POLL.min(deadline - now)).await;
                }
                return HllapiResponse::code(HRC_OK);
            }
            tokio::time::sleep(duration).await;
            HllapiResponse::code(HRC_OK)
        }
        HF_QUERY_SYSTEM => HllapiResponse::bytes(&build_system_info()),
        HF_START_HOST_NOTIFY => {
            let target_ps = resolve_target_ps(&api.hllapi, owner_key, input);
            let Some((ps, conn)) = target_ps else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Ok(entry) = api.terminals.find(&api.authority, actor, &conn.handle) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let version = current_display(&entry).map(|(_, v)| v).unwrap_or(0);
            if let Ok(mut guard) = api.hllapi.users.lock()
                && let Some(user) = guard.get_mut(owner_key)
                && let Some(slot) = user.connections.get_mut(&ps)
            {
                slot.notify_version = Some(version);
            }
            HllapiResponse::code(HRC_OK)
        }
        HF_QUERY_HOST_UPDATE => {
            let Some((ps, conn)) = resolve_target_ps(&api.hllapi, owner_key, input) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Some(last_version) = conn.notify_version else {
                return HllapiResponse::code(HRC_PARAMETER_ERROR);
            };
            let Ok(entry) = api.terminals.find(&api.authority, actor, &conn.handle) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Some((_, cur_version)) = current_display(&entry) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            if cur_version != last_version {
                if let Ok(mut guard) = api.hllapi.users.lock()
                    && let Some(user) = guard.get_mut(owner_key)
                    && let Some(slot) = user.connections.get_mut(&ps)
                {
                    slot.notify_version = Some(cur_version);
                }
                HllapiResponse::code_bytes(HRC_HOST_PS_UPDATED, &[ps as u8])
            } else {
                HllapiResponse::code(HRC_NO_HOST_UPDATE)
            }
        }
        HF_STOP_HOST_NOTIFY => {
            let Some((ps, conn)) = resolve_target_ps(&api.hllapi, owner_key, input) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            if api.terminals.find(&api.authority, actor, &conn.handle).is_err() {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            }
            if let Ok(mut guard) = api.hllapi.users.lock()
                && let Some(user) = guard.get_mut(owner_key)
                && let Some(slot) = user.connections.get_mut(&ps)
            {
                slot.notify_version = None;
            }
            HllapiResponse::code(HRC_OK)
        }
        HF_SEARCH_FIELD => {
            let Some((_, conn)) = active_connection(&api.hllapi, owner_key) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Ok(entry) = api.terminals.find(&api.authority, actor, &conn.handle) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Some((display, _)) = current_display(&entry) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Some((screen, rows, cols, chars)) = masked_ps_screen(&display) else {
                return HllapiResponse::code(HRC_SYSTEM_ERROR);
            };
            let total = rows * cols;
            if req.pos < 1 || (req.pos as usize) > total {
                return HllapiResponse::code(HRC_PARAMETER_ERROR);
            }
            let Ok(needle_str) = std::str::from_utf8(input) else {
                return HllapiResponse::code(HRC_PARAMETER_ERROR);
            };
            let needle: Vec<char> = needle_str.chars().collect();
            if needle.is_empty() {
                return HllapiResponse::code(HRC_PARAMETER_ERROR);
            }
            let zero = (req.pos - 1) as usize;
            let Some(field) = screen
                .fields()
                .iter()
                .find(|f| field_contains(f, zero, total))
            else {
                return HllapiResponse::code(HRC_NO_FIELD);
            };
            // Uses masked `PublicScreen` characters only — non-display fields are blank spaces.
            let field_chars = extract_field_chars(&chars, field);
            let parms = user_parms(&api.hllapi, owner_key);
            let field_start_1based = if parms.search_all {
                if parms.search_forward {
                    1
                } else {
                    field_chars.len().max(1)
                }
            } else {
                let rel = (zero + total - field.start) % total;
                (rel + 1).min(field_chars.len().max(1))
            };
            match search_ps_chars(
                &field_chars,
                &needle,
                field_start_1based,
                parms.search_forward,
            ) {
                Some(rel_1based) => {
                    let ps_zero = (field.start + rel_1based - 1) % total;
                    HllapiResponse::with_length((ps_zero + 1) as i32)
                }
                None => HllapiResponse::code(HRC_STRING_NOT_FOUND),
            }
        }
        HF_FIND_FIELD_POS | HF_FIND_FIELD_LEN => {
            let Some((_, conn)) = active_connection(&api.hllapi, owner_key) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Ok(entry) = api.terminals.find(&api.authority, actor, &conn.handle) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Some((display, _)) = current_display(&entry) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Some((screen, rows, cols, _)) = masked_ps_screen(&display) else {
                return HllapiResponse::code(HRC_SYSTEM_ERROR);
            };
            let total = rows * cols;
            if req.pos < 1 || (req.pos as usize) > total {
                return HllapiResponse::code(HRC_PARAMETER_ERROR);
            }
            let zero = (req.pos - 1) as usize;
            let Some(field) = find_field_by_selector(screen.fields(), zero, total, input) else {
                return HllapiResponse::code(HRC_NO_FIELD);
            };
            if req.function == HF_FIND_FIELD_POS {
                HllapiResponse::with_length((field.start + 1) as i32)
            } else {
                HllapiResponse::with_length(field.len as i32)
            }
        }
        HF_COPY_STR_TO_FIELD => {
            let Some((ps, conn)) = active_connection(&api.hllapi, owner_key) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Ok(entry) = api.terminals.find(&api.authority, actor, &conn.handle) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Some((display, version)) = current_display(&entry) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Some((screen, rows, cols, _)) = masked_ps_screen(&display) else {
                return HllapiResponse::code(HRC_SYSTEM_ERROR);
            };
            let total = rows * cols;
            if req.pos < 1 || (req.pos as usize) > total || cols == 0 {
                return HllapiResponse::code(HRC_PARAMETER_ERROR);
            }
            let Ok(text) = std::str::from_utf8(input) else {
                return HllapiResponse::code(HRC_PARAMETER_ERROR);
            };
            if text.chars().any(char::is_control) {
                return HllapiResponse::code(HRC_PARAMETER_ERROR);
            }
            let zero = (req.pos - 1) as usize;
            let Some(field) = screen
                .fields()
                .iter()
                .find(|f| field_contains(f, zero, total))
            else {
                return HllapiResponse::code(HRC_NO_FIELD);
            };
            if field.ffw.bypass() {
                return HllapiResponse::code(HRC_INPUT_INHIBITED);
            }
            let truncated = text.chars().count() > field.len;
            let mut steps = Vec::with_capacity(field.len.min(text.chars().count()) + 2);
            steps.push(Interaction::Input(InputAction::MoveTo {
                row: field.start / cols,
                column: field.start % cols,
            }));
            steps.push(Interaction::Input(InputAction::Key(InputKey::EraseEof)));
            for ch in text.chars().take(field.len) {
                steps.push(Interaction::Input(InputAction::Character(ch)));
            }
            let pending = match entry.enqueue(
                &api.authority,
                actor.clone(),
                &version.to_string(),
                SavedAction::Tn5250(steps),
            ) {
                Ok(pending) => pending,
                Err(_) => return HllapiResponse::code(HRC_INPUT_INHIBITED),
            };
            let mutation = match pending.await {
                Ok(mutation) => mutation,
                Err(_) => return HllapiResponse::code(HRC_INPUT_INHIBITED),
            };
            if !mutation.is_accepted() {
                return HllapiResponse::code(HRC_INPUT_INHIBITED);
            }
            if let Some((next_display, _)) = current_display(&entry)
                && let Ok(mut guard) = api.hllapi.users.lock()
                && let Some(user) = guard.get_mut(owner_key)
                && let Some(slot) = user.connections.get_mut(&ps)
            {
                slot.cursor = next_display.status.cursor.saturating_add(1);
                slot.cursor_dirty = false;
            }
            HllapiResponse::code(if truncated { HRC_TRUNCATED } else { HRC_OK })
        }
        HF_COPY_FIELD_TO_STR => {
            let Some((_, conn)) = active_connection(&api.hllapi, owner_key) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Ok(entry) = api.terminals.find(&api.authority, actor, &conn.handle) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Some((display, _)) = current_display(&entry) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Some((screen, rows, cols, chars)) = masked_ps_screen(&display) else {
                return HllapiResponse::code(HRC_SYSTEM_ERROR);
            };
            let total = rows * cols;
            if req.pos < 1 || (req.pos as usize) > total {
                return HllapiResponse::code(HRC_PARAMETER_ERROR);
            }
            let zero = (req.pos - 1) as usize;
            let Some(field) = screen
                .fields()
                .iter()
                .find(|f| field_contains(f, zero, total))
            else {
                return HllapiResponse::code(HRC_NO_FIELD);
            };
            // Uses masked `PublicScreen` characters only — non-display fields are blank spaces.
            let mut field_chars = extract_field_chars(&chars, field);
            if req.length > 0 && (req.length as usize) < field_chars.len() {
                field_chars.truncate(req.length as usize);
            }
            let text = cells_to_string(&field_chars);
            HllapiResponse::bytes(text.as_bytes())
        }
        HF_SEND_KEY => {
            let Some((ps, conn)) = active_connection(&api.hllapi, owner_key) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Ok(entry) = api.terminals.find(&api.authority, actor, &conn.handle) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Some((display, version)) = current_display(&entry) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Some((rows, cols, _)) = masked_ps_text(&display) else {
                return HllapiResponse::code(HRC_SYSTEM_ERROR);
            };
            let Ok(text) = std::str::from_utf8(input) else {
                return HllapiResponse::code(HRC_PARAMETER_ERROR);
            };
            let Some(mut steps) = parse_send_keys(text) else {
                return HllapiResponse::code(HRC_PARAMETER_ERROR);
            };
            if steps.is_empty() {
                return HllapiResponse::code(HRC_OK);
            }
            let starts_with_reset = matches!(
                steps.first(),
                Some(Interaction::Input(InputAction::Key(InputKey::Reset)))
            );
            let total = rows * cols;
            if conn.cursor_dirty && !starts_with_reset && conn.cursor >= 1 && conn.cursor <= total && cols > 0 {
                let zero = conn.cursor - 1;
                steps.insert(
                    0,
                    Interaction::Input(InputAction::MoveTo {
                        row: zero / cols,
                        column: zero % cols,
                    }),
                );
            }
            let pending = match entry.enqueue(
                &api.authority,
                actor.clone(),
                &version.to_string(),
                SavedAction::Tn5250(steps),
            ) {
                Ok(pending) => pending,
                Err(_) => return HllapiResponse::code(HRC_INPUT_INHIBITED),
            };
            let mutation = match pending.await {
                Ok(mutation) => mutation,
                Err(_) => return HllapiResponse::code(HRC_INPUT_INHIBITED),
            };
            if !mutation.is_accepted() {
                return HllapiResponse::code(HRC_INPUT_INHIBITED);
            }
            if let Ok(mut guard) = api.hllapi.users.lock()
                && let Some(user) = guard.get_mut(owner_key)
                && let Some(slot) = user.connections.get_mut(&ps)
            {
                if let Some((next_display, _)) = current_display(&entry) {
                    slot.cursor = next_display.status.cursor.saturating_add(1);
                }
                slot.cursor_dirty = false;
            }
            HllapiResponse::code(HRC_OK)
        }
        _ => HllapiResponse::code(HRC_FUNCTION_UNAVAILABLE),
    }
}

/// Parse HLLAPI `SEND_KEY` mnemonics (`@E`, `@T`, `@B`, `@C`, `@R`, `@F`, `@x`, `@A@X`,
/// `@H`, `@N`, `@I`, `@D`, `@<`, `@+`, `@-`, `@S`, `@J`, `@u`, `@v`, `@P`, `@A@Q`, `@A@R`,
/// arrows, F1-F24, `@@`) and literal characters into native `ts5250-tn5250` `Interaction` steps.
fn parse_send_keys(input: &str) -> Option<Vec<Interaction>> {
    let mut out = Vec::new();
    let mut chars = input.chars();
    while let Some(ch) = chars.next() {
        if ch != '@' {
            if ch.is_control() {
                return None;
            }
            out.push(Interaction::Input(InputAction::Character(ch)));
            continue;
        }
        let code = chars.next()?;
        let action = match code {
            '@' => InputAction::Character('@'),
            'E' => InputAction::Aid(AidKey::Enter),
            'C' => InputAction::Aid(AidKey::Clear),
            'R' => InputAction::Key(InputKey::Reset),
            'T' => InputAction::Key(InputKey::Tab),
            'B' => InputAction::Key(InputKey::BackTab),
            'F' => InputAction::Key(InputKey::EraseEof),
            'x' => InputAction::Key(InputKey::FieldExit),
            'H' => InputAction::Key(InputKey::Home),
            'N' => InputAction::Key(InputKey::Newline),
            'I' => InputAction::Key(InputKey::ToggleInsert),
            'D' => InputAction::Key(InputKey::Delete),
            '<' => InputAction::Key(InputKey::Backspace),
            '+' => InputAction::Key(InputKey::FieldPlus),
            '-' => InputAction::Key(InputKey::FieldMinus),
            'S' => InputAction::Key(InputKey::Dup),
            'J' => InputAction::Key(InputKey::EraseInput),
            'u' => InputAction::Aid(AidKey::PageUp),
            'v' => InputAction::Aid(AidKey::PageDown),
            'P' => InputAction::Aid(AidKey::Print),
            'L' => InputAction::Key(InputKey::Left),
            'Z' => InputAction::Key(InputKey::Right),
            'U' => InputAction::Key(InputKey::Up),
            'V' => InputAction::Key(InputKey::Down),
            'A' => {
                if chars.next()? != '@' {
                    return None;
                }
                match chars.next()? {
                    'X' => InputAction::Key(InputKey::FieldExit),
                    'Q' => InputAction::Aid(AidKey::SysReq),
                    'R' => InputAction::Aid(AidKey::Attn),
                    _ => return None,
                }
            }
            '1' => InputAction::Aid(AidKey::F1),
            '2' => InputAction::Aid(AidKey::F2),
            '3' => InputAction::Aid(AidKey::F3),
            '4' => InputAction::Aid(AidKey::F4),
            '5' => InputAction::Aid(AidKey::F5),
            '6' => InputAction::Aid(AidKey::F6),
            '7' => InputAction::Aid(AidKey::F7),
            '8' => InputAction::Aid(AidKey::F8),
            '9' => InputAction::Aid(AidKey::F9),
            'a' => InputAction::Aid(AidKey::F10),
            'b' => InputAction::Aid(AidKey::F11),
            'c' => InputAction::Aid(AidKey::F12),
            'd' => InputAction::Aid(AidKey::F13),
            'e' => InputAction::Aid(AidKey::F14),
            'f' => InputAction::Aid(AidKey::F15),
            'g' => InputAction::Aid(AidKey::F16),
            'h' => InputAction::Aid(AidKey::F17),
            'i' => InputAction::Aid(AidKey::F18),
            'j' => InputAction::Aid(AidKey::F19),
            'k' => InputAction::Aid(AidKey::F20),
            'l' => InputAction::Aid(AidKey::F21),
            'm' => InputAction::Aid(AidKey::F22),
            'n' => InputAction::Aid(AidKey::F23),
            'o' => InputAction::Aid(AidKey::F24),
            _ => return None,
        };
        out.push(Interaction::Input(action));
    }
    Some(out)
}

/// Resolve an explicit PS short name in `input[0]` or fall back to the active connection.
fn resolve_target_ps(state: &State, owner_key: &str, input: &[u8]) -> Option<(char, Connection)> {
    let guard = state.users.lock().ok()?;
    let user = guard.get(owner_key)?;
    if let Some(&first) = input.first() {
        let ch = (first as char).to_ascii_uppercase();
        if ch.is_ascii_uppercase() {
            return user.connections.get(&ch).cloned().map(|c| (ch, c));
        }
    }
    let ps = user.active?;
    user.connections.get(&ps).cloned().map(|c| (ps, c))
}

/// Search `haystack` for `needle` starting from 1-based `start_pos` forward or backward.
/// Skips `None` (`PublicContent::Trail`) slots while preserving 1-based cell coordinates.
/// Returns the 1-based starting cell position of the match if found.
fn search_ps_chars(
    haystack: &[Option<char>],
    needle: &[char],
    start_pos: usize,
    forward: bool,
) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() || start_pos == 0 {
        return None;
    }
    let matches_at = |start: usize| -> bool {
        if haystack[start].is_none() {
            return false;
        }
        let mut idx = start;
        for &target in needle {
            while idx < haystack.len() && haystack[idx].is_none() {
                idx += 1;
            }
            if idx >= haystack.len() || haystack[idx] != Some(target) {
                return false;
            }
            idx += 1;
        }
        true
    };
    let start_idx = (start_pos - 1).min(haystack.len().saturating_sub(1));
    if forward {
        (start_idx..haystack.len())
            .find(|&i| matches_at(i))
            .map(|i| i + 1)
    } else {
        (0..=start_idx)
            .rev()
            .find(|&i| matches_at(i))
            .map(|i| i + 1)
    }
}

/// Parse comma/whitespace-separated EHLLAPI `SET_SESSION_PARMS` keywords into `SessionParms`.
fn apply_session_parms(parms: &mut SessionParms, text: &str) -> Result<usize, ()> {
    let mut next = parms.clone();
    let mut applied = 0usize;
    for raw in text.split(|c: char| c == ',' || c.is_ascii_whitespace()) {
        let token = raw.trim();
        if token.is_empty() {
            continue;
        }
        let upper = token.to_ascii_uppercase();
        match upper.as_str() {
            "SRCHALL" => next.search_all = true,
            "SRCHFROM" => next.search_all = false,
            "SRCHFRWD" => next.search_forward = true,
            "SRCHBKWD" => next.search_forward = false,
            "TWAIT" => next.wait_mode = WaitMode::Timed,
            "LWAIT" => next.wait_mode = WaitMode::Long,
            "NWAIT" => next.wait_mode = WaitMode::NoWait,
            "FPAUSE" => next.interruptible_pause = false,
            "IPAUSE" => next.interruptible_pause = true,
            // Accepted standard no-op / compatibility tokens
            "CONPHYS" | "CONLOG" | "EAB" | "NOEAB" | "XLATE" | "NOXLATE" | "STREOT"
            | "NOSTRLEN" | "STRLEN" | "ATTRB" | "NOATTRB" | "NEWRET" | "OLDRET" | "QUIET"
            | "NOQUIET" => {}
            other => {
                if let Some(val) = other
                    .strip_prefix("TIMEOUT=")
                    .or_else(|| other.strip_prefix("WAIT="))
                {
                    let secs: u64 = val.parse().map_err(|_| ())?;
                    next.wait_timeout_secs = secs.clamp(1, 30);
                } else {
                    return Err(());
                }
            }
        }
        applied += 1;
    }
    *parms = next;
    Ok(applied)
}

/// Build standard 103-byte EHLLAPI OIA buffer from native `InputStatus`.
fn build_oia(status: &ts5250_tn5250::datastream::input::InputStatus, cols: usize) -> [u8; 103] {
    let mut oia = [0u8; 103];
    oia[0] = 0x3C; // Standard EHLLAPI OIA header byte
    oia[1] = 0x01; // Online / connected
    if status.locked {
        oia[8] |= 0x04; // Input inhibited
        oia[10] |= 0x80; // X-SYSTEM
    }
    if status.insert {
        oia[12] |= 0x01;
    }
    if status.sysreq {
        oia[13] |= 0x01;
    }
    if status.awaiting_help {
        oia[14] |= 0x01;
    }
    // Bytes 24..103: 79-byte ASCII OIA line padded with spaces
    for b in &mut oia[24..103] {
        *b = b' ';
    }
    let (row, col) = if cols > 0 {
        (status.cursor / cols + 1, status.cursor % cols + 1)
    } else {
        (1, 1)
    };
    let mut summary = String::from("ONLINE");
    if status.locked {
        summary.push_str(" X-SYSTEM");
    }
    if status.insert {
        summary.push_str(" INS");
    }
    if status.sysreq {
        summary.push_str(" SYSREQ");
    }
    summary.push_str(&format!(" {row:02}/{col:02}"));
    let bytes = summary.as_bytes();
    let copy_len = bytes.len().min(103 - 24);
    oia[24..24 + copy_len].copy_from_slice(&bytes[..copy_len]);
    oia
}

/// Build standard 35-byte EHLLAPI `QUERY_SYSTEM` information record.
fn build_system_info() -> [u8; 35] {
    let mut info = [b' '; 35];
    info[0] = b'3'; // HLLAPI version
    info[1..3].copy_from_slice(b"00"); // HLLAPI level
    info[3..9].copy_from_slice(b"261220"); // Release date YYMMDD
    info[9] = b'N'; // Limbs / native
    info[10..12].copy_from_slice(b"00"); // Hardware base
    info[12..14].copy_from_slice(b"52"); // System model
    info[14..18].copy_from_slice(b"50  "); // System submodel
    info[18..20].copy_from_slice(b"01"); // OS version
    info[22..24].copy_from_slice(b"00"); // PC memory
    info[24..28].copy_from_slice(b"RUST"); // Adapter
    info
}

/// Check whether zero-based screen index `pos` falls inside `field` (handling screen wraparound).
fn field_contains(field: &FieldSpec, pos: usize, total: usize) -> bool {
    if field.len == 0 || total == 0 || pos >= total {
        return false;
    }
    let offset = (pos + total - (field.start % total)) % total;
    offset < field.len
}

/// Extract masked characters for `field` from already-masked `PublicScreen` cells.
fn extract_field_chars(chars: &[Option<char>], field: &FieldSpec) -> Vec<Option<char>> {
    let total = chars.len();
    if total == 0 || field.len == 0 {
        return Vec::new();
    }
    let count = field.len.min(total);
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        out.push(chars[(field.start + i) % total]);
    }
    out
}

/// Find a field using EHLLAPI 2-byte selector (`"  "`, `"T "`, `"N "`, `"P "`, `"NP"`, `"NU"`, `"PP"`, `"PU"`).
fn find_field_by_selector<'a>(
    fields: &'a [FieldSpec],
    zero_pos: usize,
    total: usize,
    selector: &[u8],
) -> Option<&'a FieldSpec> {
    let s0 = selector
        .first()
        .copied()
        .unwrap_or(b' ')
        .to_ascii_uppercase();
    let s1 = selector
        .get(1)
        .copied()
        .unwrap_or(b' ')
        .to_ascii_uppercase();
    match (s0, s1) {
        (b' ', b' ') | (b'T', b' ') => fields.iter().find(|f| field_contains(f, zero_pos, total)),
        (b'N', b' ') => fields
            .iter()
            .filter(|f| f.start > zero_pos)
            .min_by_key(|f| f.start),
        (b'N', b'P') => fields
            .iter()
            .filter(|f| f.start > zero_pos && f.ffw.bypass())
            .min_by_key(|f| f.start),
        (b'N', b'U') => fields
            .iter()
            .filter(|f| f.start > zero_pos && !f.ffw.bypass())
            .min_by_key(|f| f.start),
        (b'P', b' ') => fields
            .iter()
            .filter(|f| f.start.saturating_add(f.len) <= zero_pos)
            .max_by_key(|f| f.start),
        (b'P', b'P') => fields
            .iter()
            .filter(|f| f.start.saturating_add(f.len) <= zero_pos && f.ffw.bypass())
            .max_by_key(|f| f.start),
        (b'P', b'U') => fields
            .iter()
            .filter(|f| f.start.saturating_add(f.len) <= zero_pos && !f.ffw.bypass())
            .max_by_key(|f| f.start),
        _ => None,
    }
}

/// Encode standard EHLLAPI field attribute byte from `FieldSpec`.
fn encode_field_attr(field: &FieldSpec) -> u8 {
    let mut attr: u8 = 0;
    if field.ffw.bypass() {
        attr |= 0x20; // Protected
    }
    if matches!(
        field.ffw.shift(),
        Shift::NumericOnly | Shift::NumericShift | Shift::DigitsOnly | Shift::SignedNumeric
    ) {
        attr |= 0x10; // Numeric
    }
    if field.attribute.non_display() {
        attr |= 0x0C; // Non-display (hidden)
    } else if field.attribute.color() == Color::White {
        attr |= 0x08; // High-intensity
    }
    if field.ffw.modified() {
        attr |= 0x01; // MDT (modified)
    }
    attr
}

const B64_TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn b64_encode(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    let mut chunks = input.chunks_exact(3);
    for chunk in &mut chunks {
        let n = ((chunk[0] as u32) << 16) | ((chunk[1] as u32) << 8) | (chunk[2] as u32);
        out.push(B64_TABLE[((n >> 18) & 0x3f) as usize] as char);
        out.push(B64_TABLE[((n >> 12) & 0x3f) as usize] as char);
        out.push(B64_TABLE[((n >> 6) & 0x3f) as usize] as char);
        out.push(B64_TABLE[(n & 0x3f) as usize] as char);
    }
    match chunks.remainder() {
        [a] => {
            let n = (*a as u32) << 16;
            out.push(B64_TABLE[((n >> 18) & 0x3f) as usize] as char);
            out.push(B64_TABLE[((n >> 12) & 0x3f) as usize] as char);
            out.push('=');
            out.push('=');
        }
        [a, b] => {
            let n = ((*a as u32) << 16) | ((*b as u32) << 8);
            out.push(B64_TABLE[((n >> 18) & 0x3f) as usize] as char);
            out.push(B64_TABLE[((n >> 12) & 0x3f) as usize] as char);
            out.push(B64_TABLE[((n >> 6) & 0x3f) as usize] as char);
            out.push('=');
        }
        _ => {}
    }
    out
}

fn b64_val(byte: u8) -> Option<u8> {
    match byte {
        b'A'..=b'Z' => Some(byte - b'A'),
        b'a'..=b'z' => Some(byte - b'a' + 26),
        b'0'..=b'9' => Some(byte - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

fn b64_decode(input: &str) -> Option<Vec<u8>> {
    let bytes = input.as_bytes();
    if bytes.is_empty() {
        return Some(Vec::new());
    }
    if !bytes.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity((bytes.len() / 4) * 3);
    for (idx, chunk) in bytes.chunks_exact(4).enumerate() {
        let is_last = (idx + 1) * 4 == bytes.len();
        let a = b64_val(chunk[0])?;
        let b = b64_val(chunk[1])?;
        if chunk[2] == b'=' {
            if !is_last || chunk[3] != b'=' {
                return None;
            }
            out.push((a << 2) | (b >> 4));
        } else if chunk[3] == b'=' {
            if !is_last {
                return None;
            }
            let c = b64_val(chunk[2])?;
            out.push((a << 2) | (b >> 4));
            out.push((b << 4) | (c >> 2));
        } else {
            let c = b64_val(chunk[2])?;
            let d = b64_val(chunk[3])?;
            out.push((a << 2) | (b >> 4));
            out.push((b << 4) | (c >> 2));
            out.push((c << 6) | d);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{application::Writes, authority::Authority};
    use std::net::SocketAddr;
    use ts5250_tn5250::{
        datastream::input::InputStatus,
        protocol::constants::ffw,
        screen::{
            attributes::DisplayAttribute,
            field::{ContinuedSegment, DbcsType, Ffw, Progression},
        },
    };

    fn sample_field(start: usize, len: usize, ffw_raw: u16, attr_raw: u8) -> FieldSpec {
        FieldSpec {
            start,
            len,
            input_len: len,
            ffw: Ffw::new(ffw_raw),
            attribute: DisplayAttribute::new(attr_raw).unwrap(),
            dbcs: DbcsType::None,
            continued: ContinuedSegment::None,
            progress: Progression::None,
            unicode: None,
            max_return_bytes: None,
            self_check: None,
        }
    }

    fn test_api() -> (Api, Principal) {
        let authority = Authority::local().unwrap();
        let principal = authority.local_principal().unwrap();
        let addr: SocketAddr = ([127, 0, 0, 1], 0).into();
        let api = Api::new(addr, authority, Arc::new(Writes::default()), None);
        (api, principal)
    }

    #[test]
    fn search_ps_chars_supports_forward_backward_and_bounds() {
        let screen: Vec<Option<char>> = "HELLO WORLD HELLO".chars().map(Some).collect();
        let needle: Vec<char> = "HELLO".chars().collect();
        // Forward from start
        assert_eq!(search_ps_chars(&screen, &needle, 1, true), Some(1));
        // Forward from pos 2 skips first match
        assert_eq!(search_ps_chars(&screen, &needle, 2, true), Some(13));
        // Backward from end finds second match
        assert_eq!(
            search_ps_chars(&screen, &needle, screen.len(), false),
            Some(13)
        );
        // Backward from pos 10 finds first match
        assert_eq!(search_ps_chars(&screen, &needle, 10, false), Some(1));
        // Missing needle
        let missing: Vec<char> = "IBM".chars().collect();
        assert_eq!(search_ps_chars(&screen, &missing, 1, true), None);

        // Trail placeholders (None) are skipped in text conversion and search while preserving cell positions
        let dbcs = vec![Some('漢'), None, Some('字'), None, Some('A')];
        assert_eq!(cells_to_string(&dbcs), "漢字A");
        let kanji: Vec<char> = "漢字".chars().collect();
        assert_eq!(search_ps_chars(&dbcs, &kanji, 1, true), Some(1));
        let second: Vec<char> = "字".chars().collect();
        assert_eq!(search_ps_chars(&dbcs, &second, 1, true), Some(3));
    }

    #[test]
    fn apply_session_parms_parses_keywords_and_rejects_unknown() {
        let mut parms = SessionParms::default();
        assert!(parms.search_all);
        assert!(parms.search_forward);
        assert_eq!(parms.wait_mode, WaitMode::Timed);

        let count =
            apply_session_parms(&mut parms, "SRCHFROM, SRCHBKWD NWAIT IPAUSE TIMEOUT=7").unwrap();
        assert_eq!(count, 5);
        assert!(!parms.search_all);
        assert!(!parms.search_forward);
        assert_eq!(parms.wait_mode, WaitMode::NoWait);
        assert!(parms.interruptible_pause);
        assert_eq!(parms.wait_timeout_secs, 7);

        // Unknown token leaves parms untouched and returns Err
        let prev = parms.clone();
        assert!(apply_session_parms(&mut parms, "SRCHALL, BOGUS_TOKEN").is_err());
        assert_eq!(parms, prev);
    }

    #[test]
    fn field_lookup_attr_encoding_and_extraction() {
        let fields = vec![
            // Protected normal field at 10..15
            sample_field(10, 5, ffw::BYPASS, 0x20),
            // Unprotected numeric modified field at 20..26
            sample_field(20, 6, ffw::SHIFT_NUMERIC_ONLY | ffw::MDT, 0x22),
            // Non-display (password) field at 40..48
            sample_field(40, 8, 0, 0x27),
        ];
        let total = 1920;

        // "  " / "T " finds field containing pos
        assert_eq!(
            find_field_by_selector(&fields, 12, total, b"  ").map(|f| f.start),
            Some(10)
        );
        assert_eq!(
            find_field_by_selector(&fields, 20, total, b"T ").map(|f| f.len),
            Some(6)
        );
        // "N " / "NU" / "NP"
        assert_eq!(
            find_field_by_selector(&fields, 0, total, b"N ").map(|f| f.start),
            Some(10)
        );
        assert_eq!(
            find_field_by_selector(&fields, 0, total, b"NU").map(|f| f.start),
            Some(20)
        );
        assert_eq!(
            find_field_by_selector(&fields, 0, total, b"NP").map(|f| f.start),
            Some(10)
        );
        // "P " / "PP" / "PU" between fields
        assert_eq!(
            find_field_by_selector(&fields, 35, total, b"P ").map(|f| f.start),
            Some(20)
        );
        assert_eq!(
            find_field_by_selector(&fields, 35, total, b"PP").map(|f| f.start),
            Some(10)
        );
        assert_eq!(
            find_field_by_selector(&fields, 35, total, b"PU").map(|f| f.start),
            Some(20)
        );
        // "P " / "PP" / "PU" when cursor is INSIDE field 1 (20..26) returns previous field, not current
        assert_eq!(
            find_field_by_selector(&fields, 23, total, b"P ").map(|f| f.start),
            Some(10)
        );
        assert_eq!(
            find_field_by_selector(&fields, 23, total, b"PP").map(|f| f.start),
            Some(10)
        );
        assert_eq!(
            find_field_by_selector(&fields, 23, total, b"PU").map(|f| f.start),
            None
        );

        // Attribute encoding
        assert_eq!(encode_field_attr(&fields[0]), 0x20); // protected
        assert_eq!(encode_field_attr(&fields[1]), 0x10 | 0x08 | 0x01); // numeric + high-intensity + MDT
        assert_eq!(encode_field_attr(&fields[2]), 0x0C); // non-display

        // Field extraction from masked screen chars (non-display field stays blank)
        let mut chars = vec![Some(' '); 80];
        for (i, ch) in "123456".chars().enumerate() {
            chars[20 + i] = Some(ch);
        }
        let extracted = cells_to_string(&extract_field_chars(&chars, &fields[1]));
        assert_eq!(extracted, "123456");
        let hidden = cells_to_string(&extract_field_chars(&chars, &fields[2]));
        assert_eq!(hidden, "        ");
    }

    #[test]
    fn parse_send_keys_maps_erase_eof_field_exit_extended_mnemonics_and_rejects_controls() {
        let steps = parse_send_keys("AB@F@x@A@X@N@I@D@<@+@-@S@J@u@v@P@A@Q@A@R").unwrap();
        assert_eq!(
            steps,
            vec![
                Interaction::Input(InputAction::Character('A')),
                Interaction::Input(InputAction::Character('B')),
                Interaction::Input(InputAction::Key(InputKey::EraseEof)),
                Interaction::Input(InputAction::Key(InputKey::FieldExit)),
                Interaction::Input(InputAction::Key(InputKey::FieldExit)),
                Interaction::Input(InputAction::Key(InputKey::Newline)),
                Interaction::Input(InputAction::Key(InputKey::ToggleInsert)),
                Interaction::Input(InputAction::Key(InputKey::Delete)),
                Interaction::Input(InputAction::Key(InputKey::Backspace)),
                Interaction::Input(InputAction::Key(InputKey::FieldPlus)),
                Interaction::Input(InputAction::Key(InputKey::FieldMinus)),
                Interaction::Input(InputAction::Key(InputKey::Dup)),
                Interaction::Input(InputAction::Key(InputKey::EraseInput)),
                Interaction::Input(InputAction::Aid(AidKey::PageUp)),
                Interaction::Input(InputAction::Aid(AidKey::PageDown)),
                Interaction::Input(InputAction::Aid(AidKey::Print)),
                Interaction::Input(InputAction::Aid(AidKey::SysReq)),
                Interaction::Input(InputAction::Aid(AidKey::Attn)),
            ]
        );
        // Reject ASCII control chars in literal text
        assert!(parse_send_keys("hello\x00world").is_none());
        assert!(parse_send_keys("line\nbreak").is_none());
        // Reject malformed @A sequence
        assert!(parse_send_keys("@AZ").is_none());
        assert!(parse_send_keys("@A@Z").is_none());
        // Verify standard return codes
        assert_eq!(HRC_TIMEOUT, 4);
        assert_eq!(HRC_TRUNCATED, 6);
    }

    #[test]
    fn build_oia_and_system_info_have_expected_lengths_and_flags() {
        let status = InputStatus {
            cursor: 85, // row 2, col 6 on 80-col screen
            home: 0,
            cursor_input_only: false,
            command_attention: [false; 24],
            cursor_visible: true,
            locked: true,
            insert: true,
            awaiting_help: false,
            sysreq: true,
        };
        let oia = build_oia(&status, 80);
        assert_eq!(oia.len(), 103);
        assert_eq!(oia[0], 0x3C);
        assert_eq!(oia[1], 0x01);
        assert_ne!(oia[8] & 0x04, 0);
        assert_ne!(oia[10] & 0x80, 0);
        assert_ne!(oia[12] & 0x01, 0);
        assert_ne!(oia[13] & 0x01, 0);
        let text = std::str::from_utf8(&oia[24..]).unwrap();
        assert!(text.contains("ONLINE"));
        assert!(text.contains("X-SYSTEM"));
        assert!(text.contains("INS"));
        assert!(text.contains("SYSREQ"));
        assert!(text.contains("02/06"));

        let sys = build_system_info();
        assert_eq!(sys.len(), 35);
        assert_eq!(sys[0], b'3');
        assert_eq!(&sys[12..16], b"5250");
        assert_eq!(&sys[24..28], b"RUST");
    }

    #[tokio::test]
    async fn dispatch_handles_system_parms_pause_and_unconnected_guards() {
        let (api, principal) = test_api();

        // HF_QUERY_SYSTEM works without an active PS connection
        let sys_resp = dispatch(
            &api,
            &principal,
            "local",
            &HllapiRequest {
                function: HF_QUERY_SYSTEM,
                data_b64: String::new(),
                length: 35,
                pos: 0,
            },
            &[],
        )
        .await;
        assert_eq!(sys_resp.rc, HRC_OK);
        assert_eq!(sys_resp.length, Some(35));
        let decoded = b64_decode(sys_resp.data_b64.as_deref().unwrap()).unwrap();
        assert_eq!(decoded.len(), 35);

        // HF_SET_SESSION_PARMS stores per-user parms
        let parm_resp = dispatch(
            &api,
            &principal,
            "local",
            &HllapiRequest {
                function: HF_SET_SESSION_PARMS,
                data_b64: String::new(),
                length: 0,
                pos: 0,
            },
            b"SRCHFROM,SRCHBKWD,NWAIT",
        )
        .await;
        assert_eq!(parm_resp.rc, HRC_OK);
        assert_eq!(parm_resp.length, Some(3));
        assert!(!user_parms(&api.hllapi, "local").search_all);

        // HF_PAUSE with 0 units succeeds immediately; negative returns parameter error
        let pause_ok = dispatch(
            &api,
            &principal,
            "local",
            &HllapiRequest {
                function: HF_PAUSE,
                data_b64: String::new(),
                length: 0,
                pos: 0,
            },
            &[],
        )
        .await;
        assert_eq!(pause_ok.rc, HRC_OK);
        let pause_err = dispatch(
            &api,
            &principal,
            "local",
            &HllapiRequest {
                function: HF_PAUSE,
                data_b64: String::new(),
                length: -1,
                pos: 0,
            },
            &[],
        )
        .await;
        assert_eq!(pause_err.rc, HRC_PARAMETER_ERROR);

        // Unconnected PS-bound functions return HRC_NOT_CONNECTED
        for func in [
            HF_SEARCH_PS,
            HF_RESERVE,
            HF_RELEASE,
            HF_COPY_OIA,
            HF_QUERY_FIELD_ATTR,
            HF_COPY_STR_TO_PS,
            HF_START_HOST_NOTIFY,
            HF_QUERY_HOST_UPDATE,
            HF_STOP_HOST_NOTIFY,
            HF_SEARCH_FIELD,
            HF_FIND_FIELD_POS,
            HF_FIND_FIELD_LEN,
            HF_COPY_STR_TO_FIELD,
            HF_COPY_FIELD_TO_STR,
        ] {
            let resp = dispatch(
                &api,
                &principal,
                "local",
                &HllapiRequest {
                    function: func,
                    data_b64: String::new(),
                    length: 1,
                    pos: 1,
                },
                b"A",
            )
            .await;
            assert_eq!(resp.rc, HRC_NOT_CONNECTED, "function {func} should require connection");
        }

        // HF_RESET_SYSTEM clears user parms
        let reset = dispatch(
            &api,
            &principal,
            "local",
            &HllapiRequest {
                function: HF_RESET_SYSTEM,
                data_b64: String::new(),
                length: 0,
                pos: 0,
            },
            &[],
        )
        .await;
        assert_eq!(reset.rc, HRC_OK);
        assert!(user_parms(&api.hllapi, "local").search_all);
    }
}
