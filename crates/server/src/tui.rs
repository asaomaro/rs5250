//! Native CLI/TUI terminal client (`rs5250-server tui`).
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
#[cfg(any(unix, windows))]
use std::io::IsTerminal;
#[cfg(unix)]
use std::process::{Command, Stdio};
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

#[cfg(windows)]
mod win_console {
    use std::ffi::c_void;

    pub const STD_INPUT_HANDLE: u32 = (-10i32) as u32;
    pub const STD_OUTPUT_HANDLE: u32 = (-11i32) as u32;
    pub const INVALID_HANDLE_VALUE: *mut c_void = (-1isize) as *mut c_void;

    // Input console mode flags
    pub const ENABLE_PROCESSED_INPUT: u32 = 0x0001;
    pub const ENABLE_LINE_INPUT: u32 = 0x0002;
    pub const ENABLE_ECHO_INPUT: u32 = 0x0004;
    pub const ENABLE_VIRTUAL_TERMINAL_INPUT: u32 = 0x0200;

    // Output console mode flags
    pub const ENABLE_PROCESSED_OUTPUT: u32 = 0x0001;
    pub const ENABLE_VIRTUAL_TERMINAL_PROCESSING: u32 = 0x0004;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        pub fn GetStdHandle(nStdHandle: u32) -> *mut c_void;
        pub fn GetConsoleMode(hConsoleHandle: *mut c_void, lpMode: *mut u32) -> i32;
        pub fn SetConsoleMode(hConsoleHandle: *mut c_void, dwMode: u32) -> i32;
    }
}

#[cfg(unix)]
mod unix_resize {
    use std::{
        ffi::{c_int, c_ulong, c_ushort},
        sync::atomic::{AtomicBool, Ordering},
    };

    const SIGWINCH: c_int = 28;
    const STDOUT_FILENO: c_int = 1;
    #[cfg(target_os = "macos")]
    const TIOCGWINSZ: c_ulong = 0x4008_7468;
    #[cfg(not(target_os = "macos"))]
    const TIOCGWINSZ: c_ulong = 0x5413;

    #[repr(C)]
    struct WinSize {
        ws_row: c_ushort,
        ws_col: c_ushort,
        ws_xpixel: c_ushort,
        ws_ypixel: c_ushort,
    }

    static RESIZED: AtomicBool = AtomicBool::new(false);

    extern "C" fn on_sigwinch(_sig: c_int) {
        RESIZED.store(true, Ordering::Release);
    }

    unsafe extern "C" {
        fn signal(sig: c_int, handler: extern "C" fn(c_int)) -> usize;
        fn ioctl(fd: c_int, request: c_ulong, ...) -> c_int;
    }

    pub(super) fn install() {
        RESIZED.store(false, Ordering::Release);
        // SAFETY: Installs an async-signal-safe atomic flag setter for SIGWINCH.
        unsafe {
            let _ = signal(SIGWINCH, on_sigwinch);
        }
    }

    pub(super) fn take_resized() -> bool {
        RESIZED.swap(false, Ordering::AcqRel)
    }

