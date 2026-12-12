//! Native CLI/TUI terminal client (`ts5250-server tui`).
//!
//! Connects in-process through `application::Api` and `application::terminals` without binding
//! an HTTP listener, renders only masked snapshots (`View` / `VersionedFrame`), and restores
//! TTY raw mode and `settings.lock` on every exit path.

use crate::{
    ServerError,
    application::{Api, SettingsApi, Writes, terminals},
    authority::{Authority, Principal},
    open_host_trust, open_settings,
    settings::{Authentication, Identifier},
};
use axum::{
    body::{Body, to_bytes},
    extract::Request,
    http::{HeaderValue, header},
};
use serde_json::{Value, json};
#[cfg(unix)]
use std::{
    io::IsTerminal,
    process::{Command, Stdio},
};
use std::{
    ffi::OsString,
    fmt,
    io::{self, Read, Write},
    net::SocketAddr,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use tokio::{
    runtime,
    sync::{Notify, mpsc},
};

const MAX_TEXT_CHARS: usize = 64;
const MAX_ESCAPE_BUF: usize = 64;
const MAX_SNAPSHOT_BYTES: usize = 4 * 1024 * 1024;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const POLL_INTERVAL: Duration = Duration::from_millis(50);
const ESC_FLUSH_DELAY: Duration = Duration::from_millis(50);
const STDIN_CHANNEL_CAPACITY: usize = 32;

/// Target settings scope for `ts5250-server tui`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TuiScope {
    #[default]
    Personal,
    Shared,
}

impl TuiScope {
    fn as_str(self) -> &'static str {
        match self {
            Self::Personal => "personal",
            Self::Shared => "shared",
        }
    }
}

/// Parsed options for `ts5250-server tui`.
#[derive(Clone, PartialEq, Eq)]
pub struct TuiOptions {
    pub state_dir: PathBuf,
    pub session: Identifier,
    pub scope: TuiScope,
    pub host_ca_der: Option<PathBuf>,
}

/// Parsed CLI intent for `ts5250-server tui`.
#[derive(Clone, PartialEq, Eq)]
pub enum TuiArgs {
    Help,
    Run(TuiOptions),
}

/// Fixed-message CLI argument error (never echoes raw user arguments).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TuiArgError {
    UnknownArgument,
    MissingValue,
    DuplicateFlag,
    EmptyValue,
    MissingStateDir,
    MissingSession,
    InvalidSession,
    InvalidScope,
}

impl fmt::Display for TuiArgError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::UnknownArgument => {
                "tui の引数が不正です（--state-dir <directory> --session <id> [--scope personal|shared] [--host-ca-der <file>]）"
            }
            Self::MissingValue => "オプションの値が指定されていません",
            Self::DuplicateFlag => "同じオプションが重複指定されています",
            Self::EmptyValue => "オプションの値が空です",
            Self::MissingStateDir => "--state-dir <directory> を指定してください",
            Self::MissingSession => "--session <id> を指定してください",
            Self::InvalidSession => "セッション ID が不正です",
            Self::InvalidScope => "--scope は personal または shared を指定してください",
        })
    }
}

impl std::error::Error for TuiArgError {}

/// Startup or runtime failure for `ts5250-server tui`.
#[derive(Debug, PartialEq, Eq)]
pub enum TuiError {
    Startup(ServerError),
    Tty,
    ConnectFailed,
    SessionFailed,
    StdoutIo,
}

impl fmt::Display for TuiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Startup(error) => write!(f, "{error}"),
            Self::Tty => f.write_str("端末の raw モード初期化に失敗しました"),
            Self::ConnectFailed => f.write_str("保存済み端末セッションへ接続できませんでした"),
            Self::SessionFailed => f.write_str("端末セッションが異常終了しました"),
            Self::StdoutIo => f.write_str("標準出力の書込に失敗しました"),
        }
    }
}

impl std::error::Error for TuiError {}

