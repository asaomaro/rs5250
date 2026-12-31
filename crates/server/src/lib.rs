//! Rust owns the loopback HTTP service, native settings and application authority.
mod application;
pub mod arguments;
mod assets;
pub mod authority;
pub mod mcp_stdio;
mod printer;
pub mod settings;
mod terminal;
pub mod tui;

use assets::Snapshot;
use axum::{
    Json, Router,
    body::{Body, HttpBody},
    extract::State,
    http::{Method, StatusCode, Uri, header},
    response::{IntoResponse, Response},
};
use serde_json::json;
use settings::{Authentication, SecretKey, SettingsError, SettingsStore};
use std::{
    fmt, fs, io,
    io::Read,
    net::TcpListener,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};
use tokio::{runtime, sync::oneshot, task::AbortHandle};
use zeroize::Zeroizing;

#[derive(Clone, Debug)]
pub struct ServerOptions {
    pub web_root: PathBuf,
    pub port: u16,
    pub state_dir: Option<PathBuf>,
}

/// 実パスやOSエラーの内容を利用者／ログへ流さない起動エラー分類。
#[derive(Debug, PartialEq, Eq)]
pub enum ServerError {
    Cancelled,
    InvalidAssets,
    AssetLimit,
    Bind,
    Runtime,
    AccountStateRequired,
    InvalidHostCa,
    Settings(SettingsError),
}

impl fmt::Display for ServerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Cancelled => "サーバーの起動を取り消しました",
            Self::InvalidAssets => "静的資産を読み込めません",
            Self::AssetLimit => "静的資産が読込上限を超えています",
            Self::Bind => "サーバーの待受けを開始できません",
            Self::Runtime => "サーバーの実行環境を開始できません",
            Self::AccountStateRequired => "認証付き起動には設定の保存先を指定してください",
            Self::InvalidHostCa => "ホストのCA証明書を読み込めません",
            Self::Settings(error) => {
                return write!(f, "設定の保存先を開けません（{}）", error.code());
            }
        })
    }
}
impl std::error::Error for ServerError {}

pub struct RunningServer {
    url: String,
    stop: Option<oneshot::Sender<()>>,
    task: AbortHandle,
    finished: mpsc::Receiver<()>,
    thread: Option<thread::JoinHandle<()>>,
    settings: Option<Arc<Mutex<SettingsStore>>>,
    writes: Arc<application::Writes>,
}

impl RunningServer {
    /// 資産検証後にloopback listenerを確保し、専用runtimeのHTTP taskを所有する。
    pub fn start(options: &ServerOptions) -> Result<Self, ServerError> {
        Self::start_cancellable(options, &AtomicBool::new(false))
    }

    /// 資産走査・最大64KiBごとの読込・bind前で中止を確認し、起動後なら停止して返す。
    /// filesystemの各同期syscall自体は中断できないため、停止までの厳密な時間上限は保証しない。
    pub fn start_cancellable(
        options: &ServerOptions,
        cancelled: &AtomicBool,
    ) -> Result<Self, ServerError> {
        Self::start_with_access(options, Authentication::Local, None, cancelled)
    }

    /// Choose the application's trust mode before binding an HTTP listener (explicit CA only).
    pub fn start_with_access(
        options: &ServerOptions,
        authentication: Authentication,
        host_ca_der: Option<&Path>,
        cancelled: &AtomicBool,
    ) -> Result<Self, ServerError> {
        check_cancelled(cancelled)?;
        let host_trust = host_ca_der.map(open_host_trust).transpose()?;
        Self::start_inner(options, authentication, host_trust, cancelled)
    }

    /// Start the server using OS native root CA certificates plus any explicit `--host-ca-der`.
    pub fn start_with_system_trust(
        options: &ServerOptions,
        authentication: Authentication,
        host_ca_der: Option<&Path>,
        cancelled: &AtomicBool,
    ) -> Result<Self, ServerError> {
        check_cancelled(cancelled)?;
        let host_trust = open_host_trust_with_os_roots(host_ca_der)?;
        Self::start_inner(options, authentication, host_trust, cancelled)
    }

