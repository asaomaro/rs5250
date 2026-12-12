//! Native MCP stdio transport (`ts5250-server mcp-stdio`).
//!
//! `stdout` is strictly reserved for newline-delimited JSON-RPC 2.0 responses;
//! all diagnostics and startup errors must be written only to `stderr`.

use crate::{
    ServerError,
    application::{
        self, Api, SettingsApi, Writes,
        mcp::{
            DispatchOutcome,
            protocol::{ERR_INVALID_REQUEST, RpcResponse, parse_request},
        },
    },
    authority::{Authority, Principal},
    open_host_trust, open_settings,
    settings::Authentication,
};
use serde_json::Value;
use std::{
    ffi::OsString,
    fmt,
    io::{self, BufRead, Write},
    net::SocketAddr,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};
use tokio::{
    runtime,
    sync::{Notify, mpsc},
};

/// Maximum payload bytes for one JSON-RPC line on `stdin` (excluding `\r\n` / `\n`).
pub const MAX_MCP_STDIO_LINE: usize = 64 * 1024;

const STDIN_CHANNEL_CAPACITY: usize = 16;

/// Parsed options for `ts5250-server mcp-stdio`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct McpStdioOptions {
    pub state_dir: Option<PathBuf>,
    pub host_ca_der: Option<PathBuf>,
}

/// Parsed CLI intent for `ts5250-server mcp-stdio`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum McpStdioArgs {
    Help,
    Run(McpStdioOptions),
}

/// Fixed-message CLI argument error (never echoes raw user arguments).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum McpStdioArgError {
    UnknownArgument,
    MissingValue,
    DuplicateFlag,
    EmptyPath,
}

impl fmt::Display for McpStdioArgError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::UnknownArgument => {
                "mcp-stdio の引数が不正です（--state-dir <directory> / --host-ca-der <file>）"
            }
            Self::MissingValue => "オプションの値が指定されていません",
            Self::DuplicateFlag => "同じオプションが重複指定されています",
            Self::EmptyPath => "パスが空です",
        })
    }
}

impl std::error::Error for McpStdioArgError {}

/// Startup or fatal I/O failure for `ts5250-server mcp-stdio`.
#[derive(Debug, PartialEq, Eq)]
pub enum McpStdioError {
    Startup(ServerError),
    StdinIo,
    StdoutIo,
}

impl fmt::Display for McpStdioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Startup(error) => write!(f, "{error}"),
            Self::StdinIo => f.write_str("標準入力の読取に失敗しました"),
            Self::StdoutIo => f.write_str("標準出力の書込に失敗しました"),
        }
    }
}

impl std::error::Error for McpStdioError {}

/// Parse arguments passed after the `mcp-stdio` subcommand token.
pub fn parse_args(input: &[OsString]) -> Result<McpStdioArgs, McpStdioArgError> {
    if input.len() == 1 && (input[0] == "--help" || input[0] == "-h") {
        return Ok(McpStdioArgs::Help);
    }
    let mut options = McpStdioOptions::default();
    let mut i = 0;
    while i < input.len() {
        let flag = input[i].to_str().ok_or(McpStdioArgError::UnknownArgument)?;
        match flag {
            "--state-dir" => {
                if options.state_dir.is_some() {
                    return Err(McpStdioArgError::DuplicateFlag);
                }
                let value = input.get(i + 1).ok_or(McpStdioArgError::MissingValue)?;
                if value.is_empty() {
                    return Err(McpStdioArgError::EmptyPath);
                }
                options.state_dir = Some(PathBuf::from(value));
                i += 2;
            }
            "--host-ca-der" => {
                if options.host_ca_der.is_some() {
                    return Err(McpStdioArgError::DuplicateFlag);
                }
                let value = input.get(i + 1).ok_or(McpStdioArgError::MissingValue)?;
                if value.is_empty() {
                    return Err(McpStdioArgError::EmptyPath);
                }
                options.host_ca_der = Some(PathBuf::from(value));
                i += 2;
            }
            _ => return Err(McpStdioArgError::UnknownArgument),
        }
    }
    Ok(McpStdioArgs::Run(options))
}

#[derive(Debug, PartialEq, Eq)]
enum StdinFrame {
    Line(Vec<u8>),
    Oversized,
    ReadError,
}

#[derive(Debug, PartialEq, Eq)]
enum StdoutError {
    BrokenPipe,
    Io,
}

