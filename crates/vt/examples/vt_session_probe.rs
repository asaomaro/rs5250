//! Exercise the public socket client. The anonymous check sends protocol
//! negotiation only and emits a receipt without screen or endpoint contents.

use std::{
    io::{self, Read},
    num::NonZeroU16,
    process::ExitCode,
    time::Duration,
};

use serde::Deserialize;
use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    time::{Instant, timeout_at},
};
use ts5250_vt::{
    client::{Connection, ConnectionConfig, Security},
    screen::Terminal,
    session::{Config, Notice, Session},
    telnet::Options,
    trace::{Direction, End, Replayed, Trace, replay},
};
use zeroize::Zeroizing;

const INPUT_BYTES: usize = 4096;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct InitialInput {
    host: String,
    port: NonZeroU16,
    timeout_ms: u32,
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let mut arguments = std::env::args_os().skip(1);
    let result = match (arguments.next(), arguments.next()) {
        (Some(argument), None) if argument == "--self-check" => self_check().await,
        (Some(argument), None) if argument == "--initial-screen" => initial_screen().await,
        _ => Err("arguments"),
    };
    match result {
        Ok(receipt) => {
            println!("{receipt}");
            ExitCode::SUCCESS
        }
        Err(stage) => {
            println!("{{\"ok\":false,\"stage\":\"{stage}\"}}");
            ExitCode::FAILURE
        }
    }
}

async fn initial_screen() -> Result<Value, &'static str> {
    let mut input = Zeroizing::new(Vec::with_capacity(INPUT_BYTES + 1));
    io::stdin()
        .lock()
        .take((INPUT_BYTES + 1) as u64)
        .read_to_end(&mut input)
        .map_err(|_| "input")?;
    if input.len() > INPUT_BYTES
        || input.iter().find(|byte| !byte.is_ascii_whitespace()) != Some(&b'{')
    {
        return Err("input");
    }
    let request: InitialInput = serde_json::from_slice(&input).map_err(|_| "input")?;
    if !(100..=60_000).contains(&request.timeout_ms) {
        return Err("input");
    }
    let deadline = Instant::now() + Duration::from_millis(u64::from(request.timeout_ms));
    let options = Options::ibm_i(37, None).map_err(|_| "prepare")?;
    let protocol = Config {
        telnet: options,
        ..Config::default()
    };
    let config = ConnectionConfig::prepare(&request.host, request.port, Security::Plaintext)
        .map_err(|_| "prepare")?;
    let mut native = Connection::connect(&config, protocol, deadline)
        .await
        .map_err(|_| "connect")?;
    loop {
        let notices = native.poll(deadline).await.map_err(|_| "initial_screen")?;
        if notices
            .iter()
            .any(|notice| matches!(notice, Notice::PeerClosed | Notice::TelnetWarning(_)))
        {
            return Err("initial_screen");
        }
        if native.terminal_type() == Some("VT220")
            && native.host_echoes()
            && native.host_suppresses_go_ahead()
            && native.binary_mode() == (false, false)
            && native.generation() > 0
            && sign_on_labels(native.terminal())
        {
            break;
        }
    }
    let size = native.terminal().buffer().size();
    native.close(deadline).await.map_err(|_| "close")?;
    Ok(json!({
        "ok": true, "scenario": "initial_screen", "rows": size.rows(), "columns": size.columns(),
        "fixed_labels": true, "vt220": true, "echo": true, "sga": true, "binary": false,
        "application_input": false, "local_close": true
    }))
}

fn sign_on_labels(terminal: &Terminal) -> bool {
    let buffer = terminal.buffer();
    let cursor = buffer.cursor();
    let read_line = |row| {
        let cells = buffer.row(row)?;
        Some(Zeroizing::new(
            cells
                .map(|cell| cell.scalar.unwrap_or(' ').to_ascii_uppercase())
                .collect::<String>(),
        ))
    };
    let Some(user) = read_line(cursor.row) else {
        return false;
    };
    let Some(password) = read_line(cursor.row + 1) else {
        return false;
    };
    let Some((label, field)) = user.split_once(':') else {
        return false;
    };
    let Some((prompt, protected)) = password.split_once(':') else {
        return false;
    };
    let Some(qualifier) = prompt.trim().strip_prefix("PASSWORD") else {
        return false;
    };
    // The anonymous IBM i prompt places the cursor beyond the first label.
    // The next row has a qualified password prompt and a blank input area.
    label.trim() == "YOUR USER NAME"
        && field.trim().is_empty()
        && usize::from(cursor.column) > label.len()
        && protected.trim().is_empty()
        && qualifier
            .trim()
            .strip_prefix('(')
            .and_then(|word| word.strip_suffix(')'))
            .is_some_and(|word| {
                word.bytes().any(|byte| byte.is_ascii_alphabetic())
                    && word
                        .bytes()
                        .all(|byte| byte.is_ascii_graphic() || byte == b' ')
            })
}