    fn start_inner(
        options: &ServerOptions,
        authentication: Authentication,
        host_trust: Option<application::HostTrust>,
        cancelled: &AtomicBool,
    ) -> Result<Self, ServerError> {
        check_cancelled(cancelled)?;
        if authentication == Authentication::Authenticated && options.state_dir.is_none() {
            return Err(ServerError::AccountStateRequired);
        }
        let snapshot = if options.web_root.as_os_str().is_empty() {
            Snapshot::embedded(cancelled)?
        } else {
            if let Some(root) = options.state_dir.as_deref() {
                reject_state_inside_assets(root, &options.web_root)?;
            }
            Snapshot::load(&options.web_root, cancelled)?
        };
        check_cancelled(cancelled)?;
        let store = options
            .state_dir
            .as_deref()
            .map(|root| open_settings(root, authentication))
            .transpose()?;
        let (authority, settings) = match authentication {
            Authentication::Local => (
                authority::Authority::local().map_err(|_| ServerError::Runtime)?,
                store.map(|store| Arc::new(Mutex::new(store))),
            ),
            Authentication::Authenticated => {
                let authority = authority::Authority::authenticated(
                    store.ok_or(ServerError::AccountStateRequired)?,
                )
                .map_err(|error| match error {
                    authority::Error::Settings(error) => ServerError::Settings(error),
                    _ => ServerError::Runtime,
                })?;
                let settings = authority.settings();
                (authority, settings)
            }
        };
        let settings_api = settings
            .as_ref()
            .cloned()
            .map(|store| application::SettingsApi::new(store, host_trust))
            .transpose()
            .map_err(|_| ServerError::Runtime)?;
        check_cancelled(cancelled)?;
        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, options.port))
            .map_err(|_| ServerError::Bind)?;
        let address = listener.local_addr().map_err(|_| ServerError::Bind)?;
        let url = format!("http://{address}/");
        listener
            .set_nonblocking(true)
            .map_err(|_| ServerError::Bind)?;
        check_cancelled(cancelled)?;
        let runtime = runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_io()
            .enable_time()
            .build()
            .map_err(|_| ServerError::Runtime)?;
        let listener = {
            let _entered = runtime.enter();
            tokio::net::TcpListener::from_std(listener).map_err(|_| ServerError::Bind)?
        };
        let (stop, stop_rx) = oneshot::channel();
        let writes = Arc::new(application::Writes::default());
        let api_writes = writes.clone();
        let task = runtime.spawn(async move {
            let terminal = authority.is_local().then(terminal::Terminal::new);
            let api = application::Api::new(address, authority, api_writes, settings_api);
            let app = Router::new()
                .fallback(handle)
                .with_state(snapshot)
                .nest("/api", api.routes(terminal.clone()))
                .merge(api.mcp_streamable_routes());
            let expiry = tokio::spawn(api.clone().sweep());
            let _ = axum::serve(listener, app)
                .with_graceful_shutdown(async move {
                    let _ = stop_rx.await;
                    if let Some(terminal) = terminal {
                        terminal.shutdown().await;
                    }
                    api.shutdown().await;
                })
                .await;
            expiry.abort();
        });
        let abort = task.abort_handle();
        let (finished_tx, finished) = mpsc::channel();
        let owner_writes = writes.clone();
        // Runtimeは専用threadで停止する。GUI側や既存Tokio task内からDropしても
        // nested block_on／runtime破棄のpanicを起こさないため。
        let thread = thread::Builder::new()
            .name("ts5250-http-owner".to_owned())
            .spawn(move || {
                let _ = runtime.block_on(task);
                owner_writes.close();
                runtime.shutdown_timeout(Duration::from_millis(100));
                owner_writes.wait();
                let _ = finished_tx.send(());
            })
            .map_err(|_| ServerError::Runtime)?;
        let mut server = Self {
            url,
            stop: Some(stop),
            task: abort,
            finished,
            thread: Some(thread),
            settings,
            writes,
        };
        if cancelled.load(Ordering::Acquire) {
            server.shutdown();
            return Err(ServerError::Cancelled);
        }
        Ok(server)
    }

    /// このinstanceが実際に確保したloopback URLを返す。
    pub fn url(&self) -> &str {
        &self.url
    }

    /// HTTPを所有するthreadの終了を検出する（停止後もtrue）。
    pub fn is_finished(&self) -> bool {
        self.thread
            .as_ref()
            .is_none_or(thread::JoinHandle::is_finished)
    }

    /// Borrow the configured state owned by this server instance.
    pub fn settings(&self) -> Option<MutexGuard<'_, SettingsStore>> {
        self.settings.as_ref()?.lock().ok()
    }

    /// Stop accepting writes before shutdown. Accepted disk commits retain ownership until settled.
    pub fn shutdown(&mut self) {
        let Some(thread) = self.thread.take() else {
            return;
        };
        self.writes.close();
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if self.finished.recv_timeout(Duration::from_secs(2)).is_err() {
            self.task.abort();
        }
        let _ = thread.join();
        drop(self.settings.take());
    }
}

