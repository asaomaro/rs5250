//! Native HLLAPI / EHLLAPI HTTP bridge (`POST /api/hllapi`).
//!
//! Enforces existing `Authority` / `Principal` ownership boundaries, projects only masked
//! `PublicScreen` cells (never exposing hidden/password field bytes), and routes all key/AID
//! edits through the single native `ts5250-tn5250` `Interaction` pipeline.

use super::{Api, access::Access, decode_with_limit, json};
use crate::{
    authority::{GrantId, Principal},
    settings::Actor,
    terminal::{DisplayProtocol, Publication, RegisteredTerminal, SavedAction, Tn3270Action},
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
    collections::{HashMap, HashSet},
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
const HRC_BUSY: i32 = 4;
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
    /// Terminal handle -> owner_key currently holding an exclusive `HF_RESERVE` lock.
    reservations: Mutex<HashMap<String, String>>,
}

#[derive(Default)]
struct UserState {
    active: Option<char>,
    connections: HashMap<char, Connection>,
    parms: SessionParms,
    had_grant: bool,
    grants: HashSet<GrantId>,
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
        if let Ok(mut guard) = self.reservations.lock() {
            guard.clear();
        }
    }

    pub fn retire_grants(&self, ids: &[GrantId]) -> Vec<String> {
        if ids.is_empty() {
            return Vec::new();
        }
        let retired_owners: Vec<String> = {
            let Ok(mut guard) = self.users.lock() else {
                return Vec::new();
            };
            let mut removed = Vec::new();
            guard.retain(|owner, user| {
                user.grants.retain(|g| !ids.contains(g));
                if user.had_grant && user.grants.is_empty() {
                    removed.push(owner.clone());
                    false
                } else {
                    true
                }
            });
            removed
        };
        let mut released = Vec::new();
        for owner in retired_owners {
            released.extend(self.release_all_for(&owner));
        }
        released
    }

    fn is_reserved_by_other(&self, handle: &str, owner_key: &str) -> bool {
        self.reservations
            .lock()
            .ok()
            .and_then(|guard| guard.get(handle).map(|holder| holder != owner_key))
            .unwrap_or(false)
    }

    fn reserve(&self, handle: &str, owner_key: &str) -> Result<(), i32> {
        let Ok(mut guard) = self.reservations.lock() else {
            return Err(HRC_SYSTEM_ERROR);
        };
        if let Some(holder) = guard.get(handle)
            && holder != owner_key
        {
            return Err(HRC_BUSY);
        }
        guard.insert(handle.to_owned(), owner_key.to_owned());
        Ok(())
    }

    fn release(&self, handle: &str, owner_key: &str) -> bool {
        if let Ok(mut guard) = self.reservations.lock()
            && guard.get(handle).is_some_and(|holder| holder == owner_key)
        {
            guard.remove(handle);
            return true;
        }
        false
    }

    fn release_all_for(&self, owner_key: &str) -> Vec<String> {
        let mut released = Vec::new();
        if let Ok(mut guard) = self.reservations.lock() {
            guard.retain(|handle, holder| {
                if holder == owner_key {
                    released.push(handle.clone());
                    false
                } else {
                    true
                }
            });
        }
        released
    }

    /// Force-release any active reservation on `handle` regardless of holder, and clear
    /// `reserved` flags on any user connections referencing `handle`.
    pub fn force_release_handle(&self, handle: &str) -> bool {
        let removed = self
            .reservations
            .lock()
            .ok()
            .is_some_and(|mut guard| guard.remove(handle).is_some());
        if let Ok(mut guard) = self.users.lock() {
            for user in guard.values_mut() {
                for conn in user.connections.values_mut() {
                    if conn.handle == handle {
                        conn.reserved = false;
                    }
                }
            }
        }
        removed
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
        return api.publish(
            &actor,
            json(StatusCode::OK, HllapiResponse::code(HRC_SYSTEM_ERROR)),
        );
    };
    let Some(input_bytes) = b64_decode(&req.data_b64) else {
        return api.publish(
            &actor,
            json(StatusCode::OK, HllapiResponse::code(HRC_PARAMETER_ERROR)),
        );
    };

    let reply = dispatch(&api, &actor, &owner_key, &req, &input_bytes).await;
    api.publish(&actor, json(StatusCode::OK, reply))
}

fn visible_hllapi_entries(api: &Api, actor: &Principal) -> Result<Vec<Arc<RegisteredTerminal>>, ()> {
    let listed = api.terminals.list(&api.authority, actor).map_err(|_| ())?;
    Ok(listed
        .entries
        .into_iter()
        .filter(|entry| {
            matches!(
                entry.protocol(),
                DisplayProtocol::Tn5250 | DisplayProtocol::Tn3270
            )
        })
        .take(26)
        .collect())
}