    pub(super) fn terminal_size() -> Option<(u16, u16)> {
        let mut ws = WinSize {
            ws_row: 0,
            ws_col: 0,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        // SAFETY: Standard TIOCGWINSZ ioctl on stdout writing into our WinSize struct.
        let rc = unsafe { ioctl(STDOUT_FILENO, TIOCGWINSZ, &mut ws) };
        if rc == 0 && ws.ws_row > 0 && ws.ws_col > 0 {
            Some((ws.ws_row, ws.ws_col))
        } else {
            None
        }
    }
}

#[cfg(not(unix))]
mod unix_resize {
    pub(super) fn install() {}
    pub(super) fn take_resized() -> bool {
        false
    }
    pub(super) fn terminal_size() -> Option<(u16, u16)> {
        None
    }
}

struct RawTermGuard {
    #[cfg(unix)]
    saved: Option<String>,
    #[cfg(windows)]
    saved_in: Option<(usize, u32)>,
    #[cfg(windows)]
    saved_out: Option<(usize, u32)>,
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
        #[cfg(windows)]
        {
            use win_console::*;
            if !io::stdin().is_terminal() {
                return Ok(Self {
                    saved_in: None,
                    saved_out: None,
                });
            }
            // SAFETY: Standard Win32 console handle queries and mode updates on inherited stdio.
            unsafe {
                let in_handle = GetStdHandle(STD_INPUT_HANDLE);
                if in_handle.is_null() || in_handle == INVALID_HANDLE_VALUE {
                    return Err(TuiError::Tty);
                }
                let mut orig_in: u32 = 0;
                if GetConsoleMode(in_handle, &mut orig_in) == 0 {
                    return Err(TuiError::Tty);
                }
                let raw_base =
                    orig_in & !(ENABLE_LINE_INPUT | ENABLE_ECHO_INPUT | ENABLE_PROCESSED_INPUT);
                let raw_vt = raw_base | ENABLE_VIRTUAL_TERMINAL_INPUT;
                if SetConsoleMode(in_handle, raw_vt) == 0
                    && SetConsoleMode(in_handle, raw_base) == 0
                {
                    return Err(TuiError::Tty);
                }

                let mut saved_out = None;
                let out_handle = GetStdHandle(STD_OUTPUT_HANDLE);
                if !out_handle.is_null() && out_handle != INVALID_HANDLE_VALUE {
                    let mut orig_out: u32 = 0;
                    if GetConsoleMode(out_handle, &mut orig_out) != 0 {
                        let vt_out = orig_out
                            | ENABLE_PROCESSED_OUTPUT
                            | ENABLE_VIRTUAL_TERMINAL_PROCESSING;
                        if SetConsoleMode(out_handle, vt_out) != 0 {
                            saved_out = Some((out_handle as usize, orig_out));
                        }
                    }
                }

                Ok(Self {
                    saved_in: Some((in_handle as usize, orig_in)),
                    saved_out,
                })
            }
        }
        #[cfg(not(any(unix, windows)))]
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
        #[cfg(windows)]
        {
            use std::ffi::c_void;
            use win_console::SetConsoleMode;
            let had_console = self.saved_in.is_some() || self.saved_out.is_some();
            if let Some((handle, mode)) = self.saved_in.take() {
                // SAFETY: Restores the exact console handle and mode saved during `enter()`.
                unsafe {
                    let _ = SetConsoleMode(handle as *mut c_void, mode);
                }
            }
            if had_console {
                let mut stdout = io::stdout();
                let _ = stdout.write_all(b"\x1b[?25h\x1b[0m\r\n");
                let _ = stdout.flush();
            }
            if let Some((handle, mode)) = self.saved_out.take() {
                // SAFETY: Restores the exact console handle and mode saved during `enter()`.
                unsafe {
                    let _ = SetConsoleMode(handle as *mut c_void, mode);
                }
            }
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
        unix_resize::install();

        let (tx, rx) = mpsc::channel::<Vec<u8>>(STDIN_CHANNEL_CAPACITY);
        thread::Builder::new()
            .name("rs5250-tui-stdin".to_owned())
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
                if unix_resize::take_resized() {
                    if let Some((rows, cols)) = unix_resize::terminal_size()
                        && let Some(body) = resize_to_input_body(&last_snapshot, rows, cols)
                        && let Ok(req) = json_request(body)
                    {
                        let _ = terminals::call_input(
                            api.clone(),
                            principal.clone(),
                            handle.to_owned(),
                            req,
                        )
                        .await;
                    }
                    // Force a repaint after terminal resize even if host version hasn't changed.
                    last_rendered_version = None;
                }
                if let Some(key) = parser.flush_expired_escape(Instant::now())
                    && let Some(body) = key_to_input_body(&last_snapshot, &key)
                    && let Ok(req) = json_request(body)
                {
                    let _ = terminals::call_input(
                        api.clone(),
                        principal.clone(),
                        handle.to_owned(),
                        req,
                    )
                    .await;
                }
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
    Escape,
    Enter,
    Tab,
    BackTab,
    Backspace,
    Delete,
    Insert,
    Home,
    End,
    PageUp,
    PageDown,
    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    Function(u8),
    Pa(u8),
    FieldExit,
    FieldPlus,
    FieldMinus,
    EraseEof,
    EraseInput,
    Reset,
    Attn,
    SysReq,
    Clear,
    Dup,
    Help,
    Print,
    Control(char),
    Text(String),
}

/// Incremental UTF-8 + ANSI escape sequence parser resilient to arbitrary `read()` boundaries.
#[derive(Default)]
pub(crate) struct KeyParser {
    buf: Vec<u8>,
    esc_since: Option<Instant>,
}

impl KeyParser {
    pub(crate) fn flush_expired_escape(&mut self, now: Instant) -> Option<TuiKey> {
        if self.buf.first() == Some(&0x1b)
            && self
                .esc_since
                .is_some_and(|since| now.saturating_duration_since(since) >= ESC_FLUSH_DELAY)
        {
            let standalone = self.buf.len() == 1;
            self.buf.clear();
            self.esc_since = None;
            if standalone {
                return Some(TuiKey::Escape);
            }
        }
        None
    }

