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
    screen::{limits::ScreenLimits, model::PublicContent},
    session::{conversation::DisplayUpdate, interaction::Interaction},
};

const MAX_HLLAPI_BODY: usize = 256 * 1024;
const WAIT_TIMEOUT: Duration = Duration::from_secs(2);
const WAIT_POLL: Duration = Duration::from_millis(50);

// Standard EHLLAPI function numbers
const HF_CONNECT_PS: i32 = 1;
const HF_DISCONNECT_PS: i32 = 2;
const HF_SEND_KEY: i32 = 3;
const HF_WAIT: i32 = 4;
const HF_COPY_PS: i32 = 5;
const HF_QUERY_CURSOR_LOC: i32 = 7;
const HF_COPY_PS_TO_STR: i32 = 8;
const HF_QUERY_SESSIONS: i32 = 10;
const HF_RESET_SYSTEM: i32 = 21;
const HF_QUERY_SESSION_STATUS: i32 = 22;
const HF_SET_CURSOR: i32 = 40;

// Standard EHLLAPI return codes
const HRC_OK: i32 = 0;
const HRC_NOT_CONNECTED: i32 = 1;
const HRC_PARAMETER_ERROR: i32 = 2;
const HRC_INPUT_INHIBITED: i32 = 5;
const HRC_SYSTEM_ERROR: i32 = 9;
const HRC_FUNCTION_UNAVAILABLE: i32 = 10;

#[derive(Default)]
pub(super) struct State {
    users: Mutex<HashMap<String, UserState>>,
}

#[derive(Default)]
struct UserState {
    active: Option<char>,
    connections: HashMap<char, Connection>,
}

#[derive(Clone)]
struct Connection {
    handle: String,
    /// 1-based logical cursor position (`1..=rows*cols`).
    cursor: usize,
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

fn current_display(entry: &RegisteredTerminal) -> Option<(Arc<DisplayUpdate>, u64)> {
    match entry.publication().ok()? {
        Some(Publication::Open(_, Some((display, version)), _)) => Some((display, version)),
        _ => None,
    }
}

/// Project only masked `PublicScreen` cells into flat screen text (`rows * cols` chars).
/// Non-display (password) cells are already masked to `PublicContent::Blank` by `Screen::snapshot`.
fn masked_ps_text(display: &DisplayUpdate) -> Option<(usize, usize, Vec<char>)> {
    let screen = display.screen.snapshot(&ScreenLimits::default()).ok()?;
    let geom = screen.geometry();
    let rows = geom.rows();
    let cols = geom.cols();
    let mut chars = Vec::with_capacity(rows * cols);
    for cell in screen.cells() {
        let ch = match cell.content {
            PublicContent::Glyph { ch, .. } => ch,
            PublicContent::Blank
            | PublicContent::Null
            | PublicContent::Trail
            | PublicContent::Attribute
            | PublicContent::ShiftOut
            | PublicContent::ShiftIn
            | PublicContent::Control(_) => ' ',
        };
        chars.push(ch);
    }
    Some((rows, cols, chars))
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
            let text: String = chars.into_iter().collect();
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
            let slice: String = chars[start..end].iter().collect();
            HllapiResponse::bytes(slice.as_bytes())
        }
        HF_QUERY_CURSOR_LOC => {
            let Some((_, conn)) = active_connection(&api.hllapi, owner_key) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Ok(entry) = api.terminals.find(&api.authority, actor, &conn.handle) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            if current_display(&entry).is_none() {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            }
            HllapiResponse::with_length(conn.cursor as i32)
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
            let deadline = Instant::now() + WAIT_TIMEOUT;
            loop {
                let Some((display, _)) = current_display(&entry) else {
                    return HllapiResponse::code(HRC_NOT_CONNECTED);
                };
                if !display.status.locked {
                    return HllapiResponse::code(HRC_OK);
                }
                if Instant::now() >= deadline {
                    return HllapiResponse::code(HRC_INPUT_INHIBITED);
                }
                tokio::time::sleep(WAIT_POLL).await;
            }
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
            if !starts_with_reset && conn.cursor >= 1 && conn.cursor <= total && cols > 0 {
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
            if let Some((next_display, _)) = current_display(&entry)
                && let Ok(mut guard) = api.hllapi.users.lock()
                && let Some(user) = guard.get_mut(owner_key)
                && let Some(slot) = user.connections.get_mut(&ps)
            {
                slot.cursor = next_display.status.cursor.saturating_add(1);
            }
            HllapiResponse::code(HRC_OK)
        }
        _ => HllapiResponse::code(HRC_FUNCTION_UNAVAILABLE),
    }
}

/// Parse HLLAPI `SEND_KEY` mnemonics (`@E`, `@T`, `@B`, `@C`, `@R`, `@F`, `@H`, arrows, F1-F12, `@@`)
/// and literal characters into native `ts5250-tn5250` `Interaction` steps.
fn parse_send_keys(input: &str) -> Option<Vec<Interaction>> {
    let mut out = Vec::new();
    let mut chars = input.chars();
    while let Some(ch) = chars.next() {
        if ch != '@' {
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
            'F' => InputAction::Key(InputKey::FieldExit),
            'H' => InputAction::Key(InputKey::Home),
            'L' => InputAction::Key(InputKey::Left),
            'Z' => InputAction::Key(InputKey::Right),
            'U' => InputAction::Key(InputKey::Up),
            'V' => InputAction::Key(InputKey::Down),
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
            _ => return None,
        };
        out.push(Interaction::Input(action));
    }
    Some(out)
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