#[derive(Clone)]
struct ScreenView {
    protocol: DisplayProtocol,
    version: u64,
    rows: usize,
    cols: usize,
    cursor: usize,
    locked: bool,
    insert: bool,
    sysreq: bool,
    awaiting_help: bool,
    chars: Vec<Option<char>>,
    tn5250_fields: Option<Vec<FieldSpec>>,
    tn3270_fields: Vec<Tn3270Field>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FieldInfo {
    start: usize,
    len: usize,
    protected: bool,
}

impl FieldInfo {
    fn contains(self, pos: usize, total: usize) -> bool {
        if self.len == 0 || total == 0 || pos >= total {
            return false;
        }
        let offset = (pos + total - (self.start % total)) % total;
        offset < self.len
    }
}

impl ScreenView {
    fn fields(&self) -> Vec<FieldInfo> {
        if let Some(fields) = self.tn5250_fields.as_deref() {
            fields
                .iter()
                .map(|f| FieldInfo {
                    start: f.start,
                    len: f.len,
                    protected: f.ffw.bypass(),
                })
                .collect()
        } else {
            self.tn3270_fields
                .iter()
                .map(|f| FieldInfo {
                    start: f.start,
                    len: f.len,
                    protected: f.protected,
                })
                .collect()
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Tn3270Field {
    start: usize,
    len: usize,
    protected: bool,
    numeric: bool,
    hidden: bool,
    intensified: bool,
    mdt: bool,
}

impl Tn3270Field {
    fn contains(&self, pos: usize, total: usize) -> bool {
        if self.len == 0 || total == 0 || pos >= total {
            return false;
        }
        let offset = (pos + total - (self.start % total)) % total;
        offset < self.len
    }

    fn attr_byte(&self) -> u8 {
        let mut attr: u8 = 0;
        if self.protected {
            attr |= 0x20;
        }
        if self.numeric {
            attr |= 0x10;
        }
        if self.hidden {
            attr |= 0x0C;
        } else if self.intensified {
            attr |= 0x08;
        }
        if self.mdt {
            attr |= 0x01;
        }
        attr
    }
}

fn extract_tn3270_screen(frame_val: &serde_json::Value) -> Option<ScreenView> {
    let version = frame_val
        .get("version")
        .and_then(serde_json::Value::as_str)
        .and_then(|s| s.parse::<u64>().ok())?;
    let rows = frame_val.get("rows").and_then(serde_json::Value::as_u64)? as usize;
    let cols = frame_val.get("cols").and_then(serde_json::Value::as_u64)? as usize;
    let cursor = frame_val
        .get("cursor")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0) as usize;
    let locked = frame_val
        .get("locked")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    let insert = frame_val
        .get("insert")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    let cells = frame_val.get("cells").and_then(serde_json::Value::as_array)?;

    const BOLD_FLAG: u64 = 1 << 3;
    const PROTECTED_FLAG: u64 = 1 << 7;
    const HIDDEN_FLAG: u64 = 1 << 8;
    const FIELD_FLAG: u64 = 1 << 9;

    let total = rows.saturating_mul(cols);
    let mut chars = Vec::with_capacity(total);
    let mut field_starts: Vec<usize> = Vec::new();
    for (idx, cell) in cells.iter().enumerate() {
        let Some(arr) = cell.as_array() else {
            chars.push(Some(' '));
            continue;
        };
        let width = arr.get(1).and_then(serde_json::Value::as_u64).unwrap_or(1);
        let flags = arr.get(4).and_then(serde_json::Value::as_u64).unwrap_or(0);
        if flags & FIELD_FLAG != 0 {
            field_starts.push(idx);
        }
        if width == 0 {
            chars.push(None);
        } else if flags & (HIDDEN_FLAG | FIELD_FLAG) != 0 {
            chars.push(Some(' '));
        } else {
            let ch = arr
                .first()
                .and_then(serde_json::Value::as_str)
                .and_then(|s| s.chars().next())
                .unwrap_or(' ');
            chars.push(Some(ch));
        }
    }

    let mut tn3270_fields = Vec::new();
    if let Some(fields) = frame_val.get("fields").and_then(serde_json::Value::as_array) {
        tn3270_fields.reserve(fields.len());
        for entry in fields {
            let Some(row) = entry.get("row").and_then(serde_json::Value::as_u64) else {
                continue;
            };
            let Some(column) = entry.get("column").and_then(serde_json::Value::as_u64) else {
                continue;
            };
            let len = entry
                .get("length")
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(0) as usize;
            if len == 0 {
                continue;
            }
            let start = (row as usize)
                .saturating_mul(cols)
                .saturating_add(column as usize);
            tn3270_fields.push(Tn3270Field {
                start,
                len,
                protected: entry
                    .get("protected")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false),
                numeric: entry
                    .get("numeric")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false),
                hidden: entry
                    .get("hidden")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false),
                intensified: entry
                    .get("intensified")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false),
                mdt: entry
                    .get("mdt")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false),
            });
        }
    } else if total > 0 && !field_starts.is_empty() {
        tn3270_fields.reserve(field_starts.len());
        for i in 0..field_starts.len() {
            let attr_pos = field_starts[i];
            let next_attr_pos = field_starts[(i + 1) % field_starts.len()];
            let start = (attr_pos + 1) % total;
            let span = (next_attr_pos + total - start) % total;
            let len = if field_starts.len() == 1 {
                total.saturating_sub(1)
            } else {
                span
            };
            if len > 0 {
                let start_flags = cells
                    .get(start)
                    .and_then(serde_json::Value::as_array)
                    .and_then(|arr| arr.get(4))
                    .and_then(serde_json::Value::as_u64)
                    .unwrap_or(0);
                tn3270_fields.push(Tn3270Field {
                    start,
                    len,
                    protected: start_flags & PROTECTED_FLAG != 0,
                    numeric: false,
                    hidden: start_flags & HIDDEN_FLAG != 0,
                    intensified: start_flags & BOLD_FLAG != 0,
                    mdt: false,
                });
            }
        }
    }

    Some(ScreenView {
        protocol: DisplayProtocol::Tn3270,
        version,
        rows,
        cols,
        cursor,
        locked,
        insert,
        sysreq: false,
        awaiting_help: false,
        chars,
        tn5250_fields: None,
        tn3270_fields,
    })
}

fn current_screen(entry: &RegisteredTerminal) -> Option<ScreenView> {
    match entry.publication().ok()? {
        Some(Publication::Open(_, Some((display, version)), _)) => {
            let (screen, rows, cols, chars) = masked_ps_screen(&display)?;
            Some(ScreenView {
                protocol: DisplayProtocol::Tn5250,
                version,
                rows,
                cols,
                cursor: display.status.cursor,
                locked: display.status.locked,
                insert: display.status.insert,
                sysreq: display.status.sysreq,
                awaiting_help: display.status.awaiting_help,
                chars,
                tn5250_fields: Some(screen.fields().to_vec()),
                tn3270_fields: Vec::new(),
            })
        }
        Some(Publication::Saved(DisplayProtocol::Tn3270, Some(frame))) => {
            let val = serde_json::to_value(&frame).ok()?;
            extract_tn3270_screen(&val)
        }
        _ => None,
    }
}