/// Parse arguments passed after the `tui` subcommand token.
pub fn parse_args(input: &[OsString]) -> Result<TuiArgs, TuiArgError> {
    if input.len() == 1 && (input[0] == "--help" || input[0] == "-h") {
        return Ok(TuiArgs::Help);
    }
    let mut state_dir: Option<PathBuf> = None;
    let mut session: Option<Identifier> = None;
    let mut scope: Option<TuiScope> = None;
    let mut host_ca_der: Option<PathBuf> = None;

    let mut i = 0;
    while i < input.len() {
        let flag = input[i].to_str().ok_or(TuiArgError::UnknownArgument)?;
        match flag {
            "--state-dir" => {
                if state_dir.is_some() {
                    return Err(TuiArgError::DuplicateFlag);
                }
                let value = input.get(i + 1).ok_or(TuiArgError::MissingValue)?;
                if value.is_empty() {
                    return Err(TuiArgError::EmptyValue);
                }
                state_dir = Some(PathBuf::from(value));
                i += 2;
            }
            "--session" => {
                if session.is_some() {
                    return Err(TuiArgError::DuplicateFlag);
                }
                let value = input.get(i + 1).ok_or(TuiArgError::MissingValue)?;
                let text = value.to_str().ok_or(TuiArgError::InvalidSession)?;
                if text.is_empty() {
                    return Err(TuiArgError::EmptyValue);
                }
                session = Some(Identifier::new(text).map_err(|_| TuiArgError::InvalidSession)?);
                i += 2;
            }
            "--scope" => {
                if scope.is_some() {
                    return Err(TuiArgError::DuplicateFlag);
                }
                let value = input.get(i + 1).ok_or(TuiArgError::MissingValue)?;
                let parsed = match value.to_str() {
                    Some("personal") => TuiScope::Personal,
                    Some("shared") => TuiScope::Shared,
                    _ => return Err(TuiArgError::InvalidScope),
                };
                scope = Some(parsed);
                i += 2;
            }
            "--host-ca-der" => {
                if host_ca_der.is_some() {
                    return Err(TuiArgError::DuplicateFlag);
                }
                let value = input.get(i + 1).ok_or(TuiArgError::MissingValue)?;
                if value.is_empty() {
                    return Err(TuiArgError::EmptyValue);
                }
                host_ca_der = Some(PathBuf::from(value));
                i += 2;
            }
            _ => return Err(TuiArgError::UnknownArgument),
        }
    }

    let state_dir = state_dir.ok_or(TuiArgError::MissingStateDir)?;
    let session = session.ok_or(TuiArgError::MissingSession)?;
    Ok(TuiArgs::Run(TuiOptions {
        state_dir,
        session,
        scope: scope.unwrap_or_default(),
        host_ca_der,
    }))
}

struct RawTermGuard {
    #[cfg(unix)]
    saved: Option<String>,
}

impl RawTermGuard {
    fn enter() -> Result<Self, TuiError> {
        #[cfg(unix)]
        {
            if !io::stdin().is_terminal() {
                return Ok(Self { saved: None });
            }
            let stty = if std::path::Path::new("/bin/stty").is_file() {
                "/bin/stty"
            } else {
                "/usr/bin/stty"
            };
            let output = Command::new(stty)
                .arg("-g")
                .stdin(Stdio::inherit())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .output()
                .map_err(|_| TuiError::Tty)?;
            if !output.status.success() {
                return Err(TuiError::Tty);
            }
            let saved = String::from_utf8(output.stdout)
                .map_err(|_| TuiError::Tty)?
                .trim()
                .to_owned();
            if saved.is_empty() {
                return Err(TuiError::Tty);
            }
            let raw_ok = Command::new(stty)
                .args(["raw", "-echo"])
                .stdin(Stdio::inherit())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if !raw_ok {
                let _ = Command::new(stty)
                    .arg(&saved)
                    .stdin(Stdio::inherit())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
                return Err(TuiError::Tty);
            }
            Ok(Self { saved: Some(saved) })
        }
        #[cfg(not(unix))]
        {
            Ok(Self {})
        }
    }
}

impl Drop for RawTermGuard {
    fn drop(&mut self) {
        #[cfg(unix)]
        if let Some(saved) = self.saved.take() {
            let stty = if std::path::Path::new("/bin/stty").is_file() {
                "/bin/stty"
            } else {
                "/usr/bin/stty"
            };
            let _ = Command::new(stty)
                .arg(&saved)
                .stdin(Stdio::inherit())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            let mut stdout = io::stdout();
            let _ = stdout.write_all(b"\x1b[?25h\x1b[0m\r\n");
            let _ = stdout.flush();
        }
    }
}

