#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! WebViewと同一プロセスのRustサーバーを所有する。Nodeサイドカーは起動しない。
//! GUIスレッドは起動待ちで止めず、workerからの画面操作をmain threadへ送る。
mod policy;
mod save_dialog;

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::{
    fs,
    net::TcpListener,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::Duration,
};
#[cfg(target_os = "macos")]
use tauri::menu::{MenuBuilder, MenuItemBuilder, PredefinedMenuItem, SubmenuBuilder};
use tauri::{
    Manager, RunEvent, WebviewUrl, WebviewWindowBuilder, WindowEvent,
    webview::{NewWindowResponse, PageLoadEvent},
};
use ts5250_server::{RunningServer, ServerOptions};

const DEFAULT_DESKTOP_PORT: u16 = 18525;
const DEFAULT_WINDOW_WIDTH: f64 = 1100.0;
const DEFAULT_WINDOW_HEIGHT: f64 = 760.0;
const MIN_WINDOW_WIDTH: f64 = 640.0;
const MIN_WINDOW_HEIGHT: f64 = 480.0;
const MAX_WINDOW_WIDTH: f64 = 7680.0;
const MAX_WINDOW_HEIGHT: f64 = 4320.0;
const MIN_WINDOW_POS: f64 = -16000.0;
const MAX_WINDOW_POS: f64 = 16000.0;
const MIN_ZOOM: f64 = 0.5;
const MAX_ZOOM: f64 = 2.0;
const ZOOM_STEP: f64 = 0.1;

/// `--port` が明示されない起動では固定 loopback ポートを優先し、
/// 再起動を跨いで同一 origin の `localStorage` を維持する。使用中ならエフェメラルへ落とす。
fn select_default_port() -> u16 {
    match TcpListener::bind(("127.0.0.1", DEFAULT_DESKTOP_PORT)) {
        Ok(listener) => {
            drop(listener);
            DEFAULT_DESKTOP_PORT
        }
        Err(_) => 0,
    }
}

#[derive(Debug, Clone, PartialEq)]
struct WindowState {
    width: f64,
    height: f64,
    x: Option<f64>,
    y: Option<f64>,
    maximized: bool,
}

impl Default for WindowState {
    fn default() -> Self {
        Self {
            width: DEFAULT_WINDOW_WIDTH,
            height: DEFAULT_WINDOW_HEIGHT,
            x: None,
            y: None,
            maximized: false,
        }
    }
}

/// 有効範囲外の座標（Windows 最小化時の `-32000` など）をクランプせず拒否する。
fn sanitize_window_position(x: f64, y: f64) -> Option<(f64, f64)> {
    if x.is_finite()
        && y.is_finite()
        && (MIN_WINDOW_POS..=MAX_WINDOW_POS).contains(&x)
        && (MIN_WINDOW_POS..=MAX_WINDOW_POS).contains(&y)
    {
        Some((x, y))
    } else {
        None
    }
}

impl WindowState {
    fn sanitized(self) -> Self {
        let width = if self.width.is_finite() {
            self.width.clamp(MIN_WINDOW_WIDTH, MAX_WINDOW_WIDTH)
        } else {
            DEFAULT_WINDOW_WIDTH
        };
        let height = if self.height.is_finite() {
            self.height.clamp(MIN_WINDOW_HEIGHT, MAX_WINDOW_HEIGHT)
        } else {
            DEFAULT_WINDOW_HEIGHT
        };
        let (x, y) = match (self.x, self.y) {
            (Some(x), Some(y)) => match sanitize_window_position(x, y) {
                Some((sx, sy)) => (Some(sx), Some(sy)),
                None => (None, None),
            },
            _ => (None, None),
        };
        Self {
            width,
            height,
            x,
            y,
            maximized: self.maximized,
        }
    }
}

fn load_window_state(path: &Path) -> WindowState {
    let Ok(raw) = fs::read_to_string(path) else {
        return WindowState::default();
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return WindowState::default();
    };
    let Some(obj) = value.as_object() else {
        return WindowState::default();
    };
    WindowState {
        width: obj
            .get("width")
            .and_then(serde_json::Value::as_f64)
            .unwrap_or(DEFAULT_WINDOW_WIDTH),
        height: obj
            .get("height")
            .and_then(serde_json::Value::as_f64)
            .unwrap_or(DEFAULT_WINDOW_HEIGHT),
        x: obj.get("x").and_then(serde_json::Value::as_f64),
        y: obj.get("y").and_then(serde_json::Value::as_f64),
        maximized: obj
            .get("maximized")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false),
    }
    .sanitized()
}

/// Creates `path` (and missing parent directories) with mode `0o700` on Unix so that
/// `Disk::open` accepts the directory as a private state directory.
fn ensure_private_dir(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
            && !parent.exists()
        {
            fs::create_dir_all(parent)?;
        }
        match fs::DirBuilder::new().mode(0o700).create(path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
            Err(error) => Err(error),
        }
    }
    #[cfg(not(unix))]
    {
        fs::create_dir_all(path)
    }
}

