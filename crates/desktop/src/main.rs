//! WebViewと同一プロセスのRustサーバーを所有する。Nodeサイドカーは起動しない。
//! GUIスレッドは起動待ちで止めず、workerからの画面操作をmain threadへ送る。
mod policy;
mod save_dialog;

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};
use std::{path::PathBuf, thread, time::Duration};
use tauri::{
    Manager, RunEvent, WebviewUrl, WebviewWindowBuilder,
    webview::{NewWindowResponse, PageLoadEvent},
};
use ts5250_server::{RunningServer, ServerOptions};

struct Session {
    stopped: AtomicBool,
    server: Mutex<Option<RunningServer>>,
    origin: Mutex<Option<tauri::Url>>,
    status_url: Mutex<Option<tauri::Url>>,
    status: Mutex<String>,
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
  if(!document.getElementById('foundation')) return;
  let attempts=0;
  const observeAccess=() => {
    let previous='';
    setInterval(() => {
      const root=document.getElementById('foundation');
      const role=root.dataset.role;
      if(!['guest','administrator','user'].includes(role) || role===previous) return;
      const visible=id => {
        const element=document.getElementById(id);
        return element && !element.hidden && element.getBoundingClientRect().height>0;
      };
      const choices=document.getElementById('terminal-selection');
      const password=document.getElementById('account-password');
      if(visible('terminal-connect') || password.value || localStorage.length || sessionStorage.length) return;
      if(role==='guest' && (!visible('account-signin') || visible('account-member') || visible('terminal-saved') ||
        visible('terminal-view') || document.getElementById('terminal-text').textContent)) return;
      if(role!=='guest' && (visible('account-signin') || !visible('account-member') || !visible('terminal-saved'))) return;
      if(role==='user' && Array.from(choices.options).some(option=>option.value.startsWith('shared:'))) return;
      previous=role;
      document.title='TS5250_PROBE:'+JSON.stringify({event:'authority-ui',role,choices:choices.options.length,origin:location.origin});
    },50);
  };
  const observeSize=() => {
    let previous='';
    setInterval(() => {
      const panel=document.getElementById('terminal-view');
      const canvas=document.getElementById('terminal-screen');
      if(panel.hidden || panel.dataset.protocol!=='vt' || !canvas.width || !canvas.height) {
        previous='';
        return;
      }
      const {width,height}=canvas.getBoundingClientRect();
      if(!Number.isInteger(width) || !Number.isInteger(height) || width<=0 || height<=0) return;
      const geometry=width+'x'+height;
      if(geometry===previous) return;
      previous=geometry;
      document.title='TS5250_PROBE:'+JSON.stringify({event:'vt-size',width,height,origin:location.origin});
    },50);
  };
  const observePrinter=() => {
    let previous='';
    let participated=false;
    setInterval(() => {
      const panel=document.getElementById('printer-view');
      if(!panel || (panel.hidden && !participated)) return;
      if(!panel.hidden) participated=true;
      const jobs=document.getElementById('printer-jobs');
      const frame=panel.querySelector('iframe');
      const print=document.getElementById('printer-print');
      const current={
        visible:!panel.hidden,
        jobs:Math.max(0,jobs.options.length-1),
        preview:Boolean(frame?.contentDocument?.querySelector('.page .pg')),
        canPrint:!print.hidden && !print.disabled,
        confirming:document.getElementById('printer-confirmation').open,
        focused:document.activeElement?.id || '',
        sent:document.getElementById('printer-outcome').textContent.includes('ホストに応答を送信しました'),
        downloadPath:document.getElementById('printer-download').hasAttribute('href')
          ? new URL(document.getElementById('printer-download').href).pathname : '',
      };
      const signature=JSON.stringify(current);
      if(previous===signature) return;
      previous=signature;
      document.title='TS5250_PROBE:'+JSON.stringify({event:'printer-ui',...current,origin:location.origin});
    },50);
  };
  const observeAssociation=() => {
    let previous='';
    let printerWasOpen=false;
    setInterval(() => {
      const button=document.getElementById('terminal-associated-printer');
      const terminal=document.getElementById('terminal-view');
      const printer=document.getElementById('printer-view');
      if(!button || !terminal || !printer) return;
      // The printer observer already reports focus and preview while its pane is open.
      if(!printer.hidden) {
        if(document.getElementById('terminal-return-from-printer').hidden) return;
        printerWasOpen=true;
        previous='';
        return;
      }
      if(terminal.hidden && !printerWasOpen) return;
      const statusText=document.getElementById('terminal-status')?.textContent || '';
      const notice=statusText.includes('関連プリンターを準備できなかったため表示端末のみで接続しました')
        ? 'failed'
        : statusText.includes('関連プリンターの待機が期限切れになったため表示端末のみで接続しました')
          ? 'timeout'
          : '';
      const current={
        available:!button.hidden && !button.disabled,
        terminal:!terminal.hidden && terminal.getBoundingClientRect().height>0,
        printer:!printer.hidden && printer.getBoundingClientRect().height>0,
        focused:document.activeElement?.id==='terminal-input',
        cleared:!printer.querySelector('iframe') &&
          !document.getElementById('printer-download').hasAttribute('href') &&
          document.getElementById('terminal-return-from-printer').hidden,
        signedOut:document.getElementById('foundation').dataset.role==='guest',
        notice,
      };
      const signature=JSON.stringify(current);
      if(previous===signature) return;
      previous=signature;
      document.title='TS5250_PROBE:'+JSON.stringify({event:'association-ui',...current,origin:location.origin});
    },50);
  };
  const probe=async () => {
    const root=document.getElementById('foundation');
    const status=document.getElementById('foundation-status');
    const notice=document.getElementById('foundation-note');
    const open=document.getElementById('terminal-open');
    const signin=document.getElementById('account-signin');
    const ready=root?.dataset.access==='local' && open && !open.disabled ||
      root?.dataset.access==='accounts' && signin && !signin.hidden;
    if(root && root.dataset.ready==='true' && status && notice && ready &&
       status.getBoundingClientRect().height>0 && notice.getBoundingClientRect().height>0 &&
       status.textContent.trim() && notice.textContent.trim()) {
      const controller=new AbortController();
      const timeout=setTimeout(()=>controller.abort(),2000);
      try {
        const response=await fetch('/healthz',{signal:controller.signal,cache:'no-store'});
        const health=await response.json();
        if(!response.ok || !health || typeof health!=='object' || Array.isArray(health) ||
           Object.keys(health).length!==1 || health.status!=='ok') throw new Error('health');
        document.title='TS5250_PROBE:'+JSON.stringify({event:'webview-ready',foundation:true,health:true,noticeVisible:true,terminalAvailable:true,origin:location.origin});
        if(root.dataset.access==='accounts') observeAccess();
        observeSize();
        observePrinter();
        observeAssociation();
        return;
      } catch {} finally {clearTimeout(timeout);}
    }
    if(++attempts<100) setTimeout(probe,100);
    else document.title='TS5250_PROBE:'+JSON.stringify({event:'webview-timeout'});
  }; probe();
})()"#;