    pub(crate) fn push(&mut self, chunk: &[u8], now: Instant) -> Vec<TuiKey> {
        let mut out = Vec::new();
        if let Some(esc) = self.flush_expired_escape(now) {
            out.push(esc);
        }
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
                        0x11 => Some(TuiKey::Quit),
                        b'\r' | b'\n' => Some(TuiKey::Enter),
                        b'\t' => Some(TuiKey::Tab),
                        0x08 | 0x7f => Some(TuiKey::Backspace),
                        0x01 => Some(TuiKey::Attn),
                        0x04 => Some(TuiKey::Dup),
                        0x05 => Some(TuiKey::FieldExit),
                        0x0b => Some(TuiKey::EraseEof),
                        0x0c => Some(TuiKey::Clear),
                        0x12 => Some(TuiKey::Reset),
                        0x13 => Some(TuiKey::SysReq),
                        0x02..=0x1a => Some(TuiKey::Control((b'a' + first - 1) as char)),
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
                        b"2~" => Some(TuiKey::Insert),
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
                        // F13–F24: xterm Shift+F1..F12 and VT220/rxvt sequences
                        b"1;2P" | b"11;2~" | b"25~" => Some(TuiKey::Function(13)),
                        b"1;2Q" | b"12;2~" | b"26~" => Some(TuiKey::Function(14)),
                        b"1;2R" | b"13;2~" | b"28~" => Some(TuiKey::Function(15)),
                        b"1;2S" | b"14;2~" | b"29~" => Some(TuiKey::Function(16)),
                        b"15;2~" | b"31~" => Some(TuiKey::Function(17)),
                        b"17;2~" | b"32~" => Some(TuiKey::Function(18)),
                        b"18;2~" | b"33~" => Some(TuiKey::Function(19)),
                        b"19;2~" | b"34~" => Some(TuiKey::Function(20)),
                        b"20;2~" => Some(TuiKey::Function(21)),
                        b"21;2~" => Some(TuiKey::Function(22)),
                        b"23;2~" => Some(TuiKey::Function(23)),
                        b"24;2~" => Some(TuiKey::Function(24)),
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
        b'+' => EscParse::Key(TuiKey::FieldPlus, 2),
        b'-' => EscParse::Key(TuiKey::FieldMinus, 2),
        b'h' | b'H' => EscParse::Key(TuiKey::Help, 2),
        b'p' | b'P' => EscParse::Key(TuiKey::Print, 2),
        b'i' | b'I' => EscParse::Key(TuiKey::EraseInput, 2),
        b'1' => EscParse::Key(TuiKey::Pa(1), 2),
        b'2' => EscParse::Key(TuiKey::Pa(2), 2),
        b'3' => EscParse::Key(TuiKey::Pa(3), 2),
        _ => EscParse::Unknown(2),
    }
}

/// Build a VT resize input request body from terminal `(rows, cols)`, reserving 1 row for the status bar.
pub(crate) fn resize_to_input_body(snapshot: &Value, rows: u16, cols: u16) -> Option<Value> {
    if snapshot.get("protocol").and_then(Value::as_str) != Some("vt") {
        return None;
    }
    let view = snapshot.get("view").filter(|v| !v.is_null())?;
    let version = view.get("version")?.as_str()?;
    let vt_rows = rows.saturating_sub(1).max(1);
    let vt_cols = cols.max(1);
    Some(json!({
        "version": version,
        "action": { "type": "resize", "rows": vt_rows, "columns": vt_cols }
    }))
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
                TuiKey::Quit | TuiKey::Escape | TuiKey::Pa(_) | TuiKey::Control(_) => return None,
                TuiKey::Text(text) => json!({ "type": "text", "text": text }),
                TuiKey::Enter => json!({ "type": "aid", "key": "Enter" }),
                TuiKey::Function(n) => json!({ "type": "aid", "key": format!("F{n}") }),
                TuiKey::PageUp => json!({ "type": "aid", "key": "PageUp" }),
                TuiKey::PageDown => json!({ "type": "aid", "key": "PageDown" }),
                TuiKey::Clear => json!({ "type": "aid", "key": "Clear" }),
                TuiKey::Attn => json!({ "type": "aid", "key": "Attn" }),
                TuiKey::SysReq => json!({ "type": "aid", "key": "SysReq" }),
                TuiKey::Help => json!({ "type": "aid", "key": "Help" }),
                TuiKey::Print => json!({ "type": "aid", "key": "Print" }),
                TuiKey::Tab => json!({ "type": "key", "key": "tab" }),
                TuiKey::BackTab => json!({ "type": "key", "key": "back_tab" }),
                TuiKey::Backspace => json!({ "type": "key", "key": "backspace" }),
                TuiKey::Delete => json!({ "type": "key", "key": "delete" }),
                TuiKey::Insert => json!({ "type": "key", "key": "insert" }),
                TuiKey::Home => json!({ "type": "key", "key": "home" }),
                TuiKey::End => json!({ "type": "key", "key": "end" }),
                TuiKey::ArrowUp => json!({ "type": "key", "key": "up" }),
                TuiKey::ArrowDown => json!({ "type": "key", "key": "down" }),
                TuiKey::ArrowLeft => json!({ "type": "key", "key": "left" }),
                TuiKey::ArrowRight => json!({ "type": "key", "key": "right" }),
                TuiKey::FieldExit => json!({ "type": "key", "key": "field_exit" }),
                TuiKey::FieldPlus => json!({ "type": "key", "key": "field_plus" }),
                TuiKey::FieldMinus => json!({ "type": "key", "key": "field_minus" }),
                TuiKey::EraseEof => json!({ "type": "key", "key": "erase_eof" }),
                TuiKey::EraseInput => json!({ "type": "key", "key": "erase_input" }),
                TuiKey::Reset => json!({ "type": "key", "key": "reset" }),
                TuiKey::Dup => json!({ "type": "key", "key": "dup" }),
            };
            Some(json!({ "version": version, "action": action }))
        }
        Some("tn3270") => {
            let version = view.get("version")?.as_str()?;
            let action = match key {
                TuiKey::Quit
                | TuiKey::Escape
                | TuiKey::End
                | TuiKey::FieldExit
                | TuiKey::FieldPlus
                | TuiKey::FieldMinus
                | TuiKey::Control(_) => return None,
                TuiKey::Text(text) => json!({ "type": "text", "text": text }),
                TuiKey::Enter => json!({ "type": "aid", "key": "Enter" }),
                TuiKey::Clear => json!({ "type": "aid", "key": "Clear" }),
                TuiKey::Attn => json!({ "type": "aid", "key": "Attn" }),
                TuiKey::SysReq => json!({ "type": "aid", "key": "SysReq" }),
                TuiKey::PageUp => json!({ "type": "aid", "key": "PageUp" }),
                TuiKey::PageDown => json!({ "type": "aid", "key": "PageDown" }),
                TuiKey::Help => json!({ "type": "aid", "key": "Help" }),
                TuiKey::Print => json!({ "type": "aid", "key": "Print" }),
                TuiKey::Pa(n) if (1..=3).contains(n) => {
                    json!({ "type": "aid", "key": format!("PA{n}") })
                }
                TuiKey::Pa(_) => return None,
                TuiKey::Function(n) => json!({ "type": "aid", "key": format!("F{n}") }),
                TuiKey::Tab => json!({ "type": "key", "key": "tab" }),
                TuiKey::BackTab => json!({ "type": "key", "key": "back_tab" }),
                TuiKey::Backspace => json!({ "type": "key", "key": "backspace" }),
                TuiKey::Delete => json!({ "type": "key", "key": "delete" }),
                TuiKey::Insert => json!({ "type": "key", "key": "insert" }),
                TuiKey::Home => json!({ "type": "key", "key": "home" }),
                TuiKey::ArrowUp => json!({ "type": "key", "key": "up" }),
                TuiKey::ArrowDown => json!({ "type": "key", "key": "down" }),
                TuiKey::ArrowLeft => json!({ "type": "key", "key": "left" }),
                TuiKey::ArrowRight => json!({ "type": "key", "key": "right" }),
                TuiKey::EraseEof => json!({ "type": "key", "key": "erase_eof" }),
                TuiKey::EraseInput => json!({ "type": "key", "key": "erase_input" }),
                TuiKey::Reset => json!({ "type": "key", "key": "reset" }),
                TuiKey::Dup => json!({ "type": "key", "key": "dup" }),
            };
            Some(json!({ "version": version, "action": action }))
        }
        Some("vt") => {
            let version = view.get("input_version")?.as_str()?;
            let ctrl = |ch: char| {
                json!({
                    "type": "key",
                    "key": ch.to_string(),
                    "modifiers": { "shift": false, "alt": false, "control": true }
                })
            };
            let action = match key {
                TuiKey::Quit
                | TuiKey::FieldPlus
                | TuiKey::FieldMinus
                | TuiKey::EraseInput
                | TuiKey::Pa(_)
                | TuiKey::Help
                | TuiKey::Print => return None,
                TuiKey::Text(text) => json!({ "type": "text", "text": text }),
                TuiKey::Escape => json!({ "type": "key", "key": "escape" }),
                TuiKey::Enter => json!({ "type": "key", "key": "enter" }),
                TuiKey::Tab => json!({ "type": "key", "key": "tab" }),
                TuiKey::BackTab => json!({
                    "type": "key",
                    "key": "tab",
                    "modifiers": { "shift": true, "alt": false, "control": false }
                }),
                TuiKey::Backspace => json!({ "type": "key", "key": "backspace" }),
                TuiKey::Delete => json!({ "type": "key", "key": "delete" }),
                TuiKey::Insert => json!({ "type": "key", "key": "insert" }),
                TuiKey::Home => json!({ "type": "key", "key": "home" }),
                TuiKey::End => json!({ "type": "key", "key": "end" }),
                TuiKey::PageUp => json!({ "type": "key", "key": "page_up" }),
                TuiKey::PageDown => json!({ "type": "key", "key": "page_down" }),
                TuiKey::ArrowUp => json!({ "type": "key", "key": "up" }),
                TuiKey::ArrowDown => json!({ "type": "key", "key": "down" }),
                TuiKey::ArrowLeft => json!({ "type": "key", "key": "left" }),
                TuiKey::ArrowRight => json!({ "type": "key", "key": "right" }),
                TuiKey::Function(n) if (1..=20).contains(n) => {
                    json!({ "type": "key", "key": format!("F{n}") })
                }
                TuiKey::Function(_) => return None,
                // Pass Ctrl+key chords through cleanly to VT sessions
                TuiKey::Attn => ctrl('a'),
                TuiKey::Dup => ctrl('d'),
                TuiKey::FieldExit => ctrl('e'),
                TuiKey::EraseEof => ctrl('k'),
                TuiKey::Clear => ctrl('l'),
                TuiKey::Reset => ctrl('r'),
                TuiKey::SysReq => ctrl('s'),
                TuiKey::Control(ch) => ctrl(*ch),
            };
            Some(json!({ "version": version, "action": action }))
        }
        _ => None,
    }
}