/// Run the native CLI/TUI terminal client until explicit quit, host close, EOF, or signal.
pub fn run_tui(
    options: &TuiOptions,
    stopped: Arc<AtomicBool>,
    notify: Arc<Notify>,
) -> Result<(), TuiError> {
    if stopped.load(Ordering::SeqCst) {
        return Ok(());
    }
    let host_trust = options
        .host_ca_der
        .as_deref()
        .map(open_host_trust)
        .transpose()
        .map_err(TuiError::Startup)?;
    let store =
        open_settings(&options.state_dir, Authentication::Local).map_err(TuiError::Startup)?;
    let authority = Authority::local().map_err(|_| TuiError::Startup(ServerError::Runtime))?;
    let principal = authority
        .local_principal()
        .ok_or(TuiError::Startup(ServerError::Runtime))?;
    let settings = Arc::new(Mutex::new(store));
    let settings_api = SettingsApi::new(settings.clone(), host_trust)
        .map_err(|_| TuiError::Startup(ServerError::Runtime))?;

    let runtime = runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_io()
        .enable_time()
        .build()
        .map_err(|_| TuiError::Startup(ServerError::Runtime))?;

    let writes = Arc::new(Writes::default());
    let address: SocketAddr = SocketAddr::from(([127, 0, 0, 1], 0));
    let api = Api::new(address, authority, writes.clone(), Some(settings_api));

    let mut active_handle: Option<String> = None;
    let mut raw_guard: Option<RawTermGuard> = None;

    let result = runtime.block_on(async {
        let handle = start_session(&api, &principal, options).await?;
        active_handle = Some(handle.clone());

        let initial = wait_until_open(&api, &principal, &handle, &stopped, &notify).await?;
        let Some(initial) = initial else {
            return Ok(());
        };

        raw_guard = Some(RawTermGuard::enter()?);

        let (tx, rx) = mpsc::channel::<Vec<u8>>(STDIN_CHANNEL_CAPACITY);
        thread::Builder::new()
            .name("ts5250-tui-stdin".to_owned())
            .spawn(move || {
                let mut stdin = io::stdin();
                let mut buf = [0u8; 256];
                loop {
                    match stdin.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => {
                            if tx.blocking_send(buf[..n].to_vec()).is_err() {
                                break;
                            }
                        }
                        Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
                        Err(_) => break,
                    }
                }
            })
            .map_err(|_| TuiError::Startup(ServerError::Runtime))?;

        let stdout = io::stdout();
        let mut writer = stdout.lock();
        serve_loop(
            &api,
            &principal,
            &handle,
            options.session.as_str(),
            initial,
            rx,
            &mut writer,
            &stopped,
            &notify,
        )
        .await
    });

    // Always tear down the session, API, writes, settings lock, and raw TTY mode.
    if let Some(handle) = active_handle.take() {
        runtime.block_on(async {
            let _ = tokio::time::timeout(
                Duration::from_secs(1),
                terminals::call_disconnect(api.clone(), principal.clone(), handle),
            )
            .await;
        });
    }
    writes.close();
    runtime.block_on(async {
        let _ = tokio::time::timeout(Duration::from_secs(2), api.shutdown()).await;
    });
    drop(api);
    drop(principal);
    runtime.shutdown_timeout(Duration::from_millis(100));
    writes.wait();
    drop(settings);
    drop(raw_guard);

    result
}

fn json_request(body: Value) -> Result<Request, TuiError> {
    let bytes = serde_json::to_vec(&body).map_err(|_| TuiError::ConnectFailed)?;
    Request::builder()
        .method("POST")
        .uri("/internal")
        .header(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        )
        .body(Body::from(bytes))
        .map_err(|_| TuiError::ConnectFailed)
}

async fn start_session(
    api: &Api,
    principal: &Principal,
    options: &TuiOptions,
) -> Result<String, TuiError> {
    let req = json_request(json!({
        "session": options.session.as_str(),
        "selection": { "scope": options.scope.as_str() }
    }))?;
    let resp = terminals::call_start(api.clone(), principal.clone(), req).await;
    if !resp.status().is_success() {
        return Err(TuiError::ConnectFailed);
    }
    let bytes = to_bytes(resp.into_body(), MAX_SNAPSHOT_BYTES)
        .await
        .map_err(|_| TuiError::ConnectFailed)?;
    let parsed: Value = serde_json::from_slice(&bytes).map_err(|_| TuiError::ConnectFailed)?;
    parsed
        .get("handle")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or(TuiError::ConnectFailed)
}

async fn fetch_snapshot(api: &Api, principal: &Principal, handle: &str) -> Result<Value, TuiError> {
    let resp = terminals::call_snapshot(api.clone(), principal.clone(), handle.to_owned()).await;
    if !resp.status().is_success() {
        return Err(TuiError::SessionFailed);
    }
    let bytes = to_bytes(resp.into_body(), MAX_SNAPSHOT_BYTES)
        .await
        .map_err(|_| TuiError::SessionFailed)?;
    serde_json::from_slice(&bytes).map_err(|_| TuiError::SessionFailed)
}