fn save_window_state(path: &Path, state: &WindowState) {
    let sanitized = state.clone().sanitized();
    if let Some(parent) = path.parent() {
        let _ = ensure_private_dir(parent);
    }
    let payload = serde_json::json!({
        "width": sanitized.width,
        "height": sanitized.height,
        "x": sanitized.x,
        "y": sanitized.y,
        "maximized": sanitized.maximized,
    });
    let Ok(bytes) = serde_json::to_vec_pretty(&payload) else {
        return;
    };
    let tmp = path.with_extension("json.tmp");
    if fs::write(&tmp, &bytes).is_ok() {
        if fs::rename(&tmp, path).is_err() {
            let _ = fs::write(path, &bytes);
            let _ = fs::remove_file(&tmp);
        }
    }
}

fn clamp_zoom(factor: f64) -> f64 {
    if !factor.is_finite() {
        return 1.0;
    }
    ((factor * 100.0).round() / 100.0).clamp(MIN_ZOOM, MAX_ZOOM)
}

fn apply_zoom(window: &tauri::WebviewWindow, zoom_state: &Mutex<f64>, delta: Option<f64>) {
    let next = {
        let mut factor = zoom_state.lock().unwrap();
        *factor = match delta {
            Some(step) => clamp_zoom(*factor + step),
            None => 1.0,
        };
        *factor
    };
    let _ = window.set_zoom(next);
}

/// 外部ホスト向けの `http://` / `https://` URL かどうかを判定する。
/// 所有サーバーや内蔵 `tauri.localhost`、資格情報付き URL、その他スキームは除外する。
fn is_external_http_url(url: &tauri::Url, server_origin: Option<&tauri::Url>) -> bool {
    if !matches!(url.scheme(), "http" | "https") {
        return false;
    }
    if !url.username().is_empty() || url.password().is_some() {
        return false;
    }
    if url.host_str() == Some("tauri.localhost") {
        return false;
    }
    if server_origin.is_some_and(|origin| url.origin() == origin.origin()) {
        return false;
    }
    true
}

/// 外部 URL を OS 標準ブラウザーで非同期起動する（標準入出力は切り離す）。
fn open_external_url(url: &tauri::Url) {
    #[cfg(target_os = "linux")]
    {
        let _ = Command::new("xdg-open")
            .arg(url.as_str())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("open")
            .arg(url.as_str())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
    #[cfg(target_os = "windows")]
    {
        let _ = Command::new("rundll32.exe")
            .args(["url.dll,FileProtocolHandler", url.as_str()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        let _ = url;
    }
}

/// Ctrl/Cmd + `=` / `-` / `0` を検知し、ネイティブの `WebviewWindow::set_zoom` へ橋渡しする。
const ZOOM_SHORTCUT_SCRIPT: &str = r#"(() => {
  if (window.__rs5250ZoomInit) return;
  window.__rs5250ZoomInit = true;
  let seq = 0;
  let restoreTimer = null;
  let savedTitle = 'rs5250';
  window.addEventListener('keydown', (e) => {
    if (!(e.ctrlKey || e.metaKey) || e.altKey) return;
    let action = null;
    if (e.key === '=' || e.key === '+' || e.code === 'NumpadAdd') action = 'in';
    else if (e.key === '-' || e.key === '_' || e.code === 'NumpadSubtract') action = 'out';
    else if (e.key === '0' || e.code === 'Numpad0') action = 'reset';
    if (!action) return;
    e.preventDefault();
    e.stopPropagation();
    if (!document.title.startsWith('RS5250_ZOOM:') && !document.title.startsWith('TS5250_PROBE:')) {
      savedTitle = document.title || 'rs5250';
    }
    if (restoreTimer !== null) {
      clearTimeout(restoreTimer);
      restoreTimer = null;
    }
    seq += 1;
    document.title = 'RS5250_ZOOM:' + action + ':' + seq;
    restoreTimer = setTimeout(() => {
      restoreTimer = null;
      if (document.title.startsWith('RS5250_ZOOM:')) {
        document.title = savedTitle || 'rs5250';
      }
    }, 50);
  }, true);
})();"#;

struct Session {
    stopped: AtomicBool,
    server: Mutex<Option<RunningServer>>,
    origin: Mutex<Option<tauri::Url>>,
    status_url: Mutex<Option<tauri::Url>>,
    status: Mutex<String>,
    zoom: Mutex<f64>,
}

impl Session {
    /// serverのロックを待機中に保持せず、起動取消と通常終了の通知を共通にする。
    fn stop(&self) {
        let owned = {
            let mut slot = self.server.lock().unwrap();
            // readyの公開と取消を直列化し、取消成立後の新たなready通知を防ぐ。
            self.stopped.store(true, Ordering::Relaxed);
            slot.take()
        };
        if let Some(mut server) = owned {
            server.shutdown();
        }
    }
}

/// status画面へ安全な固定メッセージを反映する。ログやホストの値をHTMLにしない。
fn show_status(window: &tauri::WebviewWindow, message: &str, smoke: bool) {
    let encoded = serde_json::to_string(message).unwrap();
    // 更新と観測を同じevalで行い、表示失敗を成功イベントで覆い隠さない。
    let report = if smoke {
        "document.title='TS5250_PROBE:'+JSON.stringify({event:'status-visible'});"
    } else {
        ""
    };
    let script = format!(
        r#"(() => {{
        const heading=document.getElementById('heading');
        const message=document.getElementById('message');
        const spinner=document.querySelector('.spinner');
        if(!heading || !message || !spinner) return;
        const expected={encoded};
        heading.textContent='起動状況'; message.textContent=expected; spinner.hidden=true;
        if(heading.textContent==='起動状況' && message.textContent===expected && spinner.hidden && message.getBoundingClientRect().height>0) {{ {report} }}
    }})()"#
    );
    let _ = window.eval(script);
}

