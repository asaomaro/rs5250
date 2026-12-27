//! Node-free subprocess and Linux real-PTY integration tests for `ts5250-server tui` (T13.cli-tui-linux).
use std::{
    fs,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    num::NonZeroU16,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
use tempfile::TempDir;
use ts5250_server::settings::{
    Actor, Authentication, Configuration, Endpoint, Identifier, Label, Scope, Security, Session,
    SessionKind, SettingsStore, System,
};

const NODE_FREE_PATH: &str = "/no-node-runtime";
const OTHER_CA_DER: &[u8] = include_bytes!("../../hostserver/tests/data/client_tls/other-ca.der");
const SERVER_CERT_DER: &[u8] = include_bytes!("../../hostserver/tests/data/client_tls/server.der");
const SERVER_KEY_DER: &[u8] =
    include_bytes!("../../hostserver/tests/data/client_tls/server-key.der");

fn server_bin() -> &'static str {
    env!("CARGO_BIN_EXE_rs5250-server")
}

fn state_dir() -> (TempDir, PathBuf) {
    let root = tempfile::tempdir().unwrap();
    let state = root.path().join("state");
    (root, state)
}

fn make_system(id: &str, host: &str, port: u16, security: Security) -> System {
    System {
        id: Identifier::new(id).unwrap(),
        label: Label::new(id).unwrap(),
        endpoint: Endpoint::new(host, port, security).unwrap(),
        ccsid: None,
        spool_ccsid: None,
        katakana_variant: None,
        ifs_path: None,
        sql_initial: None,
        color: None,
        signon_user: None,
        auto_signon: None,
    }
}

fn make_session(id: &str, system_id: &str, kind: SessionKind) -> Session {
    Session {
        id: Identifier::new(id).unwrap(),
        label: Label::new(id).unwrap(),
        system: Identifier::new(system_id).unwrap(),
        kind,
        ccsid: NonZeroU16::new(37),
        device: None,
        display_options: None,
        printer_options: None,
        keep_alive: None,
        idle_timeout: None,
        connection_hold: None,
        watermark: None,
        rescue_action: None,
        auto_start: None,
        associated_printer_timeout: None,
        close_associated_printer_with_last_session: None,
        device_name_retry: None,
        keep_alive_options: None,
        pc_command: None,
        dtaq_watch: None,
        msg_watch: None,
        webhook: None,
    }
}

fn seed_scope(state: &Path, scope: Scope, systems: Vec<System>, sessions: Vec<Session>) {
    let mut store = SettingsStore::open(state, Authentication::Local, None).unwrap();
    store
        .replace_configuration(&Actor::Local, &scope, Configuration { systems, sessions })
        .unwrap();
}

fn wait_for_exit(child: &mut Child, limit: Duration) -> std::process::ExitStatus {
    let deadline = Instant::now() + limit;
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return status;
        }
        assert!(
            Instant::now() < deadline,
            "tui process did not exit in time"
        );
        thread::sleep(Duration::from_millis(20));
    }
}

fn tn5250_send_record(stream: &mut TcpStream, data: &[u8]) {
    use ts5250_tn5250::protocol::gds::{RecordOptions, build_record};
    let mut rec = Vec::new();
    for byte in build_record(2, data, RecordOptions::default()).unwrap() {
        rec.push(byte);
        if byte == 0xff {
            rec.push(0xff);
        }
    }
    rec.extend_from_slice(&[0xff, 0xef]);
    stream.write_all(&rec).unwrap();
    stream.flush().unwrap();
}

fn tn5250_read_record(stream: &mut TcpStream) -> Vec<u8> {
    let mut out = Vec::new();
    let mut buf = [0u8; 1];
    loop {
        stream.read_exact(&mut buf).unwrap();
        if buf[0] == 0xff {
            stream.read_exact(&mut buf).unwrap();
            if buf[0] == 0xef {
                break;
            }
            if buf[0] == 0xff {
                out.push(0xff);
            }
        } else {
            out.push(buf[0]);
        }
    }
    out
}