/// Build ANSI SGR parameter sequence (without leading `\x1b[` or trailing `m`) for a cell.
/// Returns `None` when the cell has no SGR attributes (default appearance or minimal 2-elem cell).
fn cell_sgr_params(cell: &[Value]) -> Option<String> {
    if cell.len() == 4 {
        // TN5250 Cell(text, width, color_u8, style_u8)
        let color = cell[2].as_u64().unwrap_or(0);
        let style = cell[3].as_u64().unwrap_or(0);
        if color == 0 && style == 0 {
            return None;
        }
        let mut params = String::new();
        let push = |p: &mut String, code: &str| {
            if !p.is_empty() {
                p.push(';');
            }
            p.push_str(code);
        };
        if style & 1 != 0 {
            push(&mut params, "7"); // reverse
        }
        if style & 2 != 0 {
            push(&mut params, "4"); // underline
        }
        if style & 4 != 0 {
            push(&mut params, "5"); // blink
        }
        match color {
            1 => {
                // High-intensity White
                push(&mut params, "1");
                push(&mut params, "37");
            }
            2 => push(&mut params, "31"), // Red
            3 => push(&mut params, "36"), // Turquoise / Cyan
            4 => push(&mut params, "33"), // Yellow
            5 => push(&mut params, "35"), // Pink / Magenta
            6 => push(&mut params, "34"), // Blue
            _ => {}                       // 0 = default Green
        }
        return (!params.is_empty()).then_some(params);
    }

    if cell.len() >= 5 {
        // TN3270 / VT Cell(text, width, fg_ink, bg_ink, style_u16)
        let fg = &cell[2];
        let bg = &cell[3];
        let style = cell[4].as_u64().unwrap_or(0);
        if fg.is_null() && bg.is_null() && style == 0 {
            return None;
        }
        let mut params = String::new();
        let push = |p: &mut String, code: &str| {
            if !p.is_empty() {
                p.push(';');
            }
            p.push_str(code);
        };
        if style & (1 << 3) != 0 {
            push(&mut params, "1"); // bold
        }
        if style & (1 << 4) != 0 {
            push(&mut params, "2"); // dim
        }
        if style & (1 << 5) != 0 {
            push(&mut params, "3"); // italic
        }
        if style & (1 << 1) != 0 {
            push(&mut params, "4"); // underline
        }
        if style & (1 << 2) != 0 {
            push(&mut params, "5"); // blink
        }
        if style & (1 << 0) != 0 {
            push(&mut params, "7"); // reverse
        }
        if style & (1 << 6) != 0 {
            push(&mut params, "9"); // strikethrough
        }
        append_ink_sgr(&mut params, fg, false);
        append_ink_sgr(&mut params, bg, true);
        return (!params.is_empty()).then_some(params);
    }

    None
}