async fn wait_until_open(
    api: &Api,
    principal: &Principal,
    handle: &str,
    stopped: &AtomicBool,
    notify: &Notify,
) -> Result<Option<Value>, TuiError> {
    let deadline = Instant::now() + CONNECT_TIMEOUT;
    loop {
        if stopped.load(Ordering::SeqCst) {
            return Ok(None);
        }
        let snap = fetch_snapshot(api, principal, handle)
            .await
            .map_err(|_| TuiError::ConnectFailed)?;
        match snap.get("state").and_then(Value::as_str) {
            Some("open") => return Ok(Some(snap)),
            Some("closed") => return Ok(None),
            Some("failed") => return Err(TuiError::ConnectFailed),
            _ => {}
        }
        if Instant::now() >= deadline {
            return Err(TuiError::ConnectFailed);
        }
        let notified = notify.notified();
        tokio::pin!(notified);
        notified.as_mut().enable();
        if stopped.load(Ordering::SeqCst) {
            return Ok(None);
        }
        tokio::select! {
            biased;
            _ = &mut notified => return Ok(None),
            _ = tokio::time::sleep(POLL_INTERVAL) => {}
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn serve_loop<W: Write>(
    api: &Api,
    principal: &Principal,
    handle: &str,
    session_label: &str,
    mut last_snapshot: Value,
    mut rx: mpsc::Receiver<Vec<u8>>,
    writer: &mut W,
    stopped: &AtomicBool,
    notify: &Notify,
) -> Result<(), TuiError> {
    let mut last_rendered_version: Option<String> = None;
    let mut parser = KeyParser::default();

    if let Some(version) = view_version(&last_snapshot) {
        if write_frame(writer, &render_frame(session_label, &last_snapshot))?
            == WriteOutcome::BrokenPipe
        {
            return Ok(());
        }
        last_rendered_version = Some(version);
    }

    loop {
        if stopped.load(Ordering::SeqCst) {
            return Ok(());
        }
        let notified = notify.notified();
        tokio::pin!(notified);
        notified.as_mut().enable();
        if stopped.load(Ordering::SeqCst) {
            return Ok(());
        }

        tokio::select! {
            biased;
            _ = &mut notified => return Ok(()),
            chunk = rx.recv() => match chunk {
                None => return Ok(()),
                Some(bytes) => {
                    let keys = parser.push(&bytes, Instant::now());
                    for key in keys {
                        if stopped.load(Ordering::SeqCst) || key == TuiKey::Quit {
                            return Ok(());
                        }
                        if let Some(body) = key_to_input_body(&last_snapshot, &key)
                            && let Ok(req) = json_request(body)
                        {
                            let resp = terminals::call_input(
                                api.clone(),
                                principal.clone(),
                                handle.to_owned(),
                                req,
                            )
                            .await;
                            // 409 Stale is non-fatal: next snapshot poll will refresh version.
                            if resp.status().is_success()
                                && let Ok(body_bytes) = to_bytes(resp.into_body(), MAX_SNAPSHOT_BYTES).await
                                && let Ok(mutation) = serde_json::from_slice::<Value>(&body_bytes)
                                && let Some(next) = mutation.get("next").filter(|v| !v.is_null())
                            {
                                match next.get("state").and_then(Value::as_str) {
                                    Some("closed") => return Ok(()),
                                    Some("failed") => return Err(TuiError::SessionFailed),
                                    _ => {}
                                }
                                last_snapshot = next.clone();
                                if let Some(ver) = view_version(&last_snapshot)
                                    && last_rendered_version.as_deref() != Some(ver.as_str())
                                {
                                    if write_frame(writer, &render_frame(session_label, &last_snapshot))?
                                        == WriteOutcome::BrokenPipe
                                    {
                                        return Ok(());
                                    }
                                    last_rendered_version = Some(ver);
                                }
                            }
                        }
                    }
                }
            },
            _ = tokio::time::sleep(POLL_INTERVAL) => {
                parser.flush_expired_escape(Instant::now());
                let snap = fetch_snapshot(api, principal, handle).await?;
                match snap.get("state").and_then(Value::as_str) {
                    Some("closed") => return Ok(()),
                    Some("failed") => return Err(TuiError::SessionFailed),
                    _ => {}
                }
                last_snapshot = snap;
                if let Some(ver) = view_version(&last_snapshot)
                    && last_rendered_version.as_deref() != Some(ver.as_str())
                {
                    if write_frame(writer, &render_frame(session_label, &last_snapshot))? == WriteOutcome::BrokenPipe {
                        return Ok(());
                    }
                    last_rendered_version = Some(ver);
                }
            }
        }
    }
}

fn view_version(snapshot: &Value) -> Option<String> {
    let view = snapshot.get("view")?;
    if view.is_null() {
        return None;
    }
    view.get("version")
        .and_then(Value::as_str)
        .map(str::to_owned)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WriteOutcome {
    Ok,
    BrokenPipe,
}

fn write_frame<W: Write>(writer: &mut W, text: &str) -> Result<WriteOutcome, TuiError> {
    let bytes = text.as_bytes();
    let mut written = 0;
    while written < bytes.len() {
        match writer.write(&bytes[written..]) {
            Ok(0) => return Err(TuiError::StdoutIo),
            Ok(n) => written += n,
            Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
            Err(err) if err.kind() == io::ErrorKind::BrokenPipe => {
                return Ok(WriteOutcome::BrokenPipe);
            }
            Err(_) => return Err(TuiError::StdoutIo),
        }
    }
    loop {
        match writer.flush() {
            Ok(()) => return Ok(WriteOutcome::Ok),
            Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
            Err(err) if err.kind() == io::ErrorKind::BrokenPipe => {
                return Ok(WriteOutcome::BrokenPipe);
            }
            Err(_) => return Err(TuiError::StdoutIo),
        }
    }
}

/// Decoded logical key event from raw ANSI/UTF-8 stdin bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum TuiKey {
    Quit,
    Enter,
    Tab,
    BackTab,
    Backspace,
    Delete,
    Home,
    End,
    PageUp,
    PageDown,
    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    Function(u8),
    Text(String),
}

/// Incremental UTF-8 + ANSI escape sequence parser resilient to arbitrary `read()` boundaries.
#[derive(Default)]
pub(crate) struct KeyParser {
    buf: Vec<u8>,
    esc_since: Option<Instant>,
}

impl KeyParser {
    pub(crate) fn flush_expired_escape(&mut self, now: Instant) {
        if self.buf.first() == Some(&0x1b)
            && self
                .esc_since
                .is_some_and(|since| now.saturating_duration_since(since) >= ESC_FLUSH_DELAY)
        {
            self.buf.clear();
            self.esc_since = None;
        }
    }

    pub(crate) fn push(&mut self, chunk: &[u8], now: Instant) -> Vec<TuiKey> {
        self.flush_expired_escape(now);
        let mut out = Vec::new();
        let mut text = String::new();
        let mut text_chars = 0usize;

        let flush_text = |text: &mut String, text_chars: &mut usize, out: &mut Vec<TuiKey>| {
            if !text.is_empty() {
                out.push(TuiKey::Text(std::mem::take(text)));
                *text_chars = 0;
            }
        };

        for &byte in chunk {
            if self.buf.len() >= MAX_ESCAPE_BUF {
                self.buf.clear();
                self.esc_since = None;
            }
            self.buf.push(byte);

            loop {
                if self.buf.is_empty() {
                    self.esc_since = None;
                    break;
                }
                let first = self.buf[0];
                if first == 0x1b {
                    match parse_escape(&self.buf) {
                        EscParse::Incomplete => {
                            self.esc_since = Some(now);
                            break;
                        }
                        EscParse::Unknown(consumed) => {
                            self.buf.drain(..consumed);
                            self.esc_since = None;
                        }
                        EscParse::Key(key, consumed) => {
                            flush_text(&mut text, &mut text_chars, &mut out);
                            out.push(key);
                            self.buf.drain(..consumed);
                            self.esc_since = None;
                        }
                    }
                    continue;
                }

                // Single-byte control characters.
                if first < 0x20 || first == 0x7f {
                    self.buf.remove(0);
                    let key = match first {
                        0x03 | 0x11 => Some(TuiKey::Quit),
                        b'\r' | b'\n' => Some(TuiKey::Enter),
                        b'\t' => Some(TuiKey::Tab),
                        0x08 | 0x7f => Some(TuiKey::Backspace),
                        _ => None,
                    };
                    if let Some(key) = key {
                        flush_text(&mut text, &mut text_chars, &mut out);
                        out.push(key);
                    }
                    continue;
                }

                // UTF-8 scalar decoding across read boundaries.
                match std::str::from_utf8(&self.buf) {
                    Ok(valid) => {
                        for ch in valid.chars() {
                            if !ch.is_control() {
                                if text_chars >= MAX_TEXT_CHARS {
                                    flush_text(&mut text, &mut text_chars, &mut out);
                                }
                                text.push(ch);
                                text_chars += 1;
                            }
                        }
                        self.buf.clear();
                        break;
                    }
                    Err(err) => {
                        let valid_up_to = err.valid_up_to();
                        if valid_up_to > 0 {
                            if let Ok(prefix) = std::str::from_utf8(&self.buf[..valid_up_to]) {
                                for ch in prefix.chars() {
                                    if !ch.is_control() {
                                        if text_chars >= MAX_TEXT_CHARS {
                                            flush_text(&mut text, &mut text_chars, &mut out);
                                        }
                                        text.push(ch);
                                        text_chars += 1;
                                    }
                                }
                            }
                            self.buf.drain(..valid_up_to);
                            continue;
                        }
                        match err.error_len() {
                            None => break, // Incomplete trailing UTF-8 sequence; wait for next chunk.
                            Some(invalid_len) => {
                                self.buf.drain(..invalid_len);
                            }
                        }
                    }
                }
            }
        }

        flush_text(&mut text, &mut text_chars, &mut out);
        out
    }
}

enum EscParse {
    Incomplete,
    Unknown(usize),
    Key(TuiKey, usize),
}

fn parse_escape(buf: &[u8]) -> EscParse {
    if buf.len() == 1 {
        return EscParse::Incomplete;
    }
    match buf[1] {
        b'O' => {
            if buf.len() < 3 {
                return EscParse::Incomplete;
            }
            let key = match buf[2] {
                b'P' => Some(TuiKey::Function(1)),
                b'Q' => Some(TuiKey::Function(2)),
                b'R' => Some(TuiKey::Function(3)),
                b'S' => Some(TuiKey::Function(4)),
                b'H' => Some(TuiKey::Home),
                b'F' => Some(TuiKey::End),
                _ => None,
            };
            match key {
                Some(k) => EscParse::Key(k, 3),
                None => EscParse::Unknown(3),
            }
        }
        b'[' => {
            // CSI: ESC [ <param bytes 0x30..=0x3f>* <final byte 0x40..=0x7e>
            let mut idx = 2;
            while idx < buf.len() {
                let b = buf[idx];
                if (0x40..=0x7e).contains(&b) {
                    let seq = &buf[2..=idx];
                    let key = match seq {
                        b"A" => Some(TuiKey::ArrowUp),
                        b"B" => Some(TuiKey::ArrowDown),
                        b"C" => Some(TuiKey::ArrowRight),
                        b"D" => Some(TuiKey::ArrowLeft),
                        b"H" | b"1~" => Some(TuiKey::Home),
                        b"F" | b"4~" => Some(TuiKey::End),
                        b"Z" => Some(TuiKey::BackTab),
                        b"3~" => Some(TuiKey::Delete),
                        b"5~" => Some(TuiKey::PageUp),
                        b"6~" => Some(TuiKey::PageDown),
                        b"11~" => Some(TuiKey::Function(1)),
                        b"12~" => Some(TuiKey::Function(2)),
                        b"13~" => Some(TuiKey::Function(3)),
                        b"14~" => Some(TuiKey::Function(4)),
                        b"15~" => Some(TuiKey::Function(5)),
                        b"17~" => Some(TuiKey::Function(6)),
                        b"18~" => Some(TuiKey::Function(7)),
                        b"19~" => Some(TuiKey::Function(8)),
                        b"20~" => Some(TuiKey::Function(9)),
                        b"21~" => Some(TuiKey::Function(10)),
                        b"23~" => Some(TuiKey::Function(11)),
                        b"24~" => Some(TuiKey::Function(12)),
                        _ => None,
                    };
                    return match key {
                        Some(k) => EscParse::Key(k, idx + 1),
                        None => EscParse::Unknown(idx + 1),
                    };
                }
                if !(0x20..=0x3f).contains(&b) {
                    return EscParse::Unknown(idx + 1);
                }
                idx += 1;
            }
            EscParse::Incomplete
        }
        _ => EscParse::Unknown(2),
    }
}

/// Convert a parsed `TuiKey` into the exact protocol-specific JSON body for `call_input`.
pub(crate) fn key_to_input_body(snapshot: &Value, key: &TuiKey) -> Option<Value> {
    let view = snapshot.get("view")?;
    if view.is_null() {
        return None;
    }
    let protocol = snapshot.get("protocol").and_then(Value::as_str);

    match protocol {
        None | Some("tn5250") => {
            let version = view.get("version")?.as_str()?;
            let action = match key {
                TuiKey::Quit => return None,
                TuiKey::Text(text) => json!({ "type": "text", "text": text }),
                TuiKey::Enter => json!({ "type": "aid", "key": "Enter" }),
                TuiKey::Function(n) => json!({ "type": "aid", "key": format!("F{n}") }),
                TuiKey::PageUp => json!({ "type": "aid", "key": "PageUp" }),
                TuiKey::PageDown => json!({ "type": "aid", "key": "PageDown" }),
                TuiKey::Tab => json!({ "type": "key", "key": "tab" }),
                TuiKey::BackTab => json!({ "type": "key", "key": "back_tab" }),
                TuiKey::Backspace => json!({ "type": "key", "key": "backspace" }),
                TuiKey::Delete => json!({ "type": "key", "key": "delete" }),
                TuiKey::Home => json!({ "type": "key", "key": "home" }),
                TuiKey::End => json!({ "type": "key", "key": "end" }),
                TuiKey::ArrowUp => json!({ "type": "key", "key": "up" }),
                TuiKey::ArrowDown => json!({ "type": "key", "key": "down" }),
                TuiKey::ArrowLeft => json!({ "type": "key", "key": "left" }),
                TuiKey::ArrowRight => json!({ "type": "key", "key": "right" }),
            };
            Some(json!({ "version": version, "action": action }))
        }
        Some("tn3270") => {
            let version = view.get("version")?.as_str()?;
            let action = match key {
                TuiKey::Quit | TuiKey::End | TuiKey::PageUp | TuiKey::PageDown => return None,
                TuiKey::Text(text) => json!({ "type": "text", "text": text }),
                TuiKey::Enter => json!({ "type": "aid", "key": "Enter" }),
                TuiKey::Function(n) => json!({ "type": "aid", "key": format!("F{n}") }),
                TuiKey::Tab => json!({ "type": "key", "key": "tab" }),
                TuiKey::BackTab => json!({ "type": "key", "key": "back_tab" }),
                TuiKey::Backspace => json!({ "type": "key", "key": "backspace" }),
                TuiKey::Delete => json!({ "type": "key", "key": "delete" }),
                TuiKey::Home => json!({ "type": "key", "key": "home" }),
                TuiKey::ArrowUp => json!({ "type": "key", "key": "up" }),
                TuiKey::ArrowDown => json!({ "type": "key", "key": "down" }),
                TuiKey::ArrowLeft => json!({ "type": "key", "key": "left" }),
                TuiKey::ArrowRight => json!({ "type": "key", "key": "right" }),
            };
            Some(json!({ "version": version, "action": action }))
        }
        Some("vt") => {
            let version = view.get("input_version")?.as_str()?;
            let action = match key {
                TuiKey::Quit => return None,
                TuiKey::Text(text) => json!({ "type": "text", "text": text }),
                TuiKey::Enter => json!({ "type": "key", "key": "enter" }),
                TuiKey::Tab => json!({ "type": "key", "key": "tab" }),
                TuiKey::BackTab => json!({
                    "type": "key",
                    "key": "tab",
                    "modifiers": { "shift": true, "alt": false, "control": false }
                }),
                TuiKey::Backspace => json!({ "type": "key", "key": "backspace" }),
                TuiKey::Delete => json!({ "type": "key", "key": "delete" }),
                TuiKey::Home => json!({ "type": "key", "key": "home" }),
                TuiKey::End => json!({ "type": "key", "key": "end" }),
                TuiKey::PageUp => json!({ "type": "key", "key": "page_up" }),
                TuiKey::PageDown => json!({ "type": "key", "key": "page_down" }),
                TuiKey::ArrowUp => json!({ "type": "key", "key": "up" }),
                TuiKey::ArrowDown => json!({ "type": "key", "key": "down" }),
                TuiKey::ArrowLeft => json!({ "type": "key", "key": "left" }),
                TuiKey::ArrowRight => json!({ "type": "key", "key": "right" }),
                TuiKey::Function(n) => json!({ "type": "key", "key": format!("F{n}") }),
            };
            Some(json!({ "version": version, "action": action }))
        }
        _ => None,
    }
}

/// Render a masked snapshot (`View` or `VersionedFrame`) into an ANSI/VT100 frame using `\r\n`.
pub(crate) fn render_frame(session_label: &str, snapshot: &Value) -> String {
    let mut out = String::with_capacity(4096);
    out.push_str("\x1b[H\x1b[2J");

    let Some(view) = snapshot.get("view").filter(|v| !v.is_null()) else {
        out.push_str(&format!(
            "\x1b[7m[ts5250-tui] {session_label} | connecting | Ctrl+Q: quit\x1b[0m\r\n"
        ));
        return out;
    };

    let rows = view.get("rows").and_then(Value::as_u64).unwrap_or(0) as usize;
    let cols = view.get("cols").and_then(Value::as_u64).unwrap_or(0) as usize;
    let cells = view.get("cells").and_then(Value::as_array);

    if let Some(cells) = cells
        && rows > 0
        && cols > 0
    {
        for r in 0..rows {
            let start = r.saturating_mul(cols);
            for c in 0..cols {
                let Some(cell) = cells.get(start.saturating_add(c)).and_then(Value::as_array)
                else {
                    out.push(' ');
                    continue;
                };
                let width = cell.get(1).and_then(Value::as_u64).unwrap_or(1) as usize;
                if width == 0 {
                    continue;
                }
                match cell.first().and_then(Value::as_str) {
                    Some(text) if !text.is_empty() => {
                        for ch in text.chars() {
                            out.push(if ch.is_control() { ' ' } else { ch });
                        }
                    }
                    _ => {
                        for _ in 0..width {
                            out.push(' ');
                        }
                    }
                }
            }
            out.push_str("\r\n");
        }
    }

    let proto = snapshot
        .get("protocol")
        .and_then(Value::as_str)
        .unwrap_or("tn5250");
    let version = view.get("version").and_then(Value::as_str).unwrap_or("0");
    let cursor = view
        .get("cursor")
        .and_then(Value::as_u64)
        .map(|v| v as usize);
    let (cur_row, cur_col) = match (cursor, cols) {
        (Some(idx), c) if c > 0 => (idx / c + 1, idx % c + 1),
        _ => (1, 1),
    };
    out.push_str(&format!(
        "\x1b[7m[ts5250-tui] {session_label} | {proto} | v{version} | ({cur_row},{cur_col}) | Ctrl+Q: quit\x1b[0m"
    ));
    if cursor.is_some() && cols > 0 {
        out.push_str(&format!("\x1b[{cur_row};{cur_col}H"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(items: &[&str]) -> Vec<OsString> {
        items.iter().map(OsString::from).collect()
    }

    #[test]
    fn parse_args_handles_help_defaults_shared_and_errors() {
        assert!(parse_args(&os(&["--help"])) == Ok(TuiArgs::Help));
        assert!(parse_args(&os(&["-h"])) == Ok(TuiArgs::Help));
        assert!(
            parse_args(&os(&["--state-dir", "/tmp/st", "--session", "disp1"]))
                == Ok(TuiArgs::Run(TuiOptions {
                    state_dir: PathBuf::from("/tmp/st"),
                    session: Identifier::new("disp1").unwrap(),
                    scope: TuiScope::Personal,
                    host_ca_der: None,
                }))
        );
        assert!(
            parse_args(&os(&[
                "--state-dir",
                "/tmp/st",
                "--session",
                "disp1",
                "--scope",
                "shared",
                "--host-ca-der",
                "/tmp/ca.der"
            ])) == Ok(TuiArgs::Run(TuiOptions {
                state_dir: PathBuf::from("/tmp/st"),
                session: Identifier::new("disp1").unwrap(),
                scope: TuiScope::Shared,
                host_ca_der: Some(PathBuf::from("/tmp/ca.der")),
            }))
        );
        assert!(parse_args(&os(&[])) == Err(TuiArgError::MissingStateDir));
        assert!(parse_args(&os(&["--state-dir", "/tmp/st"])) == Err(TuiArgError::MissingSession));
        assert!(
            parse_args(&os(&[
                "--state-dir",
                "/tmp/st",
                "--session",
                "disp1",
                "--scope",
                "bogus"
            ])) == Err(TuiArgError::InvalidScope)
        );
        assert!(
            parse_args(&os(&["--state-dir", "a", "--state-dir", "b"]))
                == Err(TuiArgError::DuplicateFlag)
        );
    }

    #[test]
    fn key_parser_reassembles_split_utf8_and_escape_sequences_and_chunks_text() {
        let now = Instant::now();
        let mut p = KeyParser::default();

        // Split Japanese UTF-8 "あ" (E3 81 82) + split F5 (\x1b[15~) across chunks.
        assert_eq!(p.push(&[0xe3, 0x81], now), vec![]);
        assert_eq!(
            p.push(&[0x82, 0x1b, b'['], now),
            vec![TuiKey::Text("あ".to_owned())]
        );
        assert_eq!(p.push(b"15~", now), vec![TuiKey::Function(5)]);

        // Split BackTab, arrows, Home/End, PageUp/PageDown, invalid UTF-8 ignored safely.
        assert_eq!(
            p.push(b"\x1b[Z\x1b[A\x1b[H\x1b[F\x1b[5~\x1b[6~\xff\x11", now),
            vec![
                TuiKey::BackTab,
                TuiKey::ArrowUp,
                TuiKey::Home,
                TuiKey::End,
                TuiKey::PageUp,
                TuiKey::PageDown,
                TuiKey::Quit,
            ]
        );

        // Text > 64 chars splits into <= 64 char chunks.
        let long = "A".repeat(70);
        let keys = p.push(long.as_bytes(), now);
        assert_eq!(
            keys,
            vec![TuiKey::Text("A".repeat(64)), TuiKey::Text("A".repeat(6))]
        );

        // Standalone ESC flushes only after ESC_FLUSH_DELAY.
        assert_eq!(p.push(&[0x1b], now), vec![]);
        p.flush_expired_escape(now + Duration::from_millis(10));
        assert_eq!(
            p.push(b"OP", now + Duration::from_millis(10)),
            vec![TuiKey::Function(1)]
        );
        assert_eq!(p.push(&[0x1b], now), vec![]);
        p.flush_expired_escape(now + Duration::from_millis(60));
        assert_eq!(
            p.push(b"x", now + Duration::from_millis(60)),
            vec![TuiKey::Text("x".to_owned())]
        );
    }

    #[test]
    fn key_to_input_body_matches_tn5250_tn3270_and_vt_wire_contracts() {
        // TN5250 omits `protocol` in real Snapshot::Open.
        let tn5250 = json!({ "state": "open", "view": { "version": "3" } });
        assert_eq!(
            key_to_input_body(&tn5250, &TuiKey::Function(5)),
            Some(json!({ "version": "3", "action": { "type": "aid", "key": "F5" } }))
        );
        assert_eq!(
            key_to_input_body(&tn5250, &TuiKey::BackTab),
            Some(json!({ "version": "3", "action": { "type": "key", "key": "back_tab" } }))
        );
        assert_eq!(
            key_to_input_body(&tn5250, &TuiKey::PageUp),
            Some(json!({ "version": "3", "action": { "type": "aid", "key": "PageUp" } }))
        );

        // TN3270 ignores unsupported End/PageUp/PageDown cleanly.
        let tn3270 = json!({ "state": "open", "protocol": "tn3270", "view": { "version": "2" } });
        assert_eq!(key_to_input_body(&tn3270, &TuiKey::End), None);
        assert_eq!(
            key_to_input_body(&tn3270, &TuiKey::Function(1)),
            Some(json!({ "version": "2", "action": { "type": "aid", "key": "F1" } }))
        );

        // VT uses `view.input_version` inside top-level `"version"`.
        let vt = json!({ "state": "open", "protocol": "vt", "view": { "version": "5", "input_version": "vt-7" } });
        assert_eq!(
            key_to_input_body(&vt, &TuiKey::Enter),
            Some(json!({ "version": "vt-7", "action": { "type": "key", "key": "enter" } }))
        );
        assert_eq!(
            key_to_input_body(&vt, &TuiKey::BackTab),
            Some(json!({
                "version": "vt-7",
                "action": { "type": "key", "key": "tab", "modifiers": { "shift": true, "alt": false, "control": false } }
            }))
        );
    }

    #[test]
    fn render_frame_handles_both_view_and_versioned_frame_with_crlf() {
        let snap = json!({
            "state": "open",
            "protocol": "vt",
            "view": {
                "version": "2",
                "rows": 2,
                "cols": 3,
                "cursor": 4,
                "cells": [["A", 1], [null, 1], ["B", 1], ["C", 1], [null, 1], ["D", 1]]
            }
        });
        let frame = render_frame("vt1", &snap);
        assert!(frame.contains("A B\r\nC D\r\n"));
        assert!(frame.contains("[ts5250-tui] vt1 | vt | v2 | (2,2)"));
        assert!(frame.ends_with("\x1b[2;2H"));
    }
}