fn tn5250_negotiate(stream: &mut TcpStream) {
    stream.write_all(&[255, 253, 0, 255, 251, 0]).unwrap();
    stream.flush().unwrap();
    let mut reply = [0u8; 6];
    stream.read_exact(&mut reply).unwrap();
    assert_eq!(reply, [255, 251, 0, 255, 253, 0]);
    tn5250_send_record(stream, &[4, 0xf3, 0, 5, 0xd9, 0x70, 0]);
    let query = tn5250_read_record(stream);
    assert!(query.len() > 10);
}

fn tls_server_config(cert_der: &[u8], key_der: &[u8]) -> std::sync::Arc<rustls::ServerConfig> {
    use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
    let cert = CertificateDer::from(cert_der.to_vec());
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key_der.to_vec()));
    std::sync::Arc::new(
        rustls::ServerConfig::builder_with_provider(std::sync::Arc::new(
            rustls::crypto::ring::default_provider(),
        ))
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![cert], key)
        .unwrap(),
    )
}

// ---------------------------------------------------------------------------
// Test 1: CLI help, errors, WrongKind, and busy state-dir
// ---------------------------------------------------------------------------

#[test]
fn tui_cli_help_errors_wrong_kind_and_busy_state() {
    let top_help = Command::new(server_bin())
        .env("PATH", NODE_FREE_PATH)
        .arg("--help")
        .output()
        .unwrap();
    assert!(top_help.status.success());
    assert!(top_help.stdout.is_empty());
    assert!(String::from_utf8_lossy(&top_help.stderr).contains("tui"));

    let sub_help = Command::new(server_bin())
        .env("PATH", NODE_FREE_PATH)
        .args(["tui", "--help"])
        .output()
        .unwrap();
    assert!(sub_help.status.success());
    assert!(sub_help.stdout.is_empty());
    assert!(String::from_utf8_lossy(&sub_help.stderr).contains("--session"));

    let missing = Command::new(server_bin())
        .env("PATH", NODE_FREE_PATH)
        .args(["tui"])
        .output()
        .unwrap();
    assert_eq!(missing.status.code(), Some(2));
    assert!(missing.stdout.is_empty());

    let bad_scope = Command::new(server_bin())
        .env("PATH", NODE_FREE_PATH)
        .args([
            "tui",
            "--state-dir",
            "/tmp/x",
            "--session",
            "s1",
            "--scope",
            "other",
        ])
        .output()
        .unwrap();
    assert_eq!(bad_scope.status.code(), Some(2));
    assert!(bad_scope.stdout.is_empty());

    // Busy state-dir
    let (_root, state) = state_dir();
    {
        let _held = SettingsStore::open(&state, Authentication::Local, None).unwrap();
        let busy = Command::new(server_bin())
            .env("PATH", NODE_FREE_PATH)
            .args(["tui", "--state-dir"])
            .arg(&state)
            .args(["--session", "disp1"])
            .output()
            .unwrap();
        assert!(!busy.status.success());
        assert!(busy.stdout.is_empty());
        assert!(!busy.stderr.is_empty());
    }

    // WrongKind (printer session) & missing session both fail cleanly and release settings.lock
    seed_scope(
        &state,
        Scope::LocalPersonal,
        vec![make_system("sys1", "127.0.0.1", 23, Security::Plaintext)],
        vec![make_session("prt1", "sys1", SessionKind::Printer)],
    );
    for sess in ["prt1", "missing1"] {
        let out = Command::new(server_bin())
            .env("PATH", NODE_FREE_PATH)
            .args(["tui", "--state-dir"])
            .arg(&state)
            .args(["--session", sess])
            .output()
            .unwrap();
        assert!(!out.status.success());
        assert!(out.stdout.is_empty());
        assert!(!out.stderr.is_empty());
        assert!(SettingsStore::open(&state, Authentication::Local, None).is_ok());
    }
}

// ---------------------------------------------------------------------------
// Test 2: TN5250 connect, ANSI render, hidden-field mask, multi-key input, Ctrl+Q
// ---------------------------------------------------------------------------