fn reject_state_inside_assets(root: &Path, web_root: &Path) -> Result<(), ServerError> {
    let web_root = fs::canonicalize(web_root).map_err(|_| ServerError::InvalidAssets)?;
    let invalid = ServerError::Settings(SettingsError::InvalidStorage);
    let state = match fs::canonicalize(root) {
        Ok(path) => path,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let absolute = std::path::absolute(root)
                .map_err(|_| ServerError::Settings(SettingsError::InvalidStorage))?;
            let mut cur = absolute.as_path();
            let mut tail = Vec::new();
            loop {
                match fs::canonicalize(cur) {
                    Ok(mut base) => {
                        for segment in tail.into_iter().rev() {
                            base.push(segment);
                        }
                        break base;
                    }
                    Err(err) if err.kind() == io::ErrorKind::NotFound => {
                        let (Some(parent), Some(name)) = (cur.parent(), cur.file_name()) else {
                            return Err(invalid);
                        };
                        tail.push(name.to_os_string());
                        cur = parent;
                    }
                    Err(_) => return Err(ServerError::Settings(SettingsError::StorageUnavailable)),
                }
            }
        }
        Err(_) => return Err(invalid),
    };
    // D7: even an existing state path must be checked before static assets are read.
    if state.starts_with(web_root) {
        return Err(invalid);
    }
    Ok(())
}

pub(crate) fn open_settings(
    root: &Path,
    authentication: Authentication,
) -> Result<SettingsStore, ServerError> {
    let key = std::env::var_os("TS5250_STATE_KEY")
        .map(|value| {
            let text = value
                .into_string()
                .map(Zeroizing::new)
                .map_err(|_| SettingsError::InvalidKey)?;
            SecretKey::from_hex(&text)
        })
        .transpose()
        .map_err(ServerError::Settings)?;
    SettingsStore::open(root, authentication, key).map_err(ServerError::Settings)
}

fn read_host_ca_der(path: &Path) -> Result<Vec<u8>, ServerError> {
    const MAX_DER: u64 = 65_536;
    let metadata = fs::metadata(path).map_err(|_| ServerError::InvalidHostCa)?;
    if !metadata.is_file() || metadata.len() == 0 || metadata.len() > MAX_DER {
        return Err(ServerError::InvalidHostCa);
    }
    let mut der = Vec::new();
    fs::File::open(path)
        .map_err(|_| ServerError::InvalidHostCa)?
        .take(MAX_DER + 1)
        .read_to_end(&mut der)
        .map_err(|_| ServerError::InvalidHostCa)?;
    Ok(der)
}

pub(crate) fn open_host_trust(path: &Path) -> Result<application::HostTrust, ServerError> {
    let der = read_host_ca_der(path)?;
    application::HostTrust::from_der(&der).ok_or(ServerError::InvalidHostCa)
}

pub(crate) fn open_host_trust_with_os_roots(
    path: Option<&Path>,
) -> Result<Option<application::HostTrust>, ServerError> {
    let extra_der = path.map(read_host_ca_der).transpose()?;
    let os_ders = application::HostTrust::load_os_root_ca_ders();
    let trust = application::HostTrust::from_der_list(&os_ders, extra_der.as_deref());
    if extra_der.is_some() && trust.is_none() {
        return Err(ServerError::InvalidHostCa);
    }
    Ok(trust)
}

/// 同期起動の各境界で同じ中止判定を使い、GUI終了後の資産読込を続けない。
pub(crate) fn check_cancelled(cancelled: &AtomicBool) -> Result<(), ServerError> {
    if cancelled.load(Ordering::Acquire) {
        Err(ServerError::Cancelled)
    } else {
        Ok(())
    }
}

