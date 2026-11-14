//! 比較基盤の起動口。GUIやホストプロトコルの実装は持たない。
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::thread;
use std::time::Duration;
use ts5250_desktop_runtime::{LaunchOptions, RunningServer};

const HELP: &str = "比較用サーバーを起動します（GUI・Rustサーバーの製品版ではありません）\n\
使用法: ts5250-desktop-probe --source-root <TS版ルート> --data-dir <新規パス>\n\
  --node <実行ファイル>              既定: node\n\
  --startup-timeout-ms <100..120000>  既定: 20000\n\
  --exit-after-ready                 起動確認後に終了します\n";

struct Args {
    launch: LaunchOptions,
    exit_after_ready: bool,
}

/// 引数はOSのパス型で保持し、shell展開・暗黙のデータ保存先を設けない。
fn args() -> Result<Option<Args>, &'static str> {
    let input: Vec<_> = std::env::args_os().skip(1).collect();
    if input.iter().any(|flag| flag == "--help" || flag == "-h") {
        print!("{HELP}");
        return Ok(None);
    }
    let parsed = ts5250_desktop_runtime::arguments::parse(input, &["--exit-after-ready"])?;
    Ok(Some(Args {
        launch: parsed.launch,
        exit_after_ready: parsed.switches.contains("--exit-after-ready"),
    }))
}

/// シグナルはフラグだけを変え、子の停止とwaitは所有スレッドで行う。
fn run(args: Args) -> Result<(), String> {
    let stopped = Arc::new(AtomicBool::new(false));
    let handler_flag = stopped.clone();
    ctrlc::set_handler(move || handler_flag.store(true, Ordering::Relaxed))
        .map_err(|_| "終了処理を登録できません".to_string())?;
    let mut server = RunningServer::start_cancellable(&args.launch, &stopped)
        .map_err(|failure| failure.to_string())?;
    println!(
        "{}",
        serde_json::json!({"event":"ready","url":server.url(),"pid":server.pid()})
    );
    if !args.exit_after_ready {
        while !stopped.load(Ordering::Relaxed) {
            if server
                .try_wait()
                .map_err(|_| "サーバーの状態を取得できません")?
                .is_some()
            {
                return Err("サーバーが終了しました".to_string());
            }
            thread::sleep(Duration::from_millis(25));
        }
    }
    server
        .shutdown()
        .map_err(|_| "サーバーの終了を確認できません".to_string())
}

/// 比較CLIのstdoutはready JSONだけ、失敗理由はstderrへ出す。
fn main() {
    let result = args()
        .map_err(str::to_string)
        .and_then(|parsed| match parsed {
            None => Ok(()),
            Some(args) => run(args),
        });
    if let Err(message) = result {
        eprintln!("{message}");
        std::process::exit(1);
    }
}