#[test]
fn tui_tn5250_connect_render_mask_input_and_ctrl_q_disconnect() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let tn_port = listener.local_addr().unwrap().port();
    let (aid_tx, aid_rx) = mpsc::channel::<Vec<u8>>();
    let (closed_tx, closed_rx) = mpsc::channel::<()>();

    let peer = thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        tn5250_negotiate(&mut s);
        // WTD: 'A' at (1,1), normal input at (4,9), hidden field (0x27) "SECRET" at (6,9), IC at (4,10)
        tn5250_send_record(
            &mut s,
            &[
                4, 0x11, 0, 8, 0x11, 1, 1, 0xc1, 0x11, 4, 9, 0x1d, 0x48, 0, 0x20, 0, 6, 0x11, 6, 9,
                0x1d, 0x48, 0, 0x27, 0, 6, 0xe2, 0xc5, 0xc3, 0xd9, 0xc5, 0xe3, 0x13, 4, 10,
            ],
        );
        tn5250_send_record(&mut s, &[4, 0x52, 0, 0]);
        let inbound = tn5250_read_record(&mut s);
        let _ = aid_tx.send(inbound);
        let mut buf = [0u8; 64];
        loop {
            match s.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
        }
        let _ = closed_tx.send(());
    });

    let (_root, state) = state_dir();
    seed_scope(
        &state,
        Scope::Shared,
        vec![make_system(
            "sys1",
            "127.0.0.1",
            tn_port,
            Security::Plaintext,
        )],
        vec![make_session("disp1", "sys1", SessionKind::Display)],
    );

    let mut child = Command::new(server_bin())
        .env("PATH", NODE_FREE_PATH)
        .args(["tui", "--state-dir"])
        .arg(&state)
        .args(["--session", "disp1", "--scope", "shared"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();

    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let (out_tx, out_rx) = mpsc::channel::<Vec<u8>>();
    let reader = thread::spawn(move || {
        let mut all = Vec::new();
        let mut buf = [0u8; 1024];
        loop {
            match stdout.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    all.extend_from_slice(&buf[..n]);
                    let _ = out_tx.send(buf[..n].to_vec());
                }
            }
        }
        all
    });

    // Wait for initial screen frame containing status bar and 'A'
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut seen = String::new();
    while Instant::now() < deadline {
        if let Ok(chunk) = out_rx.recv_timeout(Duration::from_millis(50)) {
            seen.push_str(&String::from_utf8_lossy(&chunk));
            if seen.contains("[rs5250-tui] disp1") && seen.contains('A') {
                break;
            }
        }
    }
    assert!(
        seen.contains("[rs5250-tui] disp1") && seen.contains('A'),
        "missing rendered ANSI frame: {seen:?}"
    );
    assert!(
        !seen.contains("SECRET"),
        "hidden field leaked to TUI stdout"
    );

    // Send multi-key chunk ("XY\r") -> verifies Mutation.next refresh & Enter AID 0xF1!
    stdin.write_all(b"XY\r").unwrap();
    stdin.flush().unwrap();
    let inbound = aid_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    assert!(
        inbound.contains(&0xf1),
        "expected Enter AID 0xF1 in inbound"
    );

    // Send Ctrl+Q (0x11) to disconnect cleanly
    stdin.write_all(&[0x11]).unwrap();
    stdin.flush().unwrap();

    let status = wait_for_exit(&mut child, Duration::from_secs(5));
    assert!(status.success(), "expected exit 0 on Ctrl+Q");
    let full_stdout = String::from_utf8_lossy(&reader.join().unwrap()).into_owned();
    assert!(!full_stdout.contains("SECRET"));
    let mut stderr = String::new();
    child
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut stderr)
        .unwrap();
    assert!(stderr.is_empty(), "unexpected stderr: {stderr:?}");
    closed_rx
        .recv_timeout(Duration::from_secs(3))
        .expect("peer socket must close on Ctrl+Q");
    peer.join().unwrap();
    assert!(SettingsStore::open(&state, Authentication::Local, None).is_ok());
}