impl Drop for RunningServer {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// APIは静的fallbackより先に分類し、未移植の機能をHTML成功応答で隠さない。
async fn handle(State(snapshot): State<Snapshot>, method: Method, uri: Uri) -> Response {
    let path = match decode_path(uri.path()) {
        Ok(path) => path,
        Err(()) => {
            return error(
                StatusCode::BAD_REQUEST,
                "INVALID_PATH",
                "要求のパスが不正です",
                method == Method::HEAD,
            );
        }
    };
    let head = method == Method::HEAD;
    let read = method == Method::GET || head;
    let api = (path == "/healthz").then(|| json!({"status":"ok"}));
    let mut response = if let Some(value) = api {
        if read {
            Json(value).into_response()
        } else {
            unsupported()
        }
    } else if path == "/ws"
        || path.starts_with("/ws/")
        || path == "/mcp"
        || path.starts_with("/mcp/")
    {
        unsupported()
    } else if path == "/api" || path.starts_with("/api/") {
        json_error(
            StatusCode::NOT_FOUND,
            "NOT_FOUND",
            "要求されたAPIはありません",
        )
    } else if !read {
        let mut response = json_error(
            StatusCode::METHOD_NOT_ALLOWED,
            "METHOD_NOT_ALLOWED",
            "静的資産への書込はできません",
        );
        response
            .headers_mut()
            .insert(header::ALLOW, header::HeaderValue::from_static("GET, HEAD"));
        response
    } else if let Some(asset) = snapshot.get(&path) {
        let mut response = Body::from(asset.bytes.clone()).into_response();
        response.headers_mut().insert(
            header::CONTENT_TYPE,
            header::HeaderValue::from_static(asset.mime),
        );
        response.headers_mut().insert(
            header::CONTENT_LENGTH,
            header::HeaderValue::from(asset.bytes.len()),
        );
        if asset.html {
            response.headers_mut().insert(
                header::CACHE_CONTROL,
                header::HeaderValue::from_static("no-cache"),
            );
            let csp = if matches!(path.as_str(), "/" | "/index.html" | "/embed.html") {
                "default-src 'self'; connect-src 'self' ws: wss:; img-src 'self' blob:; frame-src 'self' blob:; style-src 'self' 'unsafe-inline'; object-src 'none'; base-uri 'none'; frame-ancestors 'self' vscode-webview: vscode-file: https://*.vscode-cdn.net http://127.0.0.1:* http://localhost:*; form-action 'self'"
            } else {
                "default-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'"
            };
            response.headers_mut().insert(
                header::CONTENT_SECURITY_POLICY,
                header::HeaderValue::from_static(csp),
            );
        }
        response
    } else {
        json_error(
            StatusCode::NOT_FOUND,
            "NOT_FOUND",
            "要求された資産はありません",
        )
    };
    response.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        header::HeaderValue::from_static("nosniff"),
    );
    if let Some(length) = response.body().size_hint().exact() {
        response
            .headers_mut()
            .insert(header::CONTENT_LENGTH, header::HeaderValue::from(length));
    }
    if head {
        *response.body_mut() = Body::empty();
    }
    response
}

fn unsupported() -> Response {
    json_error(
        StatusCode::NOT_IMPLEMENTED,
        "NOT_IMPLEMENTED",
        "この機能はまだ利用できません",
    )
}

fn json_error(status: StatusCode, code: &str, message: &str) -> Response {
    (status, Json(json!({"error":message, "code":code}))).into_response()
}

fn error(status: StatusCode, code: &str, message: &str, head: bool) -> Response {
    let mut response = json_error(status, code, message);
    response.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        header::HeaderValue::from_static("nosniff"),
    );
    if let Some(length) = response.body().size_hint().exact() {
        response
            .headers_mut()
            .insert(header::CONTENT_LENGTH, header::HeaderValue::from(length));
    }
    if head {
        *response.body_mut() = Body::empty();
    }
    response
}

/// 一段だけdecodeし、別表現での階層変更を許さない。入力はログへechoしない。
fn decode_path(path: &str) -> Result<String, ()> {
    let input = path.as_bytes();
    let mut out = Vec::with_capacity(input.len());
    let mut i = 0;
    while i < input.len() {
        let b = if input[i] == b'%' {
            if i + 2 >= input.len() {
                return Err(());
            }
            let hi = hex(input[i + 1]).ok_or(())?;
            let lo = hex(input[i + 2]).ok_or(())?;
            i += 3;
            let b = hi * 16 + lo;
            if b == b'/' {
                return Err(());
            }
            b
        } else {
            let b = input[i];
            i += 1;
            b
        };
        if b == 0 || b == b'\\' {
            return Err(());
        }
        out.push(b);
    }
    let out = String::from_utf8(out).map_err(|_| ())?;
    if !out.starts_with('/')
        || out.contains("//")
        || out.split('/').any(|part| part == "." || part == "..")
    {
        return Err(());
    }
    Ok(out)
}

fn hex(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}