/// 操作テスト時だけDOM描画をtitleイベントで観測する。native IPCの権限を増やさない。
const DOM_PROBE: &str = r#"(() => {
  if(document.getElementById('app')) {
    let ready=false, previous='', busy=false;
    const started=performance.now();
    const publish=value => document.title='TS5250_PROBE:'+JSON.stringify({...value,origin:location.origin});
    const rectangle=element => {
      if(!element || element.disabled) return null;
      const r=element.getBoundingClientRect();
      if(r.width<=0 || r.height<=0 || r.x<0 || r.y<0 || r.right>innerWidth || r.bottom>innerHeight) return null;
      return [r.x,r.y,r.width,r.height].map(Math.round);
    };
    const timer=setInterval(async () => {
      if(busy) return;
      const root=document.querySelector('.app-shell');
      if(!root || document.fonts.status!=='loaded') {
        if(performance.now()-started>10000) { clearInterval(timer); publish({event:'webview-timeout'}); }
        return;
      }
      const login=root.querySelector('.login form');
      const launcher=root.querySelector('.launcher');
      const grid=root.querySelector('.grid');
      const phase=login?'signin':grid?'terminal':launcher?(launcher.querySelector('.ticon')?'launcher':'systems'):'workspace';
      if(!ready) {
        busy=true;
        const controller=new AbortController();
        const timeout=setTimeout(()=>controller.abort(),2000);
        try {
          const reply=await fetch('/healthz',{signal:controller.signal,cache:'no-store'});
          const health=await reply.json();
          if(!reply.ok || !health || Array.isArray(health) || Object.keys(health).length!==1 || health.status!=='ok') throw new Error('health');
          ready=true;
          publish({event:'vue-ready',vue:true,health:true});
        } catch {} finally { clearTimeout(timeout); busy=false; }
        return;
      }
      const role=login?'guest':root.querySelector('.whoami')?(root.querySelector('.whoami').textContent.includes('(admin)')?'administrator':'user'):'local';
      const elements={user:login?.querySelector('[autocomplete=username]'),password:login?.querySelector('[autocomplete=current-password]'),
        signin:login?.querySelector('button'),choice:launcher?.querySelector('.card .actions .btn'),
        add:launcher?.querySelector('button.add'),edit_name:launcher?.querySelector('.card.editing .fgrid input'),
        save:launcher?.querySelector('.card.editing .editfoot .btn:not(.ghost):not(.danger)'),
        field:grid?.querySelector('.grid-input[data-field-index="1"]'),close:root.querySelector('button.x[title="閉じる"]'),
        account:root.querySelector('.whoami button'),logout:root.querySelector('.account .foot button')};
      const controls=Object.fromEntries(Object.entries(elements).map(([name,element])=>[name,rectangle(element)]));
      const focus=Object.entries(elements).find(([,element])=>element && element===document.activeElement)?.[0] ?? 'other';
      const current={event:'vue-ui',role,phase,focused:document.hasFocus(),focus,
        notice:!!launcher?.querySelector('.err'),
        choices:launcher?.querySelectorAll('.cards .card').length ?? 0,
        fields:grid?.querySelectorAll('.grid-input').length ?? 0,rows:grid?.querySelectorAll('.grid-row').length ?? 0,
        viewport:[innerWidth,innerHeight,devicePixelRatio],controls};
      const signature=JSON.stringify(current);
      if(signature!==previous) { previous=signature; publish(current); }
    },100);
    return;
  }
})()"#;