fn build_oia_from_screen(screen: &ScreenView) -> [u8; 103] {
    let mut oia = [0u8; 103];
    oia[0] = 0x3C;
    oia[1] = 0x01;
    if screen.locked {
        oia[8] |= 0x04;
        oia[10] |= 0x80;
    }
    if screen.insert {
        oia[12] |= 0x01;
    }
    if screen.sysreq {
        oia[13] |= 0x01;
    }
    if screen.awaiting_help {
        oia[14] |= 0x01;
    }
    for b in &mut oia[24..103] {
        *b = b' ';
    }
    let (row, col) = if screen.cols > 0 {
        (screen.cursor / screen.cols + 1, screen.cursor % screen.cols + 1)
    } else {
        (1, 1)
    };
    let mut summary = String::from("ONLINE");
    if screen.locked {
        summary.push_str(" X-SYSTEM");
    }
    if screen.insert {
        summary.push_str(" INS");
    }
    if screen.sysreq {
        summary.push_str(" SYSREQ");
    }
    summary.push_str(&format!(" {row:02}/{col:02}"));
    let bytes = summary.as_bytes();
    let copy_len = bytes.len().min(103 - 24);
    oia[24..24 + copy_len].copy_from_slice(&bytes[..copy_len]);
    oia
}

async fn enqueue_tn3270_sequence(
    api: &Api,
    actor: &Principal,
    entry: &RegisteredTerminal,
    actions: Vec<SavedAction>,
) -> Result<(), i32> {
    for action in actions {
        let Some(screen) = current_screen(entry) else {
            return Err(HRC_NOT_CONNECTED);
        };
        let pending = entry
            .enqueue(
                &api.authority,
                actor.clone(),
                &screen.version.to_string(),
                action,
            )
            .map_err(|_| HRC_INPUT_INHIBITED)?;
        let mutation = pending.await.map_err(|_| HRC_INPUT_INHIBITED)?;
        if !mutation.is_accepted() {
            return Err(HRC_INPUT_INHIBITED);
        }
    }
    Ok(())
}