/// Run the native MCP stdio server until `stdin` EOF, `stopped` signal, or `stdout` close.
///
/// Binds no HTTP listener, writes only JSON-RPC 2.0 lines to `stdout`, and always shuts down
/// active terminal/host connections and releases `settings.lock` before returning.
pub fn run_stdio(
    options: &McpStdioOptions,
    stopped: Arc<AtomicBool>,
    notify: Arc<Notify>,
) -> Result<(), McpStdioError> {
    if stopped.load(Ordering::SeqCst) {
        return Ok(());
    }
    let host_trust = options
        .host_ca_der
        .as_deref()
        .map(open_host_trust)
        .transpose()
        .map_err(McpStdioError::Startup)?;
    let store = options
        .state_dir
        .as_deref()
        .map(|root| open_settings(root, Authentication::Local))
        .transpose()
        .map_err(McpStdioError::Startup)?;
    let authority = Authority::local().map_err(|_| McpStdioError::Startup(ServerError::Runtime))?;
    let principal = authority
        .local_principal()
        .ok_or(McpStdioError::Startup(ServerError::Runtime))?;
    let settings = store.map(|store| Arc::new(Mutex::new(store)));
    let settings_api = settings
        .as_ref()
        .cloned()
        .map(|store| SettingsApi::new(store, host_trust))
        .transpose()
        .map_err(|_| McpStdioError::Startup(ServerError::Runtime))?;

    let runtime = runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_io()
        .enable_time()
        .build()
        .map_err(|_| McpStdioError::Startup(ServerError::Runtime))?;

    let writes = Arc::new(Writes::default());
    let address: SocketAddr = SocketAddr::from(([127, 0, 0, 1], 0));
    let api = Api::new(address, authority, writes.clone(), settings_api);

    let (tx, rx) = mpsc::channel::<StdinFrame>(STDIN_CHANNEL_CAPACITY);
    // Detached reader thread: on SIGTERM / BrokenPipe the main thread must not block on stdin.
    thread::Builder::new()
        .name("ts5250-mcp-stdin".to_owned())
        .spawn(move || {
            let stdin = io::stdin();
            let mut reader = stdin.lock();
            while let Some(frame) = read_bounded_line(&mut reader, MAX_MCP_STDIO_LINE) {
                let fatal = matches!(frame, StdinFrame::ReadError);
                if tx.blocking_send(frame).is_err() || fatal {
                    break;
                }
            }
        })
        .map_err(|_| McpStdioError::Startup(ServerError::Runtime))?;

    let result = {
        let stdout = io::stdout();
        let mut writer = stdout.lock();
        runtime.block_on(serve_loop(
            &api,
            &principal,
            rx,
            &mut writer,
            &stopped,
            &notify,
        ))
    };

    // Ordered teardown so terminals/host sockets close and `settings.lock` is released.
    writes.close();
    let _ = runtime.block_on(async {
        let _ = tokio::time::timeout(Duration::from_secs(2), api.shutdown()).await;
    });
    drop(api);
    drop(principal);
    runtime.shutdown_timeout(Duration::from_millis(100));
    writes.wait();
    drop(settings);

    result
}

async fn serve_loop<W: Write>(
    api: &Api,
    principal: &Principal,
    mut rx: mpsc::Receiver<StdinFrame>,
    writer: &mut W,
    stopped: &AtomicBool,
    notify: &Notify,
) -> Result<(), McpStdioError> {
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
        let frame = tokio::select! {
            biased;
            _ = &mut notified => return Ok(()),
            frame = rx.recv() => match frame {
                Some(frame) => frame,
                None => return Ok(()),
            },
        };

        let reply = match frame {
            StdinFrame::ReadError => return Err(McpStdioError::StdinIo),
            StdinFrame::Oversized => Some(RpcResponse::error(
                Value::Null,
                ERR_INVALID_REQUEST,
                "Invalid Request",
            )),
            StdinFrame::Line(bytes) => match parse_request(&bytes) {
                Err(err_reply) => Some(err_reply),
                Ok(rpc) => {
                    let notified = notify.notified();
                    tokio::pin!(notified);
                    notified.as_mut().enable();
                    if stopped.load(Ordering::SeqCst) {
                        return Ok(());
                    }
                    let outcome = tokio::select! {
                        biased;
                        _ = &mut notified => return Ok(()),
                        outcome = application::mcp::dispatch(api, principal, rpc) => outcome,
                    };
                    match outcome {
                        DispatchOutcome::NotificationAccepted => None,
                        DispatchOutcome::Revoked => return Ok(()),
                        DispatchOutcome::Reply(reply) => Some(reply),
                    }
                }
            },
        };

        if let Some(reply) = reply {
            match write_reply(writer, &reply) {
                Ok(()) => {}
                Err(StdoutError::BrokenPipe) => return Ok(()),
                Err(StdoutError::Io) => return Err(McpStdioError::StdoutIo),
            }
        }
    }
}