async fn self_check() -> Result<Value, &'static str> {
    const REQUEST: &[u8] = b"A\xff\xfb\x01\x1b[6n\x1b]2;ready\x07";
    const RESPONSE: &[u8] = b"\xff\xfd\x01\x1b[1;2R";
    let deadline = Instant::now() + Duration::from_secs(5);
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .await
        .map_err(|_| "fixture")?;
    let port = listener
        .local_addr()
        .ok()
        .and_then(|address| NonZeroU16::new(address.port()))
        .ok_or("fixture")?;
    let peer = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.map_err(|_| "fixture")?;
        stream.write_all(REQUEST).await.map_err(|_| "fixture")?;
        let mut replies = [0; RESPONSE.len()];
        stream
            .read_exact(&mut replies)
            .await
            .map_err(|_| "fixture")?;
        let mut input = [0; 2];
        stream.read_exact(&mut input).await.map_err(|_| "fixture")?;
        if replies != RESPONSE || &input != b"ok" {
            return Err("wire");
        }
        if stream.read(&mut [0]).await.map_err(|_| "fixture")? != 0 {
            return Err("close");
        }
        Ok::<(), &'static str>(())
    });
    let config =
        ConnectionConfig::prepare("127.0.0.1", port, Security::Plaintext).map_err(|_| "fixture")?;
    let mut native = Connection::connect(&config, Config::default(), deadline)
        .await
        .map_err(|_| "connect")?;
    native
        .attach_trace(Trace::new(1024, 64).map_err(|_| "trace")?)
        .map_err(|_| "trace")?;
    while native.terminal().title() != "ready" {
        let notices = native.poll(deadline).await.map_err(|_| "fixture")?;
        if notices.contains(&Notice::PeerClosed) {
            return Err("fixture");
        }
    }
    if !native.host_echoes() || native.generation() == 0 {
        return Err("fixture");
    }
    native
        .send_text("ok", false, deadline)
        .await
        .map_err(|_| "wire")?;
    native.close(deadline).await.map_err(|_| "close")?;
    timeout_at(deadline, peer)
        .await
        .map_err(|_| "fixture")?
        .map_err(|_| "fixture")??;

    let trace = native.take_trace().ok_or("trace")?;
    let received = || {
        trace
            .frames()
            .iter()
            .filter(|frame| frame.direction() == Direction::Received)
            .map(|frame| frame.expose())
    };
    let sent: Vec<_> = trace
        .frames()
        .iter()
        .filter(|frame| frame.direction() == Direction::Sent)
        .flat_map(|frame| frame.expose().iter().copied())
        .collect();
    if trace.summary().end != Some(End::LocalClose)
        || sent != [RESPONSE, b"ok"].concat()
        || !received().flatten().copied().eq(REQUEST.iter().copied())
    {
        return Err("trace");
    }
    let mut replayer = Session::new(Config::default()).map_err(|_| "replay")?;
    let mut replies = Vec::new();
    replay(&mut replayer, received(), false, |event| {
        if let Replayed::Reply(reply) = event {
            replies.extend_from_slice(reply.expose());
        }
    })
    .map_err(|_| "replay")?;
    if replies != RESPONSE
        || replayer.terminal().title() != "ready"
        || replayer
            .terminal()
            .buffer()
            .cell(0, 0)
            .and_then(|cell| cell.scalar)
            != Some('A')
    {
        return Err("replay");
    }
    Ok(json!({
        "ok": true, "scenario": "self_check", "tcp": true, "ordered_reply": true,
        "user_input": true, "trace": true, "replay": true, "local_close": true
    }))
}