/// 重い起動を別スレッドに置き、UIへの要求は待たずにmain threadへ配送する。
fn start_worker(
    app: tauri::AppHandle,
    session: Arc<Session>,
    options: ServerOptions,
    authentication: ts5250_server::settings::Authentication,
    host_ca_der: Option<PathBuf>,
    smoke: bool,
) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        if session.stopped.load(Ordering::Relaxed) {
            return;
        }
        let result = RunningServer::start_with_access(
            &options,
            authentication,
            host_ca_der.as_deref(),
            &session.stopped,
        );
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

/// Rustサーバーが状態の所有者になり、GUIを実際のloopback URLへ接続する。
fn run() -> Result<(), Box<dyn std::error::Error>> {
    let input: Vec<_> = std::env::args_os().skip(1).collect();
    if input.len() == 1 && (input[0] == "--help" || input[0] == "-h") {
        println!(
            "使用法: ts5250-desktop --web-root <web-directory> [--port <0..65535>] [--state-dir <directory>] [--accounts] [--host-ca-der <file>] [--smoke-test]"
        );
        return Ok(());
    }
    let parsed = ts5250_server::arguments::parse(input, &["--smoke-test", "--smoke-close"])?;
    let smoke = parsed.switches.contains("--smoke-test");
    let close_on_ready = parsed.switches.contains("--smoke-close");
    if close_on_ready && !smoke {
        return Err("--smoke-closeは--smoke-testと一緒に指定してください".into());
    }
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
    });
    let worker = Arc::new(Mutex::new(None));
    let signal = Arc::new(AtomicBool::new(false));
    let signal_handler = signal.clone();
    ctrlc::set_handler(move || signal_handler.store(true, Ordering::Relaxed))?;
    let setup_session = session.clone();
    let worker_slot = worker.clone();
    let signal_for_worker = signal.clone();
    let app = tauri::Builder::default()
        .setup(move |app| {
            let nav_session = setup_session.clone();
            let load_session = setup_session.clone();
            let title_session = setup_session.clone();
            let download_session = setup_session.clone();
            let pending_downloads = Arc::new(AtomicUsize::new(0));
            let window=WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                .title("ts5250")
                .inner_size(1100.0, 760.0)
                .incognito(true)
                .devtools(false)
                .disable_drag_drop_handler()
                .on_navigation(move |url| {
                    policy::allowed(url, nav_session.origin.lock().unwrap().as_ref())
                })
                // 外部リンクと印刷windowの製品対応はT5で個別に検証する。
                .on_new_window(|_, _| NewWindowResponse::Deny)
                .on_download(move |webview, event| {
                    #[cfg(target_os = "linux")]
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
                    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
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
                    if !smoke || title.len()>=1024 { return; }
                    let Some(record)=title.strip_prefix("TS5250_PROBE:") else { return; };
                    let Ok(value)=serde_json::from_str::<serde_json::Value>(record) else { return; };
                                // 観測するキーを限定し、文書が作った任意JSONはログへ写さない。
                                let event=value.get("event").and_then(serde_json::Value::as_str);
                                let expected=title_session.origin.lock().unwrap().clone();
                                if event==Some("webview-ready") && value["foundation"]==true && value["health"]==true && value["noticeVisible"]==true && value["terminalAvailable"]==true && expected.as_ref().is_some_and(|url| value["origin"]==url.origin().ascii_serialization()) {
                                    println!("{}",serde_json::json!({"event":"webview-ready","foundation":true,"health":true,"noticeVisible":true,"terminalAvailable":true}));
                                    let _=window.set_title("ts5250");
                                    if close_on_ready { let _=window.close(); }
                                } else if event==Some("vue-ready") && value["vue"]==true && value["health"]==true
                                    && expected.as_ref().is_some_and(|url| value["origin"]==url.origin().ascii_serialization()) {
                                    println!("{}",serde_json::json!({"event":"vue-ready","vue":true,"health":true}));
                                    let _=window.set_title("ts5250");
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
                                    let _=window.set_title("ts5250");
                                } else if event==Some("authority-ui")
                                    && matches!(value["role"].as_str(), Some("guest"|"administrator"|"user"))
                                    && value["choices"].as_u64().is_some_and(|count| count<=2048)
                                    && expected.as_ref().is_some_and(|url| value["origin"]==url.origin().ascii_serialization()) {
                                    println!("{}",serde_json::json!({"event":"authority-ui","role":value["role"],"choices":value["choices"]}));
                                } else if event==Some("vt-size")
                                    && ["width","height"].into_iter().all(|key| value[key].as_u64().is_some_and(|size| (1..=8192).contains(&size)))
                                    && expected.as_ref().is_some_and(|url| value["origin"]==url.origin().ascii_serialization()) {
                                    println!("{}",serde_json::json!({"event":"vt-size","width":value["width"],"height":value["height"]}));
                                } else if event==Some("printer-ui")
                                    && value["jobs"].as_u64().is_some_and(|jobs| jobs<=4)
                                    && ["visible","preview","canPrint","confirming","sent"].into_iter().all(|key| value[key].is_boolean())
                                    && value["downloadPath"].as_str().is_some_and(|path| path.is_empty() || (path.starts_with("/api/printers/") && path.ends_with("/file") && path.len()<=128))
                                    && expected.as_ref().is_some_and(|url| value["origin"]==url.origin().ascii_serialization()) {
                                    let focused=value["focused"].as_str().filter(|id| matches!(
                                        *id, "printer-view"|"printer-jobs"|"printer-written"|"printer-cancel"|
                                        "printer-download"|"printer-print"|"printer-dismiss"|"printer-accept"|
                                        "terminal-close"|"terminal-selection"
                                    )).unwrap_or("");
                                    println!("{}",serde_json::json!({"event":"printer-ui","focused":focused,
                                        "visible":value["visible"],"jobs":value["jobs"],"preview":value["preview"],
                                        "canPrint":value["canPrint"],"confirming":value["confirming"],"sent":value["sent"],
                                        "downloadPath":value["downloadPath"]}));
                                } else if event==Some("association-ui")
                                    && ["available","terminal","printer","focused","cleared","signedOut"].into_iter().all(|key| value[key].is_boolean())
                                    && value["notice"].as_str().is_some_and(|n| matches!(n, ""|"failed"|"timeout"))
                                    && expected.as_ref().is_some_and(|url| value["origin"]==url.origin().ascii_serialization()) {
                                    println!("{}",serde_json::json!({"event":"association-ui","available":value["available"],
                                        "terminal":value["terminal"],"printer":value["printer"],
                                        "focused":value["focused"],"cleared":value["cleared"],"signedOut":value["signedOut"],
                                        "notice":value["notice"]}));
                                } else if matches!(event,Some("status-visible"|"webview-timeout")) {
                                    println!("{}",serde_json::json!({"event":event.unwrap()}));
                                }

                })
                .build()?;
            *setup_session.status_url.lock().unwrap()=Some(window.url()?);
            if smoke { println!("{}", serde_json::json!({"event":"window-ready"})); }
            *worker_slot.lock().unwrap() = Some(start_worker(
                app.handle().clone(),
                setup_session.clone(),
                parsed.options,
                parsed.authentication,
                parsed.host_ca_der,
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