fn read_bounded_line<R: BufRead>(reader: &mut R, limit: usize) -> Option<StdinFrame> {
    let mut line = Vec::new();
    let mut oversized = false;
    loop {
        let buf = match reader.fill_buf() {
            Ok(buf) => buf,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => return Some(StdinFrame::ReadError),
        };
        if buf.is_empty() {
            if oversized {
                return Some(StdinFrame::Oversized);
            }
            if line.is_empty() {
                return None;
            }
            if line.len() > limit {
                return Some(StdinFrame::Oversized);
            }
            if is_ascii_blank(&line) {
                return None;
            }
            return Some(StdinFrame::Line(line));
        }

        if let Some(pos) = buf.iter().position(|&b| b == b'\n') {
            let chunk = &buf[..pos];
            if !oversized {
                if line.len().saturating_add(chunk.len()) <= limit.saturating_add(1) {
                    line.extend_from_slice(chunk);
                } else {
                    line.clear();
                    oversized = true;
                }
            }
            reader.consume(pos + 1);
            if oversized {
                return Some(StdinFrame::Oversized);
            }
            if line.last() == Some(&b'\r') {
                line.pop();
            }
            if line.len() > limit {
                return Some(StdinFrame::Oversized);
            }
            if is_ascii_blank(&line) {
                line.clear();
                continue;
            }
            return Some(StdinFrame::Line(line));
        }

        let len = buf.len();
        if !oversized {
            if line.len().saturating_add(len) <= limit.saturating_add(1) {
                line.extend_from_slice(buf);
            } else {
                line.clear();
                oversized = true;
            }
        }
        reader.consume(len);
    }
}

fn is_ascii_blank(bytes: &[u8]) -> bool {
    bytes.iter().all(|b| matches!(b, b' ' | b'\t' | b'\r'))
}