fn append_ink_sgr(params: &mut String, ink: &Value, is_bg: bool) {
    let push = |p: &mut String, code: &str| {
        if !p.is_empty() {
            p.push(';');
        }
        p.push_str(code);
    };
    if let Some(idx) = ink.as_u64() {
        let code = if idx < 8 {
            format!("{}", (if is_bg { 40 } else { 30 }) + idx)
        } else if idx < 16 {
            format!("{}", (if is_bg { 100 } else { 90 }) + (idx - 8))
        } else if idx <= 255 {
            format!("{};5;{idx}", if is_bg { 48 } else { 38 })
        } else {
            return;
        };
        push(params, &code);
    } else if let Some(rgb) = ink.as_array()
        && rgb.len() == 3
        && let (Some(r), Some(g), Some(b)) = (rgb[0].as_u64(), rgb[1].as_u64(), rgb[2].as_u64())
    {
        let code = format!("{};2;{r};{g};{b}", if is_bg { 48 } else { 38 });
        push(params, &code);
    }
}

/// Render a masked snapshot (`View` or `VersionedFrame`) into an ANSI/VT100 frame using `\r\n`.
pub(crate) fn render_frame(session_label: &str, snapshot: &Value) -> String {
    let mut out = String::with_capacity(4096);
    out.push_str("\x1b[H\x1b[2J");

    let Some(view) = snapshot.get("view").filter(|v| !v.is_null()) else {
        out.push_str(&format!(
            "\x1b[7m[rs5250-tui] {session_label} | connecting | Ctrl+Q: quit\x1b[0m\r\n"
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
            let mut active_sgr: Option<String> = None;
            for c in 0..cols {
                let Some(cell) = cells.get(start.saturating_add(c)).and_then(Value::as_array)
                else {
                    if active_sgr.take().is_some() {
                        out.push_str("\x1b[0m");
                    }
                    out.push(' ');
                    continue;
                };
                let width = cell.get(1).and_then(Value::as_u64).unwrap_or(1) as usize;
                if width == 0 {
                    continue;
                }
                let next_sgr = cell_sgr_params(cell);
                if next_sgr != active_sgr {
                    match &next_sgr {
                        Some(params) => {
                            out.push_str("\x1b[0;");
                            out.push_str(params);
                            out.push('m');
                        }
                        None => out.push_str("\x1b[0m"),
                    }
                    active_sgr = next_sgr;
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
            if active_sgr.is_some() {
                out.push_str("\x1b[0m");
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
        "\x1b[7m[rs5250-tui] {session_label} | {proto} | v{version} | ({cur_row},{cur_col}) | Ctrl+Q: quit\x1b[0m"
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

        // Standalone ESC flushes as TuiKey::Escape only after ESC_FLUSH_DELAY.
        assert_eq!(p.push(&[0x1b], now), vec![]);
        assert_eq!(p.flush_expired_escape(now + Duration::from_millis(10)), None);
        assert_eq!(
            p.push(b"OP", now + Duration::from_millis(10)),
            vec![TuiKey::Function(1)]
        );
        assert_eq!(p.push(&[0x1b], now), vec![]);
        assert_eq!(
            p.flush_expired_escape(now + Duration::from_millis(60)),
            Some(TuiKey::Escape)
        );
        assert_eq!(
            p.push(b"x", now + Duration::from_millis(60)),
            vec![TuiKey::Text("x".to_owned())]
        );
        // Standalone ESC followed by delayed text emits Escape then Text via push().
        assert_eq!(p.push(&[0x1b], now), vec![]);
        assert_eq!(
            p.push(b"i", now + Duration::from_millis(60)),
            vec![TuiKey::Escape, TuiKey::Text("i".to_owned())]
        );
        // Ctrl+C (0x03) maps to Control('c') for VT SIGINT; Ctrl+Q (0x11) remains Quit.
        assert_eq!(
            p.push(&[0x03, 0x11], now),
            vec![TuiKey::Control('c'), TuiKey::Quit]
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

        // TN3270 ignores unsupported End cleanly, and maps PageUp/PageDown/Help/Print.
        let tn3270 = json!({ "state": "open", "protocol": "tn3270", "view": { "version": "2" } });
        assert_eq!(key_to_input_body(&tn3270, &TuiKey::End), None);
        assert_eq!(
            key_to_input_body(&tn3270, &TuiKey::Function(1)),
            Some(json!({ "version": "2", "action": { "type": "aid", "key": "F1" } }))
        );
        assert_eq!(
            key_to_input_body(&tn3270, &TuiKey::PageUp),
            Some(json!({ "version": "2", "action": { "type": "aid", "key": "PageUp" } }))
        );
        assert_eq!(
            key_to_input_body(&tn3270, &TuiKey::PageDown),
            Some(json!({ "version": "2", "action": { "type": "aid", "key": "PageDown" } }))
        );
        assert_eq!(
            key_to_input_body(&tn3270, &TuiKey::Help),
            Some(json!({ "version": "2", "action": { "type": "aid", "key": "Help" } }))
        );
        assert_eq!(
            key_to_input_body(&tn3270, &TuiKey::Print),
            Some(json!({ "version": "2", "action": { "type": "aid", "key": "Print" } }))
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
        assert!(frame.contains("[rs5250-tui] vt1 | vt | v2 | (2,2)"));
        assert!(frame.ends_with("\x1b[2;2H"));
    }

    #[test]
    fn key_parser_decodes_f13_to_f24_and_5250_keys_and_vt_ctrl() {
        let now = Instant::now();
        let mut p = KeyParser::default();

        // F13–F24 xterm Shift+F1..F12
        let xterm_f13_f24 = b"\x1b[1;2P\x1b[1;2Q\x1b[1;2R\x1b[1;2S\x1b[15;2~\x1b[17;2~\x1b[18;2~\x1b[19;2~\x1b[20;2~\x1b[21;2~\x1b[23;2~\x1b[24;2~";
        let expected: Vec<TuiKey> = (13..=24).map(TuiKey::Function).collect();
        assert_eq!(p.push(xterm_f13_f24, now), expected);

        // VT220/rxvt F13–F20 (\x1b[25~..\x1b[34~)
        let vt220_f13_f20 = b"\x1b[25~\x1b[26~\x1b[28~\x1b[29~\x1b[31~\x1b[32~\x1b[33~\x1b[34~";
        let expected_vt220: Vec<TuiKey> = (13..=20).map(TuiKey::Function).collect();
        assert_eq!(p.push(vt220_f13_f20, now), expected_vt220);

        // 5250 keys: FieldExit (Ctrl+E), FieldPlus (Alt++), FieldMinus (Alt+-),
        // EraseEof (Ctrl+K), Insert (\x1b[2~), Reset (Ctrl+R), Attn (Ctrl+A),
        // SysReq (Ctrl+S), Clear (Ctrl+L), Dup (Ctrl+D), Help (Alt+H), Print (Alt+P)
        let seq = b"\x05\x1b+\x1b-\x0b\x1b[2~\x12\x01\x13\x0c\x04\x1bh\x1bp";
        assert_eq!(
            p.push(seq, now),
            vec![
                TuiKey::FieldExit,
                TuiKey::FieldPlus,
                TuiKey::FieldMinus,
                TuiKey::EraseEof,
                TuiKey::Insert,
                TuiKey::Reset,
                TuiKey::Attn,
                TuiKey::SysReq,
                TuiKey::Clear,
                TuiKey::Dup,
                TuiKey::Help,
                TuiKey::Print,
            ]
        );

        // Generic Ctrl+key for VT pass-through (Ctrl+Z = 0x1a, Ctrl+U = 0x15)
        assert_eq!(
            p.push(&[0x1a, 0x15], now),
            vec![TuiKey::Control('z'), TuiKey::Control('u')]
        );
    }

    #[test]
    fn key_to_input_body_maps_5250_keys_and_vt_ctrl_passthrough() {
        let tn5250 = json!({ "state": "open", "view": { "version": "9" } });
        assert_eq!(
            key_to_input_body(&tn5250, &TuiKey::Function(24)),
            Some(json!({ "version": "9", "action": { "type": "aid", "key": "F24" } }))
        );
        assert_eq!(
            key_to_input_body(&tn5250, &TuiKey::FieldExit),
            Some(json!({ "version": "9", "action": { "type": "key", "key": "field_exit" } }))
        );
        assert_eq!(
            key_to_input_body(&tn5250, &TuiKey::FieldPlus),
            Some(json!({ "version": "9", "action": { "type": "key", "key": "field_plus" } }))
        );
        assert_eq!(
            key_to_input_body(&tn5250, &TuiKey::FieldMinus),
            Some(json!({ "version": "9", "action": { "type": "key", "key": "field_minus" } }))
        );
        assert_eq!(
            key_to_input_body(&tn5250, &TuiKey::EraseEof),
            Some(json!({ "version": "9", "action": { "type": "key", "key": "erase_eof" } }))
        );
        assert_eq!(
            key_to_input_body(&tn5250, &TuiKey::Insert),
            Some(json!({ "version": "9", "action": { "type": "key", "key": "insert" } }))
        );
        assert_eq!(
            key_to_input_body(&tn5250, &TuiKey::Reset),
            Some(json!({ "version": "9", "action": { "type": "key", "key": "reset" } }))
        );
        assert_eq!(
            key_to_input_body(&tn5250, &TuiKey::Attn),
            Some(json!({ "version": "9", "action": { "type": "aid", "key": "Attn" } }))
        );
        assert_eq!(
            key_to_input_body(&tn5250, &TuiKey::SysReq),
            Some(json!({ "version": "9", "action": { "type": "aid", "key": "SysReq" } }))
        );
        assert_eq!(
            key_to_input_body(&tn5250, &TuiKey::Clear),
            Some(json!({ "version": "9", "action": { "type": "aid", "key": "Clear" } }))
        );
        assert_eq!(
            key_to_input_body(&tn5250, &TuiKey::Dup),
            Some(json!({ "version": "9", "action": { "type": "key", "key": "dup" } }))
        );
        assert_eq!(
            key_to_input_body(&tn5250, &TuiKey::Help),
            Some(json!({ "version": "9", "action": { "type": "aid", "key": "Help" } }))
        );
        assert_eq!(
            key_to_input_body(&tn5250, &TuiKey::Print),
            Some(json!({ "version": "9", "action": { "type": "aid", "key": "Print" } }))
        );

        let vt = json!({ "state": "open", "protocol": "vt", "view": { "version": "3", "input_version": "vt-4" } });
        assert_eq!(
            key_to_input_body(&vt, &TuiKey::Control('z')),
            Some(json!({
                "version": "vt-4",
                "action": { "type": "key", "key": "z", "modifiers": { "shift": false, "alt": false, "control": true } }
            }))
        );
        assert_eq!(
            key_to_input_body(&vt, &TuiKey::Clear),
            Some(json!({
                "version": "vt-4",
                "action": { "type": "key", "key": "l", "modifiers": { "shift": false, "alt": false, "control": true } }
            }))
        );
        assert_eq!(
            key_to_input_body(&vt, &TuiKey::Control('c')),
            Some(json!({
                "version": "vt-4",
                "action": { "type": "key", "key": "c", "modifiers": { "shift": false, "alt": false, "control": true } }
            }))
        );
        assert_eq!(
            key_to_input_body(&vt, &TuiKey::Escape),
            Some(json!({
                "version": "vt-4",
                "action": { "type": "key", "key": "escape" }
            }))
        );
        assert_eq!(key_to_input_body(&tn5250, &TuiKey::Control('c')), None);
        assert_eq!(key_to_input_body(&tn5250, &TuiKey::Escape), None);
    }

    #[test]
    fn render_frame_emits_sgr_attributes_for_tn5250_and_vt_cells() {
        // TN5250 4-elem cells: [char, width, color_u8, style_u8]
        // color 1 = high-intensity white (1;37), color 2 = red (31), style 1 = reverse (7), style 2 = underline (4)
        let tn5250 = json!({
            "state": "open",
            "view": {
                "version": "1",
                "rows": 1,
                "cols": 4,
                "cursor": 0,
                "cells": [
                    ["N", 1, 0, 0],
                    ["R", 1, 2, 1],
                    ["U", 1, 0, 2],
                    ["W", 1, 1, 0]
                ]
            }
        });
        let frame = render_frame("disp1", &tn5250);
        assert!(frame.contains("N\x1b[0;7;31mR\x1b[0;4mU\x1b[0;1;37mW\x1b[0m\r\n"));

        // VT 5-elem cells: [text, width, fg_ink, bg_ink, style_u16]
        // style: bit 0 = reverse, bit 1 = underline, bit 3 = bold
        let vt = json!({
            "state": "open",
            "protocol": "vt",
            "view": {
                "version": "1",
                "rows": 1,
                "cols": 2,
                "cursor": 0,
                "cells": [
                    ["B", 1, 1, null, 8],
                    ["X", 1, null, null, 0]
                ]
            }
        });
        let vt_frame = render_frame("vt1", &vt);
        assert!(vt_frame.contains("\x1b[0;1;31mB\x1b[0mX\r\n"));
    }

    #[test]
    fn tn3270_extended_keys_and_vt_resize_map_correctly() {
        let now = Instant::now();
        let mut p = KeyParser::default();
        assert_eq!(
            p.push(b"\x1b1\x1b2\x1b3\x1bi", now),
            vec![
                TuiKey::Pa(1),
                TuiKey::Pa(2),
                TuiKey::Pa(3),
                TuiKey::EraseInput,
            ]
        );

        let tn3270 = json!({ "state": "open", "protocol": "tn3270", "view": { "version": "4" } });
        assert_eq!(
            key_to_input_body(&tn3270, &TuiKey::Reset),
            Some(json!({ "version": "4", "action": { "type": "key", "key": "reset" } }))
        );
        assert_eq!(
            key_to_input_body(&tn3270, &TuiKey::Attn),
            Some(json!({ "version": "4", "action": { "type": "aid", "key": "Attn" } }))
        );
        assert_eq!(
            key_to_input_body(&tn3270, &TuiKey::SysReq),
            Some(json!({ "version": "4", "action": { "type": "aid", "key": "SysReq" } }))
        );
        for n in 1..=3 {
            assert_eq!(
                key_to_input_body(&tn3270, &TuiKey::Pa(n)),
                Some(json!({ "version": "4", "action": { "type": "aid", "key": format!("PA{n}") } }))
            );
        }
        assert_eq!(
            key_to_input_body(&tn3270, &TuiKey::EraseInput),
            Some(json!({ "version": "4", "action": { "type": "key", "key": "erase_input" } }))
        );

        let vt = json!({ "state": "open", "protocol": "vt", "view": { "version": "9", "input_version": "vt-3" } });
        assert_eq!(
            resize_to_input_body(&vt, 40, 120),
            Some(json!({ "version": "9", "action": { "type": "resize", "rows": 39, "columns": 120 } }))
        );
        assert_eq!(resize_to_input_body(&tn3270, 40, 120), None);
    }
}
