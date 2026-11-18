use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use ts5250_server::{RunningServer, ServerError, arguments};

fn main() -> std::process::ExitCode {
    let input: Vec<_> = std::env::args_os().skip(1).collect();
    if input.len() == 1 && (input[0] == "--help" || input[0] == "-h") {
        eprintln!(
            "ts5250-server --web-root <web-directory> [--port <0..65535>] [--state-dir <directory>]"
        );
        return std::process::ExitCode::SUCCESS;
    }
    let parsed = match arguments::parse(input, &[]) {
        Ok(parsed) => parsed,
        Err(error) => {
            eprintln!("{error}");
            return std::process::ExitCode::from(2);
        }
    };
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
    let mut server = match RunningServer::start_cancellable(&parsed.options, &stopped) {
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