fn parse_send_keys_3270(input: &str) -> Option<Vec<SavedAction>> {
    let mut out = Vec::new();
    let mut text_buf = String::new();
    let flush_text = |buf: &mut String, out: &mut Vec<SavedAction>| -> Option<()> {
        while !buf.is_empty() {
            let chunk: String = buf.chars().take(64).collect();
            let byte_len = chunk.len();
            buf.drain(..byte_len);
            out.push(Tn3270Action::Text { text: chunk }.validated()?);
        }
        Some(())
    };
    let mut chars = input.chars();
    while let Some(ch) = chars.next() {
        if ch != '@' {
            if ch.is_control() {
                return None;
            }
            text_buf.push(ch);
            continue;
        }
        let code = chars.next()?;
        if code == '@' {
            text_buf.push('@');
            continue;
        }
        flush_text(&mut text_buf, &mut out)?;
        let action = match code {
            'E' => Tn3270Action::Aid { key: "Enter".to_owned() },
            'C' => Tn3270Action::Aid { key: "Clear".to_owned() },
            'R' => Tn3270Action::Key { key: "reset".to_owned() },
            'T' => Tn3270Action::Key { key: "tab".to_owned() },
            'B' => Tn3270Action::Key { key: "back_tab".to_owned() },
            'F' => Tn3270Action::Key { key: "erase_eof".to_owned() },
            'H' => Tn3270Action::Key { key: "home".to_owned() },
            'N' => Tn3270Action::Key { key: "newline".to_owned() },
            'I' => Tn3270Action::Key { key: "insert".to_owned() },
            'D' => Tn3270Action::Key { key: "delete".to_owned() },
            '<' => Tn3270Action::Key { key: "backspace".to_owned() },
            'S' => Tn3270Action::Key { key: "dup".to_owned() },
            'J' => Tn3270Action::Key { key: "erase_input".to_owned() },
            'L' => Tn3270Action::Key { key: "left".to_owned() },
            'Z' => Tn3270Action::Key { key: "right".to_owned() },
            'U' => Tn3270Action::Key { key: "up".to_owned() },
            'V' => Tn3270Action::Key { key: "down".to_owned() },
            'A' => {
                if chars.next()? != '@' {
                    return None;
                }
                match chars.next()? {
                    'Q' => Tn3270Action::Aid { key: "SysReq".to_owned() },
                    'R' => Tn3270Action::Aid { key: "Attn".to_owned() },
                    _ => return None,
                }
            }
            'x' => Tn3270Action::Aid { key: "PA1".to_owned() },
            'y' => Tn3270Action::Aid { key: "PA2".to_owned() },
            'z' => Tn3270Action::Aid { key: "PA3".to_owned() },
            '1'..='9' => Tn3270Action::Aid {
                key: format!("F{}", (code as u8 - b'0')),
            },
            'a'..='o' => Tn3270Action::Aid {
                key: format!("F{}", 10 + (code as u8 - b'a')),
            },
            _ => return None,
        };
        out.push(action.validated()?);
    }
    flush_text(&mut text_buf, &mut out)?;
    Some(out)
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
            let Ok(entries) = visible_hllapi_entries(api, actor) else {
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
            let Ok(entries) = visible_hllapi_entries(api, actor) else {
                return HllapiResponse::code(HRC_SYSTEM_ERROR);
            };
            let Some(entry) = entries.get(idx) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let initial_cursor = current_screen(entry)
                .map(|s| s.cursor.saturating_add(1))
                .unwrap_or(1);
            let new_handle = entry.handle().to_owned();
            let stale_handle = {
                let Ok(mut guard) = api.hllapi.users.lock() else {
                    return HllapiResponse::code(HRC_SYSTEM_ERROR);
                };
                let user = guard.entry(owner_key.to_owned()).or_default();
                user.had_grant = true;
                user.grants.insert(actor.grant());
                let prev = user.connections.insert(
                    ps,
                    Connection {
                        handle: new_handle.clone(),
                        cursor: initial_cursor,
                        cursor_dirty: false,
                        reserved: false,
                        notify_version: None,
                    },
                );
                user.active = Some(ps);
                prev.and_then(|old| {
                    if old.handle != new_handle
                        && !user.connections.values().any(|c| c.handle == old.handle)
                    {
                        Some(old.handle)
                    } else {
                        None
                    }
                })
            };
            if let Some(handle) = stale_handle
                && api.hllapi.release(&handle, owner_key)
            {
                let _ = api.terminals.set_reserved(&handle, None);
            }
            HllapiResponse::code(HRC_OK)
        }
        HF_DISCONNECT_PS => {
            let disconnected_handle = {
                let Ok(mut guard) = api.hllapi.users.lock() else {
                    return HllapiResponse::code(HRC_SYSTEM_ERROR);
                };
                let Some(user) = guard.get_mut(owner_key) else {
                    return HllapiResponse::code(HRC_NOT_CONNECTED);
                };
                let Some(ps) = user.active.take() else {
                    return HllapiResponse::code(HRC_NOT_CONNECTED);
                };
                user.connections.remove(&ps).map(|c| c.handle)
            };
            if let Some(handle) = disconnected_handle
                && api.hllapi.release(&handle, owner_key)
            {
                let _ = api.terminals.set_reserved(&handle, None);
            }
            HllapiResponse::code(HRC_OK)
        }
        HF_RESET_SYSTEM => {
            if let Ok(mut guard) = api.hllapi.users.lock() {
                guard.remove(owner_key);
            }
            for handle in api.hllapi.release_all_for(owner_key) {
                let _ = api.terminals.set_reserved(&handle, None);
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
            let Some(screen) = current_screen(&entry) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            // 18-byte fixed record: [ps, 0 x 11, rows u16 LE, cols u16 LE, 0, 0]
            let mut rec = [0u8; 18];
            rec[0] = ps as u8;
            rec[12..14].copy_from_slice(&(screen.rows as u16).to_le_bytes());
            rec[14..16].copy_from_slice(&(screen.cols as u16).to_le_bytes());
            HllapiResponse::bytes(&rec)
        }
        HF_COPY_PS => {
            let Some((_, conn)) = active_connection(&api.hllapi, owner_key) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Ok(entry) = api.terminals.find(&api.authority, actor, &conn.handle) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Some(screen) = current_screen(&entry) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let text = cells_to_string(&screen.chars);
            HllapiResponse::bytes(text.as_bytes())
        }
        HF_COPY_PS_TO_STR => {
            let Some((_, conn)) = active_connection(&api.hllapi, owner_key) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Ok(entry) = api.terminals.find(&api.authority, actor, &conn.handle) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Some(screen) = current_screen(&entry) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            if req.pos < 1 || req.length <= 0 {
                return HllapiResponse::code(HRC_PARAMETER_ERROR);
            }
            let start = (req.pos - 1) as usize;
            let count = req.length as usize;
            if start >= screen.chars.len() {
                return HllapiResponse::code(HRC_PARAMETER_ERROR);
            }
            let end = start.saturating_add(count).min(screen.chars.len());
            let slice = cells_to_string(&screen.chars[start..end]);
            HllapiResponse::bytes(slice.as_bytes())
        }
        HF_QUERY_CURSOR_LOC => {
            let Some((_, conn)) = active_connection(&api.hllapi, owner_key) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Ok(entry) = api.terminals.find(&api.authority, actor, &conn.handle) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Some(screen) = current_screen(&entry) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            HllapiResponse::with_length(screen.cursor.saturating_add(1) as i32)
        }
        HF_SET_CURSOR => {
            let Some((ps, conn)) = active_connection(&api.hllapi, owner_key) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            if api.hllapi.is_reserved_by_other(&conn.handle, owner_key) {
                return HllapiResponse::code(HRC_BUSY);
            }
            let Ok(entry) = api.terminals.find(&api.authority, actor, &conn.handle) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Some(screen) = current_screen(&entry) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let total = screen.rows * screen.cols;
            if req.pos < 1 || (req.pos as usize) > total || screen.cols == 0 {
                return HllapiResponse::code(HRC_PARAMETER_ERROR);
            }
            let zero = (req.pos - 1) as usize;
            let row = zero / screen.cols;
            let column = zero % screen.cols;
            let action = match screen.protocol {
                DisplayProtocol::Tn5250 => {
                    SavedAction::Tn5250(vec![Interaction::Input(InputAction::MoveTo {
                        row,
                        column,
                    })])
                }
                DisplayProtocol::Tn3270 => {
                    let Some(action) = (Tn3270Action::Cursor {
                        row: row as u16,
                        column: column as u16,
                    })
                    .validated() else {
                        return HllapiResponse::code(HRC_PARAMETER_ERROR);
                    };
                    action
                }
                DisplayProtocol::Vt => return HllapiResponse::code(HRC_FUNCTION_UNAVAILABLE),
            };
            let pending = match entry.enqueue(
                &api.authority,
                actor.clone(),
                &screen.version.to_string(),
                action,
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
            let updated_cursor = current_screen(&entry)
                .map(|s| s.cursor.saturating_add(1))
                .unwrap_or(req.pos as usize);
            if let Ok(mut guard) = api.hllapi.users.lock()
                && let Some(user) = guard.get_mut(owner_key)
                && let Some(slot) = user.connections.get_mut(&ps)
            {
                slot.cursor = updated_cursor;
                slot.cursor_dirty = false;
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
                let Some(screen) = current_screen(&entry) else {
                    return HllapiResponse::code(HRC_NOT_CONNECTED);
                };
                if !screen.locked {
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
            let Some(screen) = current_screen(&entry) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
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
                if parms.search_forward {
                    1
                } else {
                    screen.chars.len()
                }
            } else {
                if req.pos < 1 || (req.pos as usize) > screen.chars.len() {
                    return HllapiResponse::code(HRC_PARAMETER_ERROR);
                }
                req.pos as usize
            };
            match search_ps_chars(&screen.chars, &needle, start_pos, parms.search_forward) {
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
            user.had_grant = true;
            user.grants.insert(actor.grant());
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
            if let Err(code) = api.hllapi.reserve(&conn.handle, owner_key) {
                return HllapiResponse::code(code);
            }
            let _ = api
                .terminals
                .set_reserved(&conn.handle, Some(owner_key.to_owned()));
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
            let found = api.terminals.find(&api.authority, actor, &conn.handle).is_ok();
            if api.hllapi.release(&conn.handle, owner_key) {
                let _ = api.terminals.set_reserved(&conn.handle, None);
            }
            if let Ok(mut guard) = api.hllapi.users.lock()
                && let Some(user) = guard.get_mut(owner_key)
                && let Some(slot) = user.connections.get_mut(&ps)
            {
                slot.reserved = false;
            }
            if !found {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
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
            let Some(screen) = current_screen(&entry) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let oia = build_oia_from_screen(&screen);
            HllapiResponse::bytes(&oia)
        }
        HF_QUERY_FIELD_ATTR => {
            let Some((_, conn)) = active_connection(&api.hllapi, owner_key) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Ok(entry) = api.terminals.find(&api.authority, actor, &conn.handle) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Some(screen) = current_screen(&entry) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let total = screen.rows * screen.cols;
            if req.pos < 1 || (req.pos as usize) > total {
                return HllapiResponse::code(HRC_PARAMETER_ERROR);
            }
            let zero = (req.pos - 1) as usize;
            let attr = if let Some(fields) = screen.tn5250_fields.as_deref() {
                let Some(field) = fields.iter().find(|f| field_contains(f, zero, total)) else {
                    return HllapiResponse::code(HRC_NO_FIELD);
                };
                encode_field_attr(field)
            } else {
                let Some(field) = screen
                    .tn3270_fields
                    .iter()
                    .find(|f| f.contains(zero, total))
                else {
                    return HllapiResponse::code(HRC_NO_FIELD);
                };
                field.attr_byte()
            };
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
            if api.hllapi.is_reserved_by_other(&conn.handle, owner_key) {
                return HllapiResponse::code(HRC_BUSY);
            }
            let Ok(entry) = api.terminals.find(&api.authority, actor, &conn.handle) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Some(screen) = current_screen(&entry) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let total = screen.rows * screen.cols;
            if req.pos < 1 || (req.pos as usize) > total || screen.cols == 0 {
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
            match screen.protocol {
                DisplayProtocol::Tn5250 => {
                    let mut steps = Vec::with_capacity(text.chars().count() + 1);
                    steps.push(Interaction::Input(InputAction::MoveTo {
                        row: zero / screen.cols,
                        column: zero % screen.cols,
                    }));
                    for ch in text.chars() {
                        steps.push(Interaction::Input(InputAction::Character(ch)));
                    }
                    let pending = match entry.enqueue(
                        &api.authority,
                        actor.clone(),
                        &screen.version.to_string(),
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
                }
                DisplayProtocol::Tn3270 => {
                    let mut actions = Vec::new();
                    let Some(move_act) = (Tn3270Action::Cursor {
                        row: (zero / screen.cols) as u16,
                        column: (zero % screen.cols) as u16,
                    })
                    .validated() else {
                        return HllapiResponse::code(HRC_PARAMETER_ERROR);
                    };
                    actions.push(move_act);
                    let mut rem = text;
                    while !rem.is_empty() {
                        let chunk: String = rem.chars().take(64).collect();
                        let len = chunk.len();
                        rem = &rem[len..];
                        let Some(txt_act) = (Tn3270Action::Text { text: chunk }).validated() else {
                            return HllapiResponse::code(HRC_PARAMETER_ERROR);
                        };
                        actions.push(txt_act);
                    }
                    if let Err(code) = enqueue_tn3270_sequence(api, actor, &entry, actions).await {
                        return HllapiResponse::code(code);
                    }
                }
                DisplayProtocol::Vt => return HllapiResponse::code(HRC_FUNCTION_UNAVAILABLE),
            }
            if let Some(next_screen) = current_screen(&entry)
                && let Ok(mut guard) = api.hllapi.users.lock()
                && let Some(user) = guard.get_mut(owner_key)
                && let Some(slot) = user.connections.get_mut(&ps)
            {
                slot.cursor = next_screen.cursor.saturating_add(1);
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
                    if let Some(screen) = current_screen(&entry)
                        && screen.version != since_ver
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
            let version = current_screen(&entry).map(|s| s.version).unwrap_or(0);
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
            let Some(screen) = current_screen(&entry) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            if screen.version != last_version {
                if let Ok(mut guard) = api.hllapi.users.lock()
                    && let Some(user) = guard.get_mut(owner_key)
                    && let Some(slot) = user.connections.get_mut(&ps)
                {
                    slot.notify_version = Some(screen.version);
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
            let Some(screen) = current_screen(&entry) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let total = screen.rows * screen.cols;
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
            let fields = screen.fields();
            let Some(field) = fields.iter().copied().find(|f| f.contains(zero, total)) else {
                return HllapiResponse::code(HRC_NO_FIELD);
            };
            // Uses masked screen characters only — non-display fields are blank spaces.
            let field_chars = extract_field_chars_range(&screen.chars, field.start, field.len);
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
            let Some(screen) = current_screen(&entry) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let total = screen.rows * screen.cols;
            if req.pos < 1 || (req.pos as usize) > total {
                return HllapiResponse::code(HRC_PARAMETER_ERROR);
            }
            let zero = (req.pos - 1) as usize;
            let fields = screen.fields();
            let Some(field) = find_field_info_by_selector(&fields, zero, total, input) else {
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
            if api.hllapi.is_reserved_by_other(&conn.handle, owner_key) {
                return HllapiResponse::code(HRC_BUSY);
            }
            let Ok(entry) = api.terminals.find(&api.authority, actor, &conn.handle) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Some(screen) = current_screen(&entry) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let total = screen.rows * screen.cols;
            if req.pos < 1 || (req.pos as usize) > total || screen.cols == 0 {
                return HllapiResponse::code(HRC_PARAMETER_ERROR);
            }
            let Ok(text) = std::str::from_utf8(input) else {
                return HllapiResponse::code(HRC_PARAMETER_ERROR);
            };
            if text.chars().any(char::is_control) {
                return HllapiResponse::code(HRC_PARAMETER_ERROR);
            }
            let zero = (req.pos - 1) as usize;
            let fields = screen.fields();
            let Some(field) = fields.iter().copied().find(|f| f.contains(zero, total)) else {
                return HllapiResponse::code(HRC_NO_FIELD);
            };
            if field.protected {
                return HllapiResponse::code(HRC_INPUT_INHIBITED);
            }
            let truncated = text.chars().count() > field.len;
            match screen.protocol {
                DisplayProtocol::Tn5250 => {
                    let mut steps = Vec::with_capacity(field.len.min(text.chars().count()) + 2);
                    steps.push(Interaction::Input(InputAction::MoveTo {
                        row: field.start / screen.cols,
                        column: field.start % screen.cols,
                    }));
                    steps.push(Interaction::Input(InputAction::Key(InputKey::EraseEof)));
                    for ch in text.chars().take(field.len) {
                        steps.push(Interaction::Input(InputAction::Character(ch)));
                    }
                    let pending = match entry.enqueue(
                        &api.authority,
                        actor.clone(),
                        &screen.version.to_string(),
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
                }
                DisplayProtocol::Tn3270 => {
                    let mut actions = Vec::new();
                    let Some(move_act) = (Tn3270Action::Cursor {
                        row: (field.start / screen.cols) as u16,
                        column: (field.start % screen.cols) as u16,
                    })
                    .validated() else {
                        return HllapiResponse::code(HRC_PARAMETER_ERROR);
                    };
                    actions.push(move_act);
                    let Some(erase_act) = (Tn3270Action::Key {
                        key: "erase_eof".to_owned(),
                    })
                    .validated() else {
                        return HllapiResponse::code(HRC_SYSTEM_ERROR);
                    };
                    actions.push(erase_act);
                    let clipped: String = text.chars().take(field.len).collect();
                    let mut rem = clipped.as_str();
                    while !rem.is_empty() {
                        let chunk: String = rem.chars().take(64).collect();
                        let len = chunk.len();
                        rem = &rem[len..];
                        let Some(txt_act) = (Tn3270Action::Text { text: chunk }).validated() else {
                            return HllapiResponse::code(HRC_PARAMETER_ERROR);
                        };
                        actions.push(txt_act);
                    }
                    if let Err(code) = enqueue_tn3270_sequence(api, actor, &entry, actions).await {
                        return HllapiResponse::code(code);
                    }
                }
                DisplayProtocol::Vt => return HllapiResponse::code(HRC_FUNCTION_UNAVAILABLE),
            }
            if let Some(next_screen) = current_screen(&entry)
                && let Ok(mut guard) = api.hllapi.users.lock()
                && let Some(user) = guard.get_mut(owner_key)
                && let Some(slot) = user.connections.get_mut(&ps)
            {
                slot.cursor = next_screen.cursor.saturating_add(1);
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
            let Some(screen) = current_screen(&entry) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            copy_field_to_str(&screen, req.pos, req.length)
        }
        HF_SEND_KEY => {
            let Some((ps, conn)) = active_connection(&api.hllapi, owner_key) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            if api.hllapi.is_reserved_by_other(&conn.handle, owner_key) {
                return HllapiResponse::code(HRC_BUSY);
            }
            let Ok(entry) = api.terminals.find(&api.authority, actor, &conn.handle) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Some(screen) = current_screen(&entry) else {
                return HllapiResponse::code(HRC_NOT_CONNECTED);
            };
            let Ok(text) = std::str::from_utf8(input) else {
                return HllapiResponse::code(HRC_PARAMETER_ERROR);
            };
            let total = screen.rows * screen.cols;
            match screen.protocol {
                DisplayProtocol::Tn5250 => {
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
                    if conn.cursor_dirty
                        && !starts_with_reset
                        && conn.cursor >= 1
                        && conn.cursor <= total
                        && screen.cols > 0
                    {
                        let zero = conn.cursor - 1;
                        steps.insert(
                            0,
                            Interaction::Input(InputAction::MoveTo {
                                row: zero / screen.cols,
                                column: zero % screen.cols,
                            }),
                        );
                    }
                    let pending = match entry.enqueue(
                        &api.authority,
                        actor.clone(),
                        &screen.version.to_string(),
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
                }
                DisplayProtocol::Tn3270 => {
                    let Some(mut actions) = parse_send_keys_3270(text) else {
                        return HllapiResponse::code(HRC_PARAMETER_ERROR);
                    };
                    if actions.is_empty() {
                        return HllapiResponse::code(HRC_OK);
                    }
                    if conn.cursor_dirty
                        && conn.cursor >= 1
                        && conn.cursor <= total
                        && screen.cols > 0
                    {
                        let zero = conn.cursor - 1;
                        if let Some(move_act) = (Tn3270Action::Cursor {
                            row: (zero / screen.cols) as u16,
                            column: (zero % screen.cols) as u16,
                        })
                        .validated()
                        {
                            actions.insert(0, move_act);
                        }
                    }
                    if let Err(code) = enqueue_tn3270_sequence(api, actor, &entry, actions).await {
                        return HllapiResponse::code(code);
                    }
                }
                DisplayProtocol::Vt => return HllapiResponse::code(HRC_FUNCTION_UNAVAILABLE),
            }
            if let Ok(mut guard) = api.hllapi.users.lock()
                && let Some(user) = guard.get_mut(owner_key)
                && let Some(slot) = user.connections.get_mut(&ps)
            {
                if let Some(next_screen) = current_screen(&entry) {
                    slot.cursor = next_screen.cursor.saturating_add(1);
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
#[cfg(test)]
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

/// Extract masked characters for a field range `[start, start+len)` (wrapping modulo screen size).
fn extract_field_chars_range(
    chars: &[Option<char>],
    start: usize,
    len: usize,
) -> Vec<Option<char>> {
    let total = chars.len();
    if total == 0 || len == 0 {
        return Vec::new();
    }
    let count = len.min(total);
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        out.push(chars[(start + i) % total]);
    }
    out
}

/// Extract masked characters for `field` from already-masked `PublicScreen` cells.
#[cfg(test)]
fn extract_field_chars(chars: &[Option<char>], field: &FieldSpec) -> Vec<Option<char>> {
    extract_field_chars_range(chars, field.start, field.len)
}

/// Find a field using EHLLAPI 2-byte selector (`"  "`, `"T "`, `"N "`, `"P "`, `"NP"`, `"NU"`, `"PP"`, `"PU"`).
fn find_field_info_by_selector(
    fields: &[FieldInfo],
    zero_pos: usize,
    total: usize,
    selector: &[u8],
) -> Option<FieldInfo> {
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
        (b' ', b' ') | (b'T', b' ') => fields.iter().copied().find(|f| f.contains(zero_pos, total)),
        (b'N', b' ') => fields
            .iter()
            .copied()
            .filter(|f| f.start > zero_pos)
            .min_by_key(|f| f.start),
        (b'N', b'P') => fields
            .iter()
            .copied()
            .filter(|f| f.start > zero_pos && f.protected)
            .min_by_key(|f| f.start),
        (b'N', b'U') => fields
            .iter()
            .copied()
            .filter(|f| f.start > zero_pos && !f.protected)
            .min_by_key(|f| f.start),
        (b'P', b' ') => fields
            .iter()
            .copied()
            .filter(|f| f.start.saturating_add(f.len) <= zero_pos)
            .max_by_key(|f| f.start),
        (b'P', b'P') => fields
            .iter()
            .copied()
            .filter(|f| f.start.saturating_add(f.len) <= zero_pos && f.protected)
            .max_by_key(|f| f.start),
        (b'P', b'U') => fields
            .iter()
            .copied()
            .filter(|f| f.start.saturating_add(f.len) <= zero_pos && !f.protected)
            .max_by_key(|f| f.start),
        _ => None,
    }
}

/// Find a field using EHLLAPI 2-byte selector (`"  "`, `"T "`, `"N "`, `"P "`, `"NP"`, `"NU"`, `"PP"`, `"PU"`).
#[cfg(test)]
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

fn copy_field_to_str(screen: &ScreenView, pos: i32, length: i32) -> HllapiResponse {
    let total = screen.rows * screen.cols;
    if pos < 1 || (pos as usize) > total {
        return HllapiResponse::code(HRC_PARAMETER_ERROR);
    }
    let zero = (pos - 1) as usize;
    let fields = screen.fields();
    let Some(field) = fields.iter().copied().find(|f| f.contains(zero, total)) else {
        return HllapiResponse::code(HRC_NO_FIELD);
    };
    // Uses masked screen characters only — non-display fields are blank spaces.
    let mut field_chars = extract_field_chars_range(&screen.chars, field.start, field.len);
    let truncated = length > 0 && (length as usize) < field_chars.len();
    if truncated {
        field_chars.truncate(length as usize);
    }
    let text = cells_to_string(&field_chars);
    HllapiResponse::code_bytes(if truncated { HRC_TRUNCATED } else { HRC_OK }, text.as_bytes())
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

    #[test]
    fn reservation_tracking_rejects_conflicts_and_releases_cleanly() {
        let state = State::default();
        assert_eq!(state.reserve("term-1", "user:alice"), Ok(()));
        // Same owner re-reserving succeeds
        assert_eq!(state.reserve("term-1", "user:alice"), Ok(()));
        assert!(!state.is_reserved_by_other("term-1", "user:alice"));
        // Different owner is rejected with HRC_BUSY
        assert!(state.is_reserved_by_other("term-1", "user:bob"));
        assert_eq!(state.reserve("term-1", "user:bob"), Err(HRC_BUSY));
        // Bob cannot release Alice's reservation
        assert!(!state.release("term-1", "user:bob"));
        assert!(state.is_reserved_by_other("term-1", "user:bob"));
        // Alice releases -> Bob can now reserve
        assert!(state.release("term-1", "user:alice"));
        assert!(!state.is_reserved_by_other("term-1", "user:bob"));
        assert_eq!(state.reserve("term-1", "user:bob"), Ok(()));
        // release_all_for clears Bob's reservation and returns released handles
        assert_eq!(state.release_all_for("user:bob"), vec!["term-1".to_owned()]);
        assert!(!state.is_reserved_by_other("term-1", "user:alice"));
        // force_release_handle removes reservation regardless of holder and clears conn.reserved
        assert_eq!(state.reserve("term-2", "user:alice"), Ok(()));
        {
            let mut users = state.users.lock().unwrap();
            let user = users.entry("user:alice".to_owned()).or_default();
            user.connections.insert(
                'A',
                Connection {
                    handle: "term-2".to_owned(),
                    cursor: 1,
                    cursor_dirty: false,
                    reserved: true,
                    notify_version: None,
                },
            );
        }
        assert!(state.force_release_handle("term-2"));
        assert!(!state.force_release_handle("term-2"));
        assert!(!state.is_reserved_by_other("term-2", "user:bob"));
        assert!(!state.users.lock().unwrap()["user:alice"].connections[&'A'].reserved);
    }

    #[test]
    fn tn3270_screen_extraction_fields_and_send_keys_work() {
        let frame = serde_json::json!({
            "version": "7",
            "rows": 1,
            "cols": 8,
            "cursor": 2,
            "locked": false,
            "insert": true,
            "cells": [
                [null, 1, null, null, (1 << 9) | (1 << 7)],
                ["H", 1, null, null, 1 << 7],
                ["I", 1, null, null, 1 << 7],
                [null, 1, null, null, (1 << 9) | (1 << 7)],
                [null, 1, null, null, 1 << 8],
                [null, 1, null, null, 1 << 8],
                [null, 1, null, null, 1 << 8],
                [null, 1, null, null, 1 << 8]
            ]
        });
        let screen = extract_tn3270_screen(&frame).expect("tn3270 screen");
        assert_eq!(screen.version, 7);
        assert_eq!(screen.rows, 1);
        assert_eq!(screen.cols, 8);
        assert_eq!(screen.cursor, 2);
        assert!(screen.insert);
        assert_eq!(cells_to_string(&screen.chars), " HI     ");
        assert_eq!(screen.tn3270_fields.len(), 2);
        assert_eq!(screen.tn3270_fields[0].start, 1);
        assert_eq!(screen.tn3270_fields[0].len, 2);
        assert_eq!(screen.tn3270_fields[0].attr_byte(), 0x20); // protected
        assert_eq!(screen.tn3270_fields[1].start, 4);
        assert_eq!(screen.tn3270_fields[1].len, 4);
        assert_eq!(screen.tn3270_fields[1].attr_byte(), 0x0C); // hidden

        // Unified FieldInfo lookup works for TN3270
        let fields = screen.fields();
        assert_eq!(
            find_field_info_by_selector(&fields, 1, 8, b"  ").map(|f| (f.start, f.len, f.protected)),
            Some((1, 2, true))
        );
        assert_eq!(
            find_field_info_by_selector(&fields, 0, 8, b"NU").map(|f| (f.start, f.len, f.protected)),
            Some((4, 4, false))
        );
        let extracted = cells_to_string(&extract_field_chars_range(&screen.chars, 1, 2));
        assert_eq!(extracted, "HI");

        // Send keys including @R (Reset), @A@Q (SysReq), @A@R (Attn)
        let actions = parse_send_keys_3270("USER@T@E@1@x@R@A@Q@A@R").expect("3270 send keys");
        assert_eq!(actions.len(), 8);
        assert!(parse_send_keys_3270("@AZ").is_none());
        assert!(parse_send_keys_3270("@A@Z").is_none());
    }

    #[test]
    fn copy_field_to_str_returns_hrc_truncated_when_length_is_shorter_than_field() {
        let frame = serde_json::json!({
            "version": "1",
            "rows": 1,
            "cols": 8,
            "cursor": 1,
            "locked": false,
            "insert": false,
            "cells": [
                [null, 1, null, null, (1 << 9) | (1 << 7)],
                ["A", 1, null, null, 1 << 7],
                ["B", 1, null, null, 1 << 7],
                ["C", 1, null, null, 1 << 7],
                ["D", 1, null, null, 1 << 7],
                ["E", 1, null, null, 1 << 7],
                [" ", 1, null, null, 1 << 7],
                [" ", 1, null, null, 1 << 7]
            ]
        });
        let screen = extract_tn3270_screen(&frame).expect("tn3270 screen");

        // Field is positions 1..8 (length 7: "ABCDE  "). Requesting 3 chars truncates and returns HRC_TRUNCATED.
        let truncated = copy_field_to_str(&screen, 2, 3);
        assert_eq!(truncated.rc, HRC_TRUNCATED);
        assert_eq!(truncated.length, Some(3));
        assert_eq!(
            b64_decode(truncated.data_b64.as_deref().unwrap()).unwrap(),
            b"ABC"
        );

        // Requesting full length (7) or 0 returns HRC_OK with full field content.
        let full = copy_field_to_str(&screen, 2, 7);
        assert_eq!(full.rc, HRC_OK);
        assert_eq!(full.length, Some(7));
        assert_eq!(
            b64_decode(full.data_b64.as_deref().unwrap()).unwrap(),
            b"ABCDE  "
        );

        let all = copy_field_to_str(&screen, 2, 0);
        assert_eq!(all.rc, HRC_OK);
        assert_eq!(all.length, Some(7));
    }

    #[test]
    fn tn3270_screen_extraction_parses_fields_numeric_and_mdt_bits() {
        let frame = serde_json::json!({
            "version": "9",
            "rows": 2,
            "cols": 8,
            "cursor": 1,
            "locked": false,
            "insert": false,
            "cells": vec![serde_json::json!([" ", 1, null, null, 0]); 16],
            "fields": [
                {
                    "row": 0,
                    "column": 1,
                    "length": 4,
                    "protected": false,
                    "numeric": true,
                    "hidden": false,
                    "intensified": false,
                    "mdt": true
                },
                {
                    "row": 1,
                    "column": 2,
                    "length": 5,
                    "protected": true,
                    "numeric": true,
                    "hidden": false,
                    "intensified": true,
                    "mdt": false
                },
                {
                    "row": 1,
                    "column": 7,
                    "length": 1,
                    "protected": false,
                    "numeric": false,
                    "hidden": true,
                    "intensified": false,
                    "mdt": true
                }
            ]
        });
        let screen = extract_tn3270_screen(&frame).expect("tn3270 screen");
        assert_eq!(screen.tn3270_fields.len(), 3);

        // Field 0: start = 0*8 + 1 = 1, len = 4, numeric (0x10) | mdt (0x01)
        assert_eq!(screen.tn3270_fields[0].start, 1);
        assert_eq!(screen.tn3270_fields[0].len, 4);
        assert!(screen.tn3270_fields[0].numeric);
        assert!(screen.tn3270_fields[0].mdt);
        assert_eq!(screen.tn3270_fields[0].attr_byte(), 0x10 | 0x01);

        // Field 1: start = 1*8 + 2 = 10, len = 5, protected (0x20) | numeric (0x10) | intensified (0x08)
        assert_eq!(screen.tn3270_fields[1].start, 10);
        assert_eq!(screen.tn3270_fields[1].len, 5);
        assert_eq!(screen.tn3270_fields[1].attr_byte(), 0x20 | 0x10 | 0x08);

        // Field 2: start = 1*8 + 7 = 15, len = 1, hidden (0x0C) | mdt (0x01)
        assert_eq!(screen.tn3270_fields[2].start, 15);
        assert_eq!(screen.tn3270_fields[2].len, 1);
        assert_eq!(screen.tn3270_fields[2].attr_byte(), 0x0C | 0x01);
    }
}