/// 重い起動を別スレッドに置き、UIへの要求は待たずにmain threadへ配送する。
fn start_worker(
    app: tauri::AppHandle,
    session: Arc<Session>,
    mut options: ServerOptions,
    authentication: ts5250_server::settings::Authentication,
    host_ca_der: Option<PathBuf>,
    fallback_ephemeral: bool,
    smoke: bool,
) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        if session.stopped.load(Ordering::Relaxed) {
            return;
        }
        let mut result = RunningServer::start_with_system_trust(
            &options,
            authentication.clone(),
            host_ca_der.as_deref(),
            &session.stopped,
        );
        if result.is_err()
            && fallback_ephemeral
            && options.port != 0
            && !session.stopped.load(Ordering::Relaxed)
        {
            options.port = 0;
            result = RunningServer::start_with_system_trust(
                &options,
                authentication,
                host_ca_der.as_deref(),
                &session.stopped,
            );
        }
        match result {
            Ok(server) => {
                let url: tauri::Url = server.url().parse().unwrap();
                let mut slot = session.server.lock().unwrap();
                if session.stopped.load(Ordering::Relaxed) {
                    drop(slot);
                    drop(server);
                    return;
                }
                *session.origin.lock().unwrap() = Some(url.clone());
                *slot = Some(server);
                if smoke {
                    println!(
                        "{}",
                        serde_json::json!({"event":"server-ready","url":url.as_str()})
                    );
                }
                drop(slot);
                let handle = app.clone();
                let ready_session = session.clone();
                let _ = app.run_on_main_thread(move || {
                    if ready_session.stopped.load(Ordering::Relaxed) {
                        return;
                    }
                    if let Some(window) = handle.get_webview_window("main") {
                        let _ = window.navigate(url);
                    }
                });
                while !session.stopped.load(Ordering::Relaxed) {
                    let dead = session
                        .server
                        .lock()
                        .unwrap()
                        .as_mut()
                        .is_some_and(|server| server.is_finished());
                    if dead {
                        *session.status.lock().unwrap() =
                            "サーバーが終了しました\nウィンドウを閉じて起動し直してください"
                                .to_owned();
                        let handle = app.clone();
                        let status_url = session.status_url.lock().unwrap().clone();
                        let _ = app.run_on_main_thread(move || {
                            if let Some(window) = handle.get_webview_window("main") {
                                // dataやログを含まない内蔵画面へ戻す。
                                if let Some(url) = status_url {
                                    let _ = window.navigate(url);
                                }
                            }
                        });
                        eprintln!("サーバーが終了しました");
                        break;
                    }
                    thread::sleep(Duration::from_millis(50));
                }
            }
            Err(failure) => {
                if !session.stopped.load(Ordering::Relaxed) {
                    *session.status.lock().unwrap() = failure.to_string();
                    let message = failure.to_string();
                    let handle = app.clone();
                    let _ = app.run_on_main_thread(move || {
                        if let Some(window) = handle.get_webview_window("main") {
                            show_status(&window, &message, smoke);
                        }
                    });
                    eprintln!("{failure}");
                }
            }
        }
    })
}

#[cfg(target_os = "macos")]
/// macOS WKWebView 用の標準メニュー（App/Edit/View/Window）を構築する。
/// Linux/Windows では端末入力の Ctrl+C/V/X/A/Z/W/R を奪わないためメニューバーを付けない。
/// Reload には Vue の reloadGuard をバイパスしないようアクセラレータを割り当てない。
fn build_app_menu(app: &tauri::App) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    let app_menu = SubmenuBuilder::new(app, "rs5250")
        .item(&PredefinedMenuItem::about(app, None, None)?)
        .separator()
        .item(&PredefinedMenuItem::hide(app, None)?)
        .item(&PredefinedMenuItem::hide_others(app, None)?)
        .item(&PredefinedMenuItem::show_all(app, None)?)
        .separator()
        .item(&PredefinedMenuItem::quit(app, None)?)
        .build()?;

    let edit_menu = SubmenuBuilder::new(app, "Edit")
        .item(&PredefinedMenuItem::undo(app, None)?)
        .item(&PredefinedMenuItem::redo(app, None)?)
        .separator()
        .item(&PredefinedMenuItem::cut(app, None)?)
        .item(&PredefinedMenuItem::copy(app, None)?)
        .item(&PredefinedMenuItem::paste(app, None)?)
        .item(&PredefinedMenuItem::select_all(app, None)?)
        .build()?;

    let reload_item = MenuItemBuilder::with_id("view-reload", "Reload").build(app)?;
    let zoom_in_item = MenuItemBuilder::with_id("view-zoom-in", "Zoom In")
        .accelerator("CmdOrCtrl+=")
        .build(app)?;
    let zoom_out_item = MenuItemBuilder::with_id("view-zoom-out", "Zoom Out")
        .accelerator("CmdOrCtrl+-")
        .build(app)?;
    let zoom_reset_item = MenuItemBuilder::with_id("view-zoom-reset", "Actual Size")
        .accelerator("CmdOrCtrl+0")
        .build(app)?;
    let view_menu = SubmenuBuilder::new(app, "View")
        .item(&reload_item)
        .separator()
        .item(&zoom_in_item)
        .item(&zoom_out_item)
        .item(&zoom_reset_item)
        .build()?;

    let window_menu = SubmenuBuilder::new(app, "Window")
        .item(&PredefinedMenuItem::minimize(app, None)?)
        .item(&PredefinedMenuItem::close_window(app, None)?)
        .build()?;

    MenuBuilder::new(app)
        .item(&app_menu)
        .item(&edit_menu)
        .item(&view_menu)
        .item(&window_menu)
        .build()
}

