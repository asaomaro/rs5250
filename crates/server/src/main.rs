use std::{
    ffi::OsString,
    io::{self, IsTerminal},
    path::Path,
    process::ExitCode,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use ts5250_server::mcp_stdio::{self, McpStdioArgs};
use ts5250_server::settings::{CommitStatus, Identifier, initialize_accounts};
use ts5250_server::tui::{self, TuiArgs};
use ts5250_server::{RunningServer, ServerError, arguments};

fn main() -> ExitCode {
    let input: Vec<_> = std::env::args_os().skip(1).collect();
    if input
        .first()
        .is_some_and(|argument| argument == "account-init")
    {
        return account_init(&input[1..]);
    }
    if input
        .first()
        .is_some_and(|argument| argument == "mcp-stdio")
    {
        return mcp_stdio_main(&input[1..]);
    }
    if input.first().is_some_and(|argument| argument == "tui") {
        return tui_main(&input[1..]);
    }
    if input.len() == 1 && (input[0] == "--help" || input[0] == "-h") {
        eprintln!(
            "rs5250-server [--web-root <web-directory>] [--port <0..65535>] [--state-dir <directory>] [--accounts] [--host-ca-der <file>]"
        );
        eprintln!("rs5250-server account-init --state-dir <directory> --user <id>");
        eprintln!("rs5250-server mcp-stdio [--state-dir <directory>] [--host-ca-der <file>]");
        eprintln!(
            "rs5250-server tui --state-dir <directory> --session <id> [--scope personal|shared] [--host-ca-der <file>]"
        );
        return std::process::ExitCode::SUCCESS;
    }
    let mut parsed = match arguments::parse(input, &[]) {
        Ok(parsed) => parsed,
        Err(error) => {
            eprintln!("{error}");
            return std::process::ExitCode::from(2);
        }
    };
    if parsed.options.state_dir.is_none() {
        parsed.options.state_dir = arguments::default_state_dir();
    }
    let stopped = Arc::new(AtomicBool::new(false));
    let signal = stopped.clone();
    if ctrlc::set_handler(move || {
        signal.store(true, Ordering::Release);
    })
    .is_err()
    {
        eprintln!("終了操作を初期化できません");
        return std::process::ExitCode::FAILURE;
    }
    let mut server = match RunningServer::start_with_system_trust(
        &parsed.options,
        parsed.authentication,
        parsed.host_ca_der.as_deref(),
        &stopped,
    ) {
        Ok(server) => server,
        Err(ServerError::Cancelled) if stopped.load(Ordering::Acquire) => {
            return std::process::ExitCode::SUCCESS;
        }
        Err(error) => {
            eprintln!("{error}");
            return std::process::ExitCode::FAILURE;
        }
    };
    if stopped.load(Ordering::Acquire) {
        server.shutdown();
        return std::process::ExitCode::SUCCESS;
    }
    eprintln!("listen {}", server.url());
    while !stopped.load(Ordering::Acquire) {
        if server.is_finished() {
            eprintln!("サーバーが終了しました");
            return std::process::ExitCode::FAILURE;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    server.shutdown();
    std::process::ExitCode::SUCCESS
}

fn account_init(input: &[OsString]) -> ExitCode {
    let [state_flag, state_dir, user_flag, user] = input else {
        eprintln!("account-init --state-dir <directory> --user <id>");
        return ExitCode::from(2);
    };
    let (state_dir, user) = match (state_flag.to_str(), user_flag.to_str()) {
        (Some("--state-dir"), Some("--user")) => (state_dir, user),
        (Some("--user"), Some("--state-dir")) => (user, state_dir),
        _ => {
            eprintln!("account-init --state-dir <directory> --user <id>");
            return ExitCode::from(2);
        }
    };
    if state_dir.is_empty() {
        eprintln!("保存先を指定してください");
        return ExitCode::from(2);
    }
    let Some(id) = user.to_str().and_then(|user| Identifier::new(user).ok()) else {
        eprintln!("利用者IDが不正です");
        return ExitCode::from(2);
    };
    let stdin = io::stdin();
    if stdin.is_terminal() {
        eprintln!("パスワードは非表示で取得し、パイプで標準入力に渡してください");
        return ExitCode::from(2);
    }
    match initialize_accounts(Path::new(state_dir), id, stdin.lock()) {
        Ok(status) => {
            eprintln!(
                "{}",
                match status {
                    CommitStatus::DirectorySynced => "管理者を作成しました",
                    CommitStatus::DirectorySyncUnconfirmed =>
                        "管理者を作成しました（ディレクトリ同期未確認）",
                }
            );
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("管理者を作成できません（{}）", error.code());
            ExitCode::FAILURE
        }
    }
}

fn mcp_stdio_main(input: &[OsString]) -> ExitCode {
    let options = match mcp_stdio::parse_args(input) {
        Ok(McpStdioArgs::Help) => {
            eprintln!("rs5250-server mcp-stdio [--state-dir <directory>] [--host-ca-der <file>]");
            return ExitCode::SUCCESS;
        }
        Ok(McpStdioArgs::Run(options)) => options,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::from(2);
        }
    };
    let stopped = Arc::new(AtomicBool::new(false));
    let notify = Arc::new(tokio::sync::Notify::new());
    let signal_flag = stopped.clone();
    let signal_notify = notify.clone();
    if ctrlc::set_handler(move || {
        signal_flag.store(true, Ordering::SeqCst);
        signal_notify.notify_waiters();
    })
    .is_err()
    {
        eprintln!("終了操作を初期化できません");
        return ExitCode::FAILURE;
    }
    match mcp_stdio::run_stdio(&options, stopped, notify) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn tui_main(input: &[OsString]) -> ExitCode {
    let options = match tui::parse_args(input) {
        Ok(TuiArgs::Help) => {
            eprintln!(
                "rs5250-server tui --state-dir <directory> --session <id> [--scope personal|shared] [--host-ca-der <file>]"
            );
            return ExitCode::SUCCESS;
        }
        Ok(TuiArgs::Run(options)) => options,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::from(2);
        }
    };
    let stopped = Arc::new(AtomicBool::new(false));
    let notify = Arc::new(tokio::sync::Notify::new());
    let signal_flag = stopped.clone();
    let signal_notify = notify.clone();
    if ctrlc::set_handler(move || {
        signal_flag.store(true, Ordering::SeqCst);
        signal_notify.notify_waiters();
    })
    .is_err()
    {
        eprintln!("終了操作を初期化できません");
        return ExitCode::FAILURE;
    }
    match tui::run_tui(&options, stopped, notify) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