// ---------------------------------------------------------------------------
// Test 3: TLS fail-closed (missing CA & untrusted CA) and unreachable host
// ---------------------------------------------------------------------------

#[test]
fn tui_tls_fail_closed_and_unreachable_host() {
    let (_root, state) = state_dir();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let tls_port = listener.local_addr().unwrap().port();
    let cfg = tls_server_config(SERVER_CERT_DER, SERVER_KEY_DER);

    // Pick a closed port for unreachable check
    let closed_port = {
        let tmp = TcpListener::bind("127.0.0.1:0").unwrap();
        tmp.local_addr().unwrap().port()
    };

    seed_scope(
        &state,
        Scope::LocalPersonal,
        vec![
            make_system("tls1", "127.0.0.1", tls_port, Security::Tls),
            make_system("dead1", "127.0.0.1", closed_port, Security::Plaintext),
        ],
        vec![
            make_session("tls_disp", "tls1", SessionKind::Display),
            make_session("dead_disp", "dead1", SessionKind::Display),
        ],
    );

    // 1. TLS without --host-ca-der -> non-zero, no plaintext fallback, lock released
    let no_ca = Command::new(server_bin())
        .env("PATH", NODE_FREE_PATH)
        .args(["tui", "--state-dir"])
        .arg(&state)
        .args(["--session", "tls_disp"])
        .output()
        .unwrap();
    assert!(!no_ca.status.success());
    assert!(!no_ca.stderr.is_empty());
    assert!(SettingsStore::open(&state, Authentication::Local, None).is_ok());

    // 2. TLS with untrusted --host-ca-der -> handshake rejected, non-zero, lock released
    let ca_dir = tempfile::tempdir().unwrap();
    let other_ca = ca_dir.path().join("other-ca.der");
    fs::write(&other_ca, OTHER_CA_DER).unwrap();
    let peer = thread::spawn(move || {
        let (mut tcp, _) = listener.accept().unwrap();
        let mut conn = rustls::ServerConnection::new(cfg).unwrap();
        assert!(conn.complete_io(&mut tcp).is_err());
    });
    let untrusted = Command::new(server_bin())
        .env("PATH", NODE_FREE_PATH)
        .args(["tui", "--state-dir"])
        .arg(&state)
        .args(["--session", "tls_disp", "--host-ca-der"])
        .arg(&other_ca)
        .output()
        .unwrap();
    assert!(!untrusted.status.success());
    assert!(!untrusted.stderr.is_empty());
    peer.join().unwrap();
    assert!(SettingsStore::open(&state, Authentication::Local, None).is_ok());

    // 3. Unreachable host -> non-zero, lock released
    let dead = Command::new(server_bin())
        .env("PATH", NODE_FREE_PATH)
        .args(["tui", "--state-dir"])
        .arg(&state)
        .args(["--session", "dead_disp"])
        .output()
        .unwrap();
    assert!(!dead.status.success());
    assert!(!dead.stderr.is_empty());
    assert!(SettingsStore::open(&state, Authentication::Local, None).is_ok());
}

// ---------------------------------------------------------------------------
// Test 4: Clean shutdown on SIGTERM, stdin EOF, stdout BrokenPipe, and host close
// ---------------------------------------------------------------------------