/// Rustサーバーが状態の所有者になり、GUIを実際のloopback URLへ接続する。
fn run() -> Result<(), Box<dyn std::error::Error>> {
    let input: Vec<_> = std::env::args_os().skip(1).collect();
    if input.len() == 1 && (input[0] == "--help" || input[0] == "-h") {
        println!(
            "使用法: rs5250-desktop [--web-root <web-directory>] [--port <0..65535>] [--state-dir <directory>] [--accounts] [--host-ca-der <file>] [--smoke-test]"
        );
        return Ok(());
    }
    let explicit_port = input.iter().any(|arg| arg == "--port");
    let mut parsed = ts5250_server::arguments::parse(input, &["--smoke-test", "--smoke-close"])?;
    let smoke = parsed.switches.contains("--smoke-test");
    if !explicit_port && parsed.options.port == 0 {
        parsed.options.port = select_default_port();
    }
    let fallback_ephemeral = !explicit_port && parsed.options.port != 0;
    if parsed.options.state_dir.is_none() && !smoke {
        parsed.options.state_dir = ts5250_server::arguments::default_state_dir();
    }
    let close_on_ready = parsed.switches.contains("--smoke-close");
    if close_on_ready && !smoke {
        return Err("--smoke-closeは--smoke-testと一緒に指定してください".into());
    }
    let webview_data_dir = parsed.options.state_dir.as_ref().map(|state| {
        let _ = ensure_private_dir(state);
        let dir = state.join("webview");
        let _ = ensure_private_dir(&dir);
        dir
    });
    let window_state_path = parsed
        .options
        .state_dir
        .as_ref()
        .filter(|_| !smoke)
        .map(|state| state.join("window-state.json"));
    let initial_window_state = window_state_path
        .as_deref()
        .map(load_window_state)
        .unwrap_or_default();
    // WebView2 chooses a destination before the smoke test can scope it to its own temporary state.
    let fixture_downloads = parsed
        .options
        .state_dir
        .as_ref()
        .filter(|_| smoke && cfg!(windows))
        .map(|state| state.join("downloads"))
        .filter(|path| path.is_absolute() && path.is_dir());
    let session = Arc::new(Session {
        stopped: AtomicBool::new(false),
        server: Mutex::new(None),
        origin: Mutex::new(None),
        status_url: Mutex::new(None),
        status: Mutex::new(String::new()),
        zoom: Mutex::new(1.0),
    });
    let worker = Arc::new(Mutex::new(None));
    let signal = Arc::new(AtomicBool::new(false));
    let signal_handler = signal.clone();
    ctrlc::set_handler(move || signal_handler.store(true, Ordering::Relaxed))?;
    let setup_session = session.clone();
    let worker_slot = worker.clone();
    let signal_for_worker = signal.clone();
    let builder = tauri::Builder::default();
    #[cfg(target_os = "macos")]
    let menu_session = session.clone();
    #[cfg(target_os = "macos")]
    let builder = builder.on_menu_event(move |app, event| {
        let Some(window) = app.get_webview_window("main") else {
            return;
        };
        match event.id().as_ref() {
            "view-reload" => {
                let _ = window.reload();
            }
            "view-zoom-in" => apply_zoom(&window, &menu_session.zoom, Some(ZOOM_STEP)),
            "view-zoom-out" => apply_zoom(&window, &menu_session.zoom, Some(-ZOOM_STEP)),
            "view-zoom-reset" => apply_zoom(&window, &menu_session.zoom, None),
            _ => {}
        }
    });
    let app = builder
        .setup(move |app| {
            #[cfg(target_os = "macos")]
            {
                let menu = build_app_menu(app)?;
                app.set_menu(menu)?;
            }
            let nav_session = setup_session.clone();
            let new_window_session = setup_session.clone();
            let load_session = setup_session.clone();
            let title_session = setup_session.clone();
            let download_session = setup_session.clone();
            let pending_downloads = Arc::new(save_dialog::PendingDownloads::new());
            let mut window_builder =
                WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                    .title("rs5250")
                    .inner_size(initial_window_state.width, initial_window_state.height)
                    .devtools(false)
                    .disable_drag_drop_handler()
                    .initialization_script(ZOOM_SHORTCUT_SCRIPT);
            if let Some(data_dir) = webview_data_dir {
                window_builder = window_builder.data_directory(data_dir);
            }
            if let (Some(x), Some(y)) = (initial_window_state.x, initial_window_state.y) {
                window_builder = window_builder.position(x, y);
            }
            if initial_window_state.maximized {
                window_builder = window_builder.maximized(true);
            }
            let window = window_builder
                .on_navigation(move |url| {
                    policy::allowed(url, nav_session.origin.lock().unwrap().as_ref())
                })
                .on_new_window(move |url, _| {
                    if url.as_str() == "about:blank" {
                        return NewWindowResponse::Allow;
                    }
                    let server_origin = new_window_session.origin.lock().unwrap().clone();
                    if is_external_http_url(&url, server_origin.as_ref()) {
                        open_external_url(&url);
                    }
                    NewWindowResponse::Deny
                })
                .on_download(move |webview, event| {
                    #[cfg(any(target_os = "linux", target_os = "macos"))]
                    {
                        let _ = &fixture_downloads;
                        let origin = download_session.origin.lock().unwrap().clone();
                        return save_dialog::handle_download_event(
                            &webview,
                            event,
                            origin.as_ref(),
                            &pending_downloads,
                            smoke,
                        );
                    }
                    #[cfg(target_os = "windows")]
                    {
                        if let Some(directory) = fixture_downloads.as_ref() {
                            match event {
                                tauri::webview::DownloadEvent::Requested { url, destination } => {
                                    let origin = download_session.origin.lock().unwrap();
                                    if !origin.as_ref().is_some_and(|expected| expected.origin() == url.origin())
                                        || !url.path().starts_with("/api/printers/") || !url.path().ends_with("/file") {
                                        return false;
                                    }
                                    let Some(file) = destination.file_name() else { return false; };
                                    *destination = directory.join(file);
                                    println!("{}", serde_json::json!({"event":"printer-download-start","path":url.path()}));
                                }
                                tauri::webview::DownloadEvent::Finished { success, .. } => {
                                    println!("{}", serde_json::json!({"event":"printer-download-end","success":success}));
                                }
                                _ => {}
                            }
                            return true;
                        }
                        let origin = download_session.origin.lock().unwrap().clone();
                        return save_dialog::handle_download_event(
                            &webview,
                            event,
                            origin.as_ref(),
                            &pending_downloads,
                            smoke,
                        );
                    }
                    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
                    {
                        let _ = (&webview, &pending_downloads);
                        let Some(directory) = fixture_downloads.as_ref() else { return true; };
                        match event {
                            tauri::webview::DownloadEvent::Requested { url, destination } => {
                                let origin = download_session.origin.lock().unwrap();
                                if !origin.as_ref().is_some_and(|expected| expected.origin() == url.origin())
                                    || !url.path().starts_with("/api/printers/") || !url.path().ends_with("/file") {
                                    return false;
                                }
                                let Some(file) = destination.file_name() else { return false; };
                                *destination = directory.join(file);
                                println!("{}", serde_json::json!({"event":"printer-download-start","path":url.path()}));
                            }
                            tauri::webview::DownloadEvent::Finished { success, .. } => {
                                println!("{}", serde_json::json!({"event":"printer-download-end","success":success}));
                            }
                            _ => {}
                        }
                        true
                    }
                })
                .on_page_load(move |window, payload| {
                    if payload.event() == PageLoadEvent::Finished {
                        let is_server = load_session
                            .origin
                            .lock()
                            .unwrap()
                            .as_ref()
                            .is_some_and(|url| payload.url().origin() == url.origin());
                        if is_server && smoke {
                            let _ = window.eval(DOM_PROBE);
                        }
                        if !is_server {
                            let message = load_session.status.lock().unwrap().clone();
                            if !message.is_empty() {
                                show_status(&window, &message,smoke);
                            }
                        }
                    }
                })
                .on_document_title_changed(move |window, title| {
                    if let Some(rest) = title.strip_prefix("RS5250_ZOOM:") {
                        let action = rest.split(':').next().unwrap_or("");
                        match action {
                            "in" => apply_zoom(&window, &title_session.zoom, Some(ZOOM_STEP)),
                            "out" => apply_zoom(&window, &title_session.zoom, Some(-ZOOM_STEP)),
                            "reset" => apply_zoom(&window, &title_session.zoom, None),
                            _ => {}
                        }
                        let _ = window.set_title("rs5250");
                        return;
                    }
                    if !smoke || title.len()>=1024 { return; }
                    let Some(record)=title.strip_prefix("TS5250_PROBE:") else { return; };
                    let Ok(value)=serde_json::from_str::<serde_json::Value>(record) else { return; };
                                // 観測するキーを限定し、文書が作った任意JSONはログへ写さない。
                                let event=value.get("event").and_then(serde_json::Value::as_str);
                                let expected=title_session.origin.lock().unwrap().clone();
                                if event==Some("vue-ready") && value["vue"]==true && value["health"]==true
                                    && expected.as_ref().is_some_and(|url| value["origin"]==url.origin().ascii_serialization()) {
                                    println!("{}",serde_json::json!({"event":"vue-ready","vue":true,"health":true}));
                                    let _=window.set_title("rs5250");
                                    if close_on_ready { let _=window.close(); }
                                } else if event==Some("vue-ui")
                                    && matches!(value["role"].as_str(),Some("guest"|"administrator"|"user"|"local"))
                                    && matches!(value["phase"].as_str(),Some("signin"|"systems"|"launcher"|"terminal"|"workspace"))
                                    && matches!(value["focus"].as_str(),Some("user"|"password"|"signin"|"choice"|"add"|"edit_name"|"save"|"field"|"close"|"account"|"logout"|"other"))
                                    && value["focused"].is_boolean()
                                    && value["fields"].as_u64().is_some_and(|n| n<=4096)
                                    && value["choices"].as_u64().is_some_and(|n| n<=2048)
                                    && value["notice"].is_boolean()
                                    && value["rows"].as_u64().is_some_and(|n| n<=27)
                                    && value["viewport"].as_array().is_some_and(|v| v.len()==3 && v[..2].iter().all(|n| n.as_u64().is_some_and(|n| (1..=8192).contains(&n))) && v[2].as_f64().is_some_and(|n| n.is_finite() && (0.25..=8.0).contains(&n)))
                                    && value["controls"].as_object().is_some_and(|controls| controls.len()==11 && ["user","password","signin","choice","add","edit_name","save","field","close","account","logout"].iter().all(|key| controls.get(*key).is_some_and(|r| r.is_null() || r.as_array().is_some_and(|r| r.len()==4 && r.iter().all(|n| n.as_u64().is_some_and(|n| n<=8192))))))
                                    && expected.as_ref().is_some_and(|url| value["origin"]==url.origin().ascii_serialization()) {
                                    println!("{}",serde_json::json!({"event":"vue-ui","role":value["role"],"phase":value["phase"],"focus":value["focus"],"focused":value["focused"],"fields":value["fields"],"choices":value["choices"],"notice":value["notice"],"rows":value["rows"],"viewport":value["viewport"],"controls":value["controls"]}));
                                    let _=window.set_title("rs5250");
                                } else if matches!(event,Some("status-visible"|"webview-timeout")) {
                                    println!("{}",serde_json::json!({"event":event.unwrap()}));
                                }

                })
                .build()?;
            if let Some(state_path) = window_state_path {
                let tracked_state = Arc::new(Mutex::new(initial_window_state));
                let win_handle = window.clone();
                window.on_window_event(move |event| match event {
                    WindowEvent::Resized(size) => {
                        if win_handle.is_minimized().unwrap_or(false) {
                            return;
                        }
                        let scale = win_handle
                            .scale_factor()
                            .ok()
                            .filter(|s| s.is_finite() && *s > 0.0)
                            .unwrap_or(1.0);
                        let maximized = win_handle.is_maximized().unwrap_or(false);
                        let snapshot = {
                            let mut st = tracked_state.lock().unwrap();
                            st.maximized = maximized;
                            if !maximized && size.width > 0 && size.height > 0 {
                                st.width = (size.width as f64 / scale)
                                    .clamp(MIN_WINDOW_WIDTH, MAX_WINDOW_WIDTH);
                                st.height = (size.height as f64 / scale)
                                    .clamp(MIN_WINDOW_HEIGHT, MAX_WINDOW_HEIGHT);
                            }
                            st.clone()
                        };
                        save_window_state(&state_path, &snapshot);
                    }
                    WindowEvent::Moved(pos) => {
                        if win_handle.is_minimized().unwrap_or(false) {
                            return;
                        }
                        let scale = win_handle
                            .scale_factor()
                            .ok()
                            .filter(|s| s.is_finite() && *s > 0.0)
                            .unwrap_or(1.0);
                        let maximized = win_handle.is_maximized().unwrap_or(false);
                        let snapshot = {
                            let mut st = tracked_state.lock().unwrap();
                            st.maximized = maximized;
                            if !maximized
                                && let Some((sx, sy)) = sanitize_window_position(
                                    pos.x as f64 / scale,
                                    pos.y as f64 / scale,
                                )
                            {
                                st.x = Some(sx);
                                st.y = Some(sy);
                            }
                            st.clone()
                        };
                        save_window_state(&state_path, &snapshot);
                    }
                    WindowEvent::CloseRequested { .. } => {
                        if !matches!(win_handle.is_minimized(), Ok(false)) {
                            return;
                        }
                        let scale = win_handle
                            .scale_factor()
                            .ok()
                            .filter(|s| s.is_finite() && *s > 0.0)
                            .unwrap_or(1.0);
                        if let Ok(maximized) = win_handle.is_maximized() {
                            let snapshot = {
                                let mut st = tracked_state.lock().unwrap();
                                st.maximized = maximized;
                                if !maximized {
                                    if let Ok(size) = win_handle.inner_size()
                                        && size.width > 0
                                        && size.height > 0
                                    {
                                        st.width = (size.width as f64 / scale)
                                            .clamp(MIN_WINDOW_WIDTH, MAX_WINDOW_WIDTH);
                                        st.height = (size.height as f64 / scale)
                                            .clamp(MIN_WINDOW_HEIGHT, MAX_WINDOW_HEIGHT);
                                    }
                                    if let Ok(pos) = win_handle.outer_position()
                                        && let Some((sx, sy)) = sanitize_window_position(
                                            pos.x as f64 / scale,
                                            pos.y as f64 / scale,
                                        )
                                    {
                                        st.x = Some(sx);
                                        st.y = Some(sy);
                                    }
                                }
                                st.clone()
                            };
                            save_window_state(&state_path, &snapshot);
                        }
                    }
                    _ => {}
                });
            }
            *setup_session.status_url.lock().unwrap()=Some(window.url()?);
            if smoke { println!("{}", serde_json::json!({"event":"window-ready"})); }
            *worker_slot.lock().unwrap() = Some(start_worker(
                app.handle().clone(),
                setup_session.clone(),
                parsed.options,
                parsed.authentication,
                parsed.host_ca_der,
                fallback_ephemeral,
                smoke,
            ));
            let handle = app.handle().clone();
            let stopped = setup_session.clone();
            thread::spawn(move || {
                while !stopped.stopped.load(Ordering::Relaxed) {
                    if signal_for_worker.load(Ordering::Relaxed) {
                        handle.exit(0);
                        break;
                    }
                    thread::sleep(Duration::from_millis(25));
                }
            });
            Ok(())
        })
        .build(tauri::generate_context!())?;
    app.run(move |_, event| {
        if matches!(event, RunEvent::Exit) {
            session.stop();
            if let Some(worker) = worker.lock().unwrap().take() {
                let _ = worker.join();
            }
            session.stop();
        }
    });
    Ok(())
}

