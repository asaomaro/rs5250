//! 空ランチャー向けの最初のRust app層。protocol・設定・認証の実装完了とは区別する。
//! snapshotは起動時だけ読み、HTTPは同一プロセスのruntimeが所有する（spec: native-server-foundation）。
pub mod arguments;
mod assets;

use assets::Snapshot;
use axum::{
    Json, Router,
    body::{Body, HttpBody},
    extract::State,
    http::{Method, StatusCode, Uri, header},
    response::{IntoResponse, Response},
};
use serde_json::json;
use std::{
    fmt,
    net::TcpListener,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};
use tokio::{runtime, sync::oneshot, task::AbortHandle};

#[derive(Clone, Debug)]
pub struct ServerOptions {
    pub web_root: PathBuf,
    pub port: u16,
}

/// 実パスやOSエラーの内容を利用者／ログへ流さない起動エラー分類。
#[derive(Debug, PartialEq, Eq)]
pub enum ServerError {
    Cancelled,
    InvalidAssets,
    AssetLimit,
    Bind,
    Runtime,
}

impl fmt::Display for ServerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Cancelled => "サーバーの起動を取り消しました",
            Self::InvalidAssets => "静的資産を読み込めません",
            Self::AssetLimit => "静的資産が読込上限を超えています",
            Self::Bind => "サーバーの待受けを開始できません",
            Self::Runtime => "サーバーの実行環境を開始できません",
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
        check_cancelled(cancelled)?;
        let snapshot = Snapshot::load(&options.web_root, cancelled)?;
        check_cancelled(cancelled)?;
        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, options.port))
            .map_err(|_| ServerError::Bind)?;
        let url = format!(
            "http://{}/",
            listener.local_addr().map_err(|_| ServerError::Bind)?
        );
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
        let task = runtime.spawn(async move {
            let app = Router::new().fallback(handle).with_state(snapshot);
            let _ = axum::serve(listener, app)
                .with_graceful_shutdown(async {
                    let _ = stop_rx.await;
                })
                .await;
        });
        let abort = task.abort_handle();
        let (finished_tx, finished) = mpsc::channel();
        // Runtimeは専用threadで停止する。GUI側や既存Tokio task内からDropしても
        // nested block_on／runtime破棄のpanicを起こさないため。
        let thread = thread::Builder::new()
            .name("ts5250-http-owner".to_owned())
            .spawn(move || {
                let _ = runtime.block_on(task);
                runtime.shutdown_timeout(Duration::from_millis(100));
                let _ = finished_tx.send(());
            })
            .map_err(|_| ServerError::Runtime)?;
        let mut server = Self {
            url,
            stop: Some(stop),
            task: abort,
            finished,
            thread: Some(thread),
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

    /// graceful停止を2秒待ち、残った接続taskはruntimeごと停止する。複数回呼べる。
    pub fn shutdown(&mut self) {
        let Some(thread) = self.thread.take() else {
            return;
        };
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if self.finished.recv_timeout(Duration::from_secs(2)).is_err() {
            self.task.abort();
        }
        let _ = thread.join();
    }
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
    let api = match path.as_str() {
        "/healthz" => Some(json!({"status":"ok", "sessions":0})),
        "/api/me" => Some(json!({"enabled":false})),
        "/api/systems" => Some(json!({"systems":[], "editable":false})),
        "/api/sessions-config" => Some(json!({"sessions":[], "editable":false})),
        "/api/version" => Some(json!({"name":"as400-5250", "version":env!("CARGO_PKG_VERSION")})),
        _ => None,
    };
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
        || path.starts_with("/api/systems/")
        || path.starts_with("/api/sessions-config/")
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
        "この機能はまだ移植されていません",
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