#[test]
fn tui_shutdown_on_sigterm_eof_and_broken_pipe() {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Mode {
        Sigterm,
        Eof,
        BrokenPipe,
        HostClose,
    }

    for mode in [Mode::Sigterm, Mode::Eof, Mode::BrokenPipe, Mode::HostClose] {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let tn_port = listener.local_addr().unwrap().port();
        let (ready_tx, ready_rx) = mpsc::channel::<()>();
        let (trigger_tx, trigger_rx) = mpsc::channel::<()>();
        let (closed_tx, closed_rx) = mpsc::channel::<()>();
        let peer = thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            tn5250_negotiate(&mut s);
            tn5250_send_record(&mut s, &[4, 0x11, 0, 8, 0x11, 1, 1, 0xc1]);
            let _ = ready_tx.send(());
            match mode {
                Mode::BrokenPipe => {
                    if trigger_rx.recv_timeout(Duration::from_secs(3)).is_ok() {
                        // Send a second WTD screen so the TUI performs a real stdout write
                        // after stdout is closed while stdin remains open.
                        tn5250_send_record(&mut s, &[4, 0x11, 0, 8, 0x11, 1, 1, 0xc2]);
                    }
                    let mut buf = [0u8; 64];
                    loop {
                        match s.read(&mut buf) {
                            Ok(0) | Err(_) => break,
                            Ok(_) => {}
                        }
                    }
                }
                Mode::HostClose => {
                    let _ = trigger_rx.recv_timeout(Duration::from_secs(3));
                    drop(s);
                }
                Mode::Sigterm | Mode::Eof => {
                    let mut buf = [0u8; 64];
                    loop {
                        match s.read(&mut buf) {
                            Ok(0) | Err(_) => break,
                            Ok(_) => {}
                        }
                    }
                }
            }
            let _ = closed_tx.send(());
        });

        let (_root, state) = state_dir();
        seed_scope(
            &state,
            Scope::LocalPersonal,
            vec![make_system(
                "sys1",
                "127.0.0.1",
                tn_port,
                Security::Plaintext,
            )],
            vec![make_session("disp1", "sys1", SessionKind::Display)],
        );

        let mut cmd = Command::new(server_bin());
        cmd.env("PATH", NODE_FREE_PATH)
            .args(["tui", "--state-dir"])
            .arg(&state)
            .args(["--session", "disp1"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
            cmd.creation_flags(CREATE_NEW_PROCESS_GROUP);
        }
        let mut child = cmd.spawn().unwrap();
        let mut stdin = Some(child.stdin.take().unwrap());
        let mut stdout = child.stdout.take().unwrap();

        ready_rx
            .recv_timeout(Duration::from_secs(3))
            .expect("peer negotiation did not complete");
        // Wait for at least one byte of rendered output
        let mut one = [0u8; 1];
        stdout.read_exact(&mut one).unwrap();

        match mode {
            Mode::Sigterm => {
                #[cfg(unix)]
                {
                    let kill = Command::new("/bin/kill")
                        .args(["-TERM", &child.id().to_string()])
                        .status()
                        .unwrap();
                    assert!(kill.success());
                }
                #[cfg(windows)]
                {
                    unsafe extern "system" {
                        fn GenerateConsoleCtrlEvent(dw_ctrl_event: u32, dw_process_group_id: u32)
                        -> i32;
                    }
                    const CTRL_BREAK_EVENT: u32 = 1;
                    let ok = unsafe { GenerateConsoleCtrlEvent(CTRL_BREAK_EVENT, child.id()) };
                    assert_ne!(ok, 0, "GenerateConsoleCtrlEvent(CTRL_BREAK_EVENT) failed");
                }
            }
            Mode::Eof => {
                let _ = stdin.take();
            }
            Mode::BrokenPipe => {
                drop(stdout);
                // Keep stdin open until after exit; trigger a real host screen write so
                // TUI stdout write hits BrokenPipe directly.
                let _ = trigger_tx.send(());
            }
            Mode::HostClose => {
                // Keep stdin open until after exit; peer closes the TCP connection.
                let _ = trigger_tx.send(());
            }
        }

        let status = wait_for_exit(&mut child, Duration::from_secs(5));
        drop(stdin);
        assert!(status.success(), "expected clean exit 0");
        closed_rx
            .recv_timeout(Duration::from_secs(3))
            .expect("peer socket must close");
        peer.join().unwrap();
        assert!(SettingsStore::open(&state, Authentication::Local, None).is_ok());
    }
}

// ---------------------------------------------------------------------------
// Test 5: Real Linux PTY raw-mode entry, rendering, input, and termios restore
// ---------------------------------------------------------------------------