/// 失敗時にも生ログや環境値をstdoutへ展開しない。
fn main() {
    if let Err(error) = run() {
        eprintln!("起動できませんでした: {error}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn external_http_url_allows_external_hosts_and_blocks_local_or_other_schemes() {
        let server = tauri::Url::parse("http://127.0.0.1:18525/").unwrap();
        assert!(is_external_http_url(
            &tauri::Url::parse("https://example.com/docs").unwrap(),
            Some(&server)
        ));
        assert!(is_external_http_url(
            &tauri::Url::parse("http://example.org/").unwrap(),
            Some(&server)
        ));
        for raw in [
            "http://127.0.0.1:18525/api/printers",
            "http://tauri.localhost/index.html",
            "https://user:pass@example.com/",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "data:text/html,hello",
            "about:blank",
        ] {
            assert!(
                !is_external_http_url(&tauri::Url::parse(raw).unwrap(), Some(&server)),
                "{raw}"
            );
        }
    }

    #[test]
    fn clamp_zoom_keeps_bounds_and_avoids_float_drift() {
        assert_eq!(clamp_zoom(1.0 + 0.1 + 0.1), 1.2);
        assert_eq!(clamp_zoom(0.1), 0.5);
        assert_eq!(clamp_zoom(3.5), 2.0);
        assert_eq!(clamp_zoom(f64::NAN), 1.0);
        assert_eq!(clamp_zoom(f64::INFINITY), 1.0);
    }

    #[test]
    fn window_state_roundtrip_and_sanitization() {
        let base = std::env::temp_dir().join(format!("rs5250-winstate-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let path = base.join("window-state.json");

        // Missing file falls back to default.
        assert_eq!(load_window_state(&path), WindowState::default());

        // Valid state round-trips cleanly.
        let saved = WindowState {
            width: 1280.0,
            height: 820.0,
            x: Some(120.0),
            y: Some(80.0),
            maximized: true,
        };
        save_window_state(&path, &saved);
        assert_eq!(load_window_state(&path), saved);

        // Out-of-bounds values are clamped on load.
        fs::write(
            &path,
            r#"{"width":200,"height":100,"x":999999,"y":10,"maximized":false}"#,
        )
        .unwrap();
        let clamped = load_window_state(&path);
        assert_eq!(clamped.width, MIN_WINDOW_WIDTH);
        assert_eq!(clamped.height, MIN_WINDOW_HEIGHT);
        assert_eq!(clamped.x, None);
        assert_eq!(clamped.y, None);

        // Corrupt JSON falls back to default.
        fs::write(&path, "not-json").unwrap();
        assert_eq!(load_window_state(&path), WindowState::default());

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn window_position_rejects_minimized_offscreen_coordinates() {
        assert_eq!(sanitize_window_position(-32000.0, -32000.0), None);
        assert_eq!(sanitize_window_position(-16001.0, 0.0), None);
        assert_eq!(sanitize_window_position(0.0, 16001.0), None);
        assert_eq!(sanitize_window_position(f64::NAN, 0.0), None);
        assert_eq!(
            sanitize_window_position(-16000.0, 16000.0),
            Some((-16000.0, 16000.0))
        );

        let minimized = WindowState {
            width: 1100.0,
            height: 760.0,
            x: Some(-32000.0),
            y: Some(-32000.0),
            maximized: false,
        }
        .sanitized();
        assert_eq!(minimized.x, None);
        assert_eq!(minimized.y, None);
    }

    #[cfg(unix)]
    #[test]
    fn ensure_private_dir_creates_state_and_webview_dirs_with_0700_mode() {
        use std::os::unix::fs::PermissionsExt;

        let base = std::env::temp_dir().join(format!(
            "rs5250-private-dir-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&base);
        let state = base.join("nested").join("state");
        let webview = state.join("webview");

        ensure_private_dir(&state).unwrap();
        ensure_private_dir(&webview).unwrap();
        // Repeated calls on existing directories succeed without error.
        ensure_private_dir(&state).unwrap();

        let state_mode = fs::symlink_metadata(&state).unwrap().permissions().mode() & 0o777;
        let webview_mode = fs::symlink_metadata(&webview).unwrap().permissions().mode() & 0o777;
        assert_eq!(state_mode, 0o700);
        assert_eq!(webview_mode, 0o700);

        let win_state_dir = base.join("winstate");
        save_window_state(&win_state_dir.join("window-state.json"), &WindowState::default());
        let win_mode = fs::symlink_metadata(&win_state_dir)
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(win_mode, 0o700);

        let _ = fs::remove_dir_all(&base);
    }
}