fn write_reply<W: Write>(writer: &mut W, reply: &RpcResponse) -> Result<(), StdoutError> {
    let mut encoded = serde_json::to_vec(reply).map_err(|_| StdoutError::Io)?;
    encoded.push(b'\n');
    let mut written = 0;
    while written < encoded.len() {
        match writer.write(&encoded[written..]) {
            Ok(0) => return Err(StdoutError::Io),
            Ok(n) => written += n,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) if error.kind() == io::ErrorKind::BrokenPipe => {
                return Err(StdoutError::BrokenPipe);
            }
            Err(_) => return Err(StdoutError::Io),
        }
    }
    loop {
        match writer.flush() {
            Ok(()) => return Ok(()),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) if error.kind() == io::ErrorKind::BrokenPipe => {
                return Err(StdoutError::BrokenPipe);
            }
            Err(_) => return Err(StdoutError::Io),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufReader, Cursor, Read};

    fn os(items: &[&str]) -> Vec<OsString> {
        items.iter().map(OsString::from).collect()
    }

    #[test]
    fn parse_args_accepts_empty_help_and_optional_flags() {
        assert_eq!(
            parse_args(&os(&[])),
            Ok(McpStdioArgs::Run(McpStdioOptions::default()))
        );
        assert_eq!(parse_args(&os(&["--help"])), Ok(McpStdioArgs::Help));
        assert_eq!(parse_args(&os(&["-h"])), Ok(McpStdioArgs::Help));
        assert_eq!(
            parse_args(&os(&[
                "--state-dir",
                "/tmp/state",
                "--host-ca-der",
                "/tmp/ca.der"
            ])),
            Ok(McpStdioArgs::Run(McpStdioOptions {
                state_dir: Some(PathBuf::from("/tmp/state")),
                host_ca_der: Some(PathBuf::from("/tmp/ca.der")),
            }))
        );
    }

    #[test]
    fn parse_args_rejects_invalid_duplicate_missing_and_empty() {
        assert_eq!(
            parse_args(&os(&["--web-root", "/tmp"])),
            Err(McpStdioArgError::UnknownArgument)
        );
        assert_eq!(
            parse_args(&os(&["--state-dir"])),
            Err(McpStdioArgError::MissingValue)
        );
        assert_eq!(
            parse_args(&os(&["--host-ca-der"])),
            Err(McpStdioArgError::MissingValue)
        );
        assert_eq!(
            parse_args(&os(&["--state-dir", ""])),
            Err(McpStdioArgError::EmptyPath)
        );
        assert_eq!(
            parse_args(&os(&["--state-dir", "a", "--state-dir", "b"])),
            Err(McpStdioArgError::DuplicateFlag)
        );
        assert_eq!(
            parse_args(&os(&["--host-ca-der", "a", "--host-ca-der", "b"])),
            Err(McpStdioArgError::DuplicateFlag)
        );
    }

    #[test]
    fn read_bounded_line_handles_crlf_blanks_eof_and_oversize_recovery() {
        let mut cursor = Cursor::new(b"\n  \t \r\n{\"a\":1}\r\n123456789\n{\"b\":2}".to_vec());
        assert_eq!(
            read_bounded_line(&mut cursor, 8),
            Some(StdinFrame::Line(b"{\"a\":1}".to_vec()))
        );
        assert_eq!(
            read_bounded_line(&mut cursor, 8),
            Some(StdinFrame::Oversized)
        );
        assert_eq!(
            read_bounded_line(&mut cursor, 8),
            Some(StdinFrame::Line(b"{\"b\":2}".to_vec()))
        );
        assert_eq!(read_bounded_line(&mut cursor, 8), None);
    }

    #[test]
    fn read_bounded_line_enforces_exact_limit_and_eof_boundaries() {
        // Exact limit with CRLF passes.
        let mut exact_crlf = Cursor::new(b"12345678\r\n".to_vec());
        assert_eq!(
            read_bounded_line(&mut exact_crlf, 8),
            Some(StdinFrame::Line(b"12345678".to_vec()))
        );

        // limit + 1 without trailing newline at EOF must be Oversized.
        let mut eof_over = Cursor::new(b"123456789".to_vec());
        assert_eq!(
            read_bounded_line(&mut eof_over, 8),
            Some(StdinFrame::Oversized)
        );

        // limit bytes + '\r' at EOF (no '\n') is limit + 1 bytes -> Oversized.
        let mut eof_cr_over = Cursor::new(b"12345678\r".to_vec());
        assert_eq!(
            read_bounded_line(&mut eof_cr_over, 8),
            Some(StdinFrame::Oversized)
        );

        // limit bytes + '\r' + 'x' + '\n' -> Oversized.
        let mut cr_non_lf = Cursor::new(b"12345678\rx\n".to_vec());
        assert_eq!(
            read_bounded_line(&mut cr_non_lf, 8),
            Some(StdinFrame::Oversized)
        );

        // Single fill_buf chunk > limit + 1 ending with '\n' -> Oversized, then next line OK.
        let mut single_chunk = Cursor::new(b"0123456789abcdef\nok\n".to_vec());
        assert_eq!(
            read_bounded_line(&mut single_chunk, 8),
            Some(StdinFrame::Oversized)
        );
        assert_eq!(
            read_bounded_line(&mut single_chunk, 8),
            Some(StdinFrame::Line(b"ok".to_vec()))
        );

        // Invalid UTF-8 bytes are returned raw so parse_request maps them to -32700.
        let mut bad_utf8 = Cursor::new(vec![0xff, 0xfe, b'\n']);
        let frame = read_bounded_line(&mut bad_utf8, 8);
        assert_eq!(frame, Some(StdinFrame::Line(vec![0xff, 0xfe])));
        let StdinFrame::Line(raw) = frame.unwrap() else {
            unreachable!();
        };
        assert!(parse_request(&raw).is_err());
    }

    struct InterruptingReader {
        interrupted_once: bool,
        inner: Cursor<Vec<u8>>,
    }

    impl Read for InterruptingReader {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            if !self.interrupted_once {
                self.interrupted_once = true;
                return Err(io::Error::new(io::ErrorKind::Interrupted, "retry"));
            }
            self.inner.read(buf)
        }
    }

    #[test]
    fn read_bounded_line_retries_interrupted_reads() {
        let mut reader = BufReader::new(InterruptingReader {
            interrupted_once: false,
            inner: Cursor::new(b"{\"ok\":true}\n".to_vec()),
        });
        assert_eq!(
            read_bounded_line(&mut reader, 64),
            Some(StdinFrame::Line(b"{\"ok\":true}".to_vec()))
        );
    }

    struct FailingWriter(io::ErrorKind);

    impl Write for FailingWriter {
        fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
            Err(io::Error::new(self.0, "fail"))
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn write_reply_classifies_broken_pipe_separately_from_other_errors() {
        let reply = RpcResponse::error(Value::Null, ERR_INVALID_REQUEST, "Invalid Request");
        assert_eq!(
            write_reply(&mut FailingWriter(io::ErrorKind::BrokenPipe), &reply),
            Err(StdoutError::BrokenPipe)
        );
        assert_eq!(
            write_reply(&mut FailingWriter(io::ErrorKind::PermissionDenied), &reply),
            Err(StdoutError::Io)
        );
    }
}