#[cfg(target_os = "linux")]
#[test]
fn tui_real_linux_pty_raw_mode_and_restore() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let tn_port = listener.local_addr().unwrap().port();
    let (aid_tx, aid_rx) = mpsc::channel::<Vec<u8>>();
    let peer = thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        tn5250_negotiate(&mut s);
        tn5250_send_record(
            &mut s,
            &[
                4, 0x11, 0, 8, 0x11, 1, 1, 0xc1, 0x11, 4, 9, 0x1d, 0x48, 0, 0x20, 0, 6, 0x11, 6, 9,
                0x1d, 0x48, 0, 0x27, 0, 6, 0xe2, 0xc5, 0xc3, 0xd9, 0xc5, 0xe3, 0x13, 4, 10,
            ],
        );
        tn5250_send_record(&mut s, &[4, 0x52, 0, 0]);
        let inbound = tn5250_read_record(&mut s);
        let _ = aid_tx.send(inbound);
        // Send a post-Enter confirmation screen ('B' = 0xC2) so the PTY deterministically
        // observes the round-trip before sending Ctrl+Q.
        tn5250_send_record(&mut s, &[4, 0x11, 0, 8, 0x11, 1, 1, 0xc2]);
        let mut buf = [0u8; 64];
        let _ = s.read(&mut buf);
    });

    let (_root, state) = state_dir();
    seed_scope(
        &state,
        Scope::LocalPersonal,
        vec![make_system(
            "sys1",
            "127.0.0.1",
            tn_port,
            Security::Plaintext,
        )],
        vec![make_session("disp1", "sys1", SessionKind::Display)],
    );

    let py = r#"
import os, pty, select, subprocess, sys, termios, time

bin_path, state_dir = sys.argv[1], sys.argv[2]
master, slave = pty.openpty()
orig = termios.tcgetattr(slave)
env = {"PATH": "/no-node-runtime"}
proc = subprocess.Popen(
    [bin_path, "tui", "--state-dir", state_dir, "--session", "disp1"],
    stdin=slave, stdout=slave, stderr=subprocess.PIPE, env=env, close_fds=True,
)
buf = bytearray()
deadline = time.monotonic() + 5.0
raw_seen = False
while time.monotonic() < deadline:
    cur = termios.tcgetattr(slave)
    if not (cur[3] & termios.ECHO) and not (cur[3] & termios.ICANON):
        raw_seen = True
    r, _, _ = select.select([master], [], [], 0.05)
    if r:
        buf.extend(os.read(master, 4096))
        if b"[rs5250-tui] disp1" in buf and b"\r\n" in buf:
            cur = termios.tcgetattr(slave)
            if not (cur[3] & termios.ECHO) and not (cur[3] & termios.ICANON):
                raw_seen = True
            break
assert raw_seen, "PTY did not enter raw mode"
assert b"SECRET" not in buf, "hidden field leaked to PTY"
os.write(master, b"XY\r")
ack_deadline = time.monotonic() + 3.0
after = bytearray()
while time.monotonic() < ack_deadline:
    r, _, _ = select.select([master], [], [], 0.05)
    if r:
        after.extend(os.read(master, 4096))
        if b"B" in after:
            break
assert b"B" in after, "post-Enter screen update not received on PTY"
os.write(master, b"\x11")
rc = proc.wait(timeout=5)
assert rc == 0, f"expected rc 0, got {rc}"
restored = termios.tcgetattr(slave)
assert (restored[3] & termios.ECHO) == (orig[3] & termios.ECHO), "ECHO not restored"
assert (restored[3] & termios.ICANON) == (orig[3] & termios.ICANON), "ICANON not restored"
os.close(slave)
os.close(master)
"#;

    let out = Command::new("/usr/bin/python3")
        .args(["-I", "-c", py, server_bin()])
        .arg(&state)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "PTY test failed: stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let inbound = aid_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    assert!(inbound.contains(&0xf1), "expected Enter AID 0xF1 from PTY");
    peer.join().unwrap();
    assert!(SettingsStore::open(&state, Authentication::Local, None).is_ok());
}
