//! Node-free subprocess integration tests for `ts5250-server mcp-stdio` (T13.mcp-stdio).
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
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
const SYNTHETIC_PASS: &str = "SYNTHETIC_STDIO_SECRET_99";
const OTHER_CA_DER: &[u8] = include_bytes!("../../hostserver/tests/data/client_tls/other-ca.der");
const SERVER_CERT_DER: &[u8] = include_bytes!("../../hostserver/tests/data/client_tls/server.der");
const SERVER_KEY_DER: &[u8] =
    include_bytes!("../../hostserver/tests/data/client_tls/server-key.der");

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

fn ebcdic37_padded(text: &str, len: usize) -> Vec<u8> {
    let mut out = vec![0x40u8; len];
    for (i, b) in text.bytes().take(len).enumerate() {
        out[i] = match b {
            b'A'..=b'I' => 0xc1 + (b - b'A'),
            b'J'..=b'R' => 0xd1 + (b - b'J'),
            b'S'..=b'Z' => 0xe2 + (b - b'S'),
            b'0'..=b'9' => 0xf0 + (b - b'0'),
            b'*' => 0x5c,
            _ => 0x40,
        };
    }
    out
}

fn server_bin() -> &'static str {
    env!("CARGO_BIN_EXE_rs5250-server")
}

fn state_dir() -> (TempDir, PathBuf) {
    let root = tempfile::tempdir().unwrap();
    let state = root.path().join("state");
    (root, state)
}

fn spawn_mcp_stdio(state: Option<&Path>, ca_der: Option<&Path>) -> Child {
    let mut cmd = Command::new(server_bin());
    cmd.env("PATH", NODE_FREE_PATH)
        .env_remove("TS5250_STATE_KEY")
        .arg("mcp-stdio");
    if let Some(dir) = state {
        cmd.arg("--state-dir").arg(dir);
    }
    if let Some(ca) = ca_der {
        cmd.arg("--host-ca-der").arg(ca);
    }
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn ts5250-server mcp-stdio")
}

fn send_json(stdin: &mut ChildStdin, payload: &Value) {
    let line = serde_json::to_string(payload).unwrap();
    stdin.write_all(line.as_bytes()).unwrap();
    stdin.write_all(b"\n").unwrap();
    stdin.flush().unwrap();
}

fn read_json_line(reader: &mut BufReader<ChildStdout>) -> Value {
    let mut line = String::new();
    let n = reader.read_line(&mut line).unwrap();
    assert!(n > 0, "unexpected EOF on mcp-stdio stdout");
    assert!(
        line.ends_with('\n'),
        "stdout line must be newline-delimited"
    );
    serde_json::from_str(line.trim_end_matches('\n'))
        .unwrap_or_else(|e| panic!("non-JSON line on stdout: {e}: {line:?}"))
}

fn call_tool(
    stdin: &mut ChildStdin,
    stdout: &mut BufReader<ChildStdout>,
    id: i64,
    name: &str,
    args: Value,
) -> Value {
    send_json(
        stdin,
        &json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "tools/call",
            "params": { "name": name, "arguments": args }
        }),
    );
    let reply = read_json_line(stdout);
    assert_eq!(reply["jsonrpc"], "2.0");
    assert_eq!(reply["id"], id);
    assert!(
        reply.get("error").is_none(),
        "unexpected rpc error: {reply:?}"
    );
    reply["result"].clone()
}

fn seed_configuration(state: &Path, systems: Vec<System>, sessions: Vec<Session>) {
    let mut store = SettingsStore::open(state, Authentication::Local, None).unwrap();
    let cfg = Configuration { systems, sessions };
    store
        .replace_configuration(&Actor::Local, &Scope::Shared, cfg.clone())
        .unwrap();
    store
        .replace_configuration(&Actor::Local, &Scope::LocalPersonal, cfg)
        .unwrap();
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

fn make_tn5250_session(id: &str, system_id: &str) -> Session {
    Session {
        id: Identifier::new(id).unwrap(),
        label: Label::new(id).unwrap(),
        system: Identifier::new(system_id).unwrap(),
        kind: SessionKind::Display,
        ccsid: std::num::NonZeroU16::new(37),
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

fn wait_for_exit(child: &mut Child, limit: Duration) -> std::process::ExitStatus {
    let deadline = Instant::now() + limit;
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return status;
        }
        assert!(
            Instant::now() < deadline,
            "mcp-stdio process did not exit in time"
        );
        thread::sleep(Duration::from_millis(20));
    }
}

// ---------------------------------------------------------------------------
// Synthetic TN5250 & Hostserver wire helpers
// ---------------------------------------------------------------------------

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

fn wire_frame(
    server_id: u16,
    req_rep_id: u16,
    corr: u32,
    template: &[u8],
    params: &[(u16, &[u8])],
) -> Vec<u8> {
    let mut body = Vec::new();
    body.extend_from_slice(template);
    for (cp, payload) in params {
        body.extend_from_slice(&((payload.len() + 6) as u32).to_be_bytes());
        body.extend_from_slice(&cp.to_be_bytes());
        body.extend_from_slice(payload);
    }
    let total = (20 + body.len()) as u32;
    let mut frame = Vec::with_capacity(total as usize);
    frame.extend_from_slice(&total.to_be_bytes());
    frame.extend_from_slice(&0u16.to_be_bytes());
    frame.extend_from_slice(&server_id.to_be_bytes());
    frame.extend_from_slice(&0u32.to_be_bytes());
    frame.extend_from_slice(&corr.to_be_bytes());
    frame.extend_from_slice(&(template.len() as u16).to_be_bytes());
    frame.extend_from_slice(&req_rep_id.to_be_bytes());
    frame.extend_from_slice(&body);
    frame
}

fn read_frame(stream: &mut TcpStream) -> Vec<u8> {
    let mut hdr = [0u8; 20];
    stream.read_exact(&mut hdr).unwrap();
    let total = u32::from_be_bytes(hdr[..4].try_into().unwrap()) as usize;
    let mut frame = Vec::with_capacity(total);
    frame.extend_from_slice(&hdr);
    frame.resize(total, 0);
    stream.read_exact(&mut frame[20..]).unwrap();
    frame
}

fn frame_corr(frame: &[u8]) -> u32 {
    u32::from_be_bytes(frame[12..16].try_into().unwrap())
}

fn frame_id(frame: &[u8]) -> u16 {
    u16::from_be_bytes(frame[18..20].try_into().unwrap())
}

fn serve_signon_attrs(stream: &mut TcpStream) {
    let req = read_frame(stream);
    assert_eq!(frame_id(&req), 0x7003);
    stream
        .write_all(&wire_frame(
            0xe009,
            0xf003,
            0,
            &0u32.to_be_bytes(),
            &[
                (0x1101, &0x0007_0501u32.to_be_bytes()),
                (0x1102, &18u16.to_be_bytes()),
                (0x1103, &[8, 7, 6, 5, 4, 3, 2, 1]),
                (0x1119, &[2]),
            ],
        ))
        .unwrap();
    stream.flush().unwrap();
    let _ = read_frame(stream);
}

fn spawn_signon_attrs(count: usize) -> (u16, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let h = thread::spawn(move || {
        for _ in 0..count {
            let (mut s, _) = listener.accept().unwrap();
            s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            serve_signon_attrs(&mut s);
        }
    });
    (port, h)
}

fn serve_service_bootstrap(stream: &mut TcpStream, server_id: u16) {
    let r1 = read_frame(stream);
    let mut seed_tpl = vec![0u8; 4];
    seed_tpl.extend_from_slice(&[8, 7, 6, 5, 4, 3, 2, 1]);
    stream
        .write_all(&wire_frame(
            server_id,
            0xf001,
            frame_corr(&r1),
            &seed_tpl,
            &[],
        ))
        .unwrap();
    let r2 = read_frame(stream);
    stream
        .write_all(&wire_frame(
            server_id,
            0xf002,
            frame_corr(&r2),
            &[0; 4],
            &[],
        ))
        .unwrap();
    stream.flush().unwrap();
}

fn db_reply(corr: u32, class: u16, code: i32, params: &[(u16, &[u8])]) -> Vec<u8> {
    let mut bytes = vec![0u8; 40];
    bytes[6..8].copy_from_slice(&[0xe0, 4]);
    bytes[12..16].copy_from_slice(&corr.to_be_bytes());
    bytes[16..20].copy_from_slice(&[0, 20, 0x28, 0]);
    bytes[20..22].copy_from_slice(&0x4000u16.to_be_bytes());
    bytes[34..36].copy_from_slice(&class.to_be_bytes());
    bytes[36..40].copy_from_slice(&code.to_be_bytes());
    for (cp, payload) in params {
        bytes.extend_from_slice(&((payload.len() + 6) as u32).to_be_bytes());
        bytes.extend_from_slice(&cp.to_be_bytes());
        bytes.extend_from_slice(payload);
    }
    let len = bytes.len() as u32;
    bytes[..4].copy_from_slice(&len.to_be_bytes());
    bytes
}

// ---------------------------------------------------------------------------
// Test 1: CLI errors, --help, and stdout purity (Node-free PATH)
// ---------------------------------------------------------------------------

#[test]
fn mcp_stdio_cli_errors_help_and_stdout_purity() {
    // 1. Top-level --help lists mcp-stdio on stderr only.
    let top_help = Command::new(server_bin())
        .env("PATH", NODE_FREE_PATH)
        .arg("--help")
        .output()
        .unwrap();
    assert!(top_help.status.success());
    assert!(top_help.stdout.is_empty());
    assert!(String::from_utf8_lossy(&top_help.stderr).contains("mcp-stdio"));

    // 2. mcp-stdio --help writes usage to stderr only, stdout empty, exit 0.
    let sub_help = Command::new(server_bin())
        .env("PATH", NODE_FREE_PATH)
        .args(["mcp-stdio", "--help"])
        .output()
        .unwrap();
    assert!(sub_help.status.success());
    assert!(sub_help.stdout.is_empty());
    assert!(String::from_utf8_lossy(&sub_help.stderr).contains("--state-dir"));

    // 3. Unknown flag exits 2 with empty stdout and diagnostic on stderr.
    let unknown = Command::new(server_bin())
        .env("PATH", NODE_FREE_PATH)
        .args(["mcp-stdio", "--unknown-flag"])
        .output()
        .unwrap();
    assert_eq!(unknown.status.code(), Some(2));
    assert!(unknown.stdout.is_empty());
    assert!(!unknown.stderr.is_empty());

    // 4. Invalid --host-ca-der exits non-zero with empty stdout.
    let tmp = tempfile::tempdir().unwrap();
    let bad_ca = tmp.path().join("bad.der");
    fs::write(&bad_ca, b"not-a-der-cert").unwrap();
    let bad_ca_out = Command::new(server_bin())
        .env("PATH", NODE_FREE_PATH)
        .args(["mcp-stdio", "--host-ca-der"])
        .arg(&bad_ca)
        .output()
        .unwrap();
    assert!(!bad_ca_out.status.success());
    assert!(bad_ca_out.stdout.is_empty());
    assert!(!bad_ca_out.stderr.is_empty());

    // 5. Busy --state-dir (held by another SettingsStore) exits non-zero with empty stdout.
    let (_root, state) = state_dir();
    let _held = SettingsStore::open(&state, Authentication::Local, None).unwrap();
    let busy = Command::new(server_bin())
        .env("PATH", NODE_FREE_PATH)
        .args(["mcp-stdio", "--state-dir"])
        .arg(&state)
        .output()
        .unwrap();
    assert!(!busy.status.success());
    assert!(busy.stdout.is_empty());
    assert!(!busy.stderr.is_empty());
}

// ---------------------------------------------------------------------------
// Test 2: JSON-RPC 2.0 framing, pipelining, boundaries, and MCP lifecycle
// ---------------------------------------------------------------------------

#[test]
fn mcp_stdio_jsonrpc_boundaries_pipelining_and_lifecycle() {
    let mut child = spawn_mcp_stdio(None, None);
    let mut stdin = child.stdin.take().unwrap();

    // Pipeline all boundary & lifecycle inputs before closing stdin (including
    // invalid UTF-8, oversized > 64 KiB line, notifications, and final line with no '\n').
    let mut input = Vec::new();
    input.extend_from_slice(b"\n   \t \r\n");
    input.extend_from_slice(&[0xff, 0xfe, b'\n']);
    input.extend_from_slice(b"{not-json}\n");
    input.extend_from_slice(b"[{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}]\n");
    input.extend_from_slice(b"{\"jsonrpc\":\"2.0\",\"id\":null,\"method\":\"ping\"}\n");
    // Oversized line (64 KiB + 32 bytes) followed by recovery line.
    input.extend_from_slice(b"{\"jsonrpc\":\"2.0\",\"id\":99,\"method\":\"ping\",\"pad\":\"");
    input.extend_from_slice(&vec![b'x'; 64 * 1024 + 32]);
    input.extend_from_slice(b"\"}\n");
    input.extend_from_slice(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\"}\r\n");
    // Notification (omitted id) must emit NO stdout line.
    input.extend_from_slice(b"{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n");
    input.extend_from_slice(b"{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"unknown/method\"}\n");
    input.extend_from_slice(
        b"{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"tools/call\",\"params\":{\"name\":\"no_such_tool\"}}\n",
    );
    input.extend_from_slice(b"{\"jsonrpc\":\"2.0\",\"id\":4,\"method\":\"tools/list\"}\n");
    // Final non-newline-terminated line before EOF.
    input.extend_from_slice(b"{\"jsonrpc\":\"2.0\",\"id\":5,\"method\":\"ping\"}");

    stdin.write_all(&input).unwrap();
    drop(stdin);

    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        output.stderr.is_empty(),
        "expected empty stderr on clean run, got: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout_text = std::str::from_utf8(&output.stdout).unwrap();
    let replies: Vec<Value> = stdout_text
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    // Exactly 10 responses (blank lines and notifications/initialized emitted nothing).
    assert_eq!(replies.len(), 10, "replies: {replies:?}");
    assert_eq!(replies[0]["error"]["code"], -32700); // invalid UTF-8
    assert_eq!(replies[0]["id"], Value::Null);
    assert_eq!(replies[1]["error"]["code"], -32700); // invalid JSON
    assert_eq!(replies[2]["error"]["code"], -32600); // batch array
    assert_eq!(replies[3]["error"]["code"], -32600); // id: null
    assert_eq!(replies[4]["error"]["code"], -32600); // oversized > 64 KiB
    assert_eq!(replies[4]["id"], Value::Null);
    // Recovery after oversize: initialize succeeded.
    assert_eq!(replies[5]["id"], 1);
    assert_eq!(replies[5]["result"]["protocolVersion"], "2025-03-26");
    // Unknown method
    assert_eq!(replies[6]["id"], 2);
    assert_eq!(replies[6]["error"]["code"], -32601);
    // Unknown tool
    assert_eq!(replies[7]["id"], 3);
    assert_eq!(replies[7]["error"]["code"], -32602);
    // tools/list returns all 62 tools
    assert_eq!(replies[8]["id"], 4);
    assert_eq!(replies[8]["result"]["tools"].as_array().unwrap().len(), 62);
    // Final line without trailing newline processed cleanly
    assert_eq!(replies[9]["id"], 5);
    assert_eq!(replies[9]["result"], json!({}));
}

// ---------------------------------------------------------------------------
// Test 3: End-to-end 5250 terminal operations & hidden-field masking
// ---------------------------------------------------------------------------

#[test]
fn mcp_stdio_terminal_end_to_end_and_missing_state_dir() {
    // 1. Without --state-dir, settings_list_configuration fails safely without panic.
    {
        let mut child = spawn_mcp_stdio(None, None);
        let mut stdin = child.stdin.take().unwrap();
        let mut stdout = BufReader::new(child.stdout.take().unwrap());
        let res = call_tool(
            &mut stdin,
            &mut stdout,
            1,
            "settings_list_configuration",
            json!({}),
        );
        assert_eq!(res["isError"], true);
        drop(stdin);
        let status = wait_for_exit(&mut child, Duration::from_secs(5));
        assert!(status.success());
    }

    // 2. With --state-dir and synthetic TN5250 peer: full flow + hidden-field masking.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let tn_port = listener.local_addr().unwrap().port();
    let (aid_tx, aid_rx) = mpsc::channel::<Vec<u8>>();
    let peer = thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        tn5250_negotiate(&mut s);
        // WTD: 'A' at (1,1), input field at (4,9), hidden field (0x27) "SECRET" at (6,9), IC at (4,10)
        let wtd = vec![
            4, 0x11, 0, 8, 0x11, 1, 1, 0xc1, 0x11, 4, 9, 0x1d, 0x48, 0, 0x20, 0, 6, 0x11, 6, 9,
            0x1d, 0x48, 0, 0x27, 0, 6, 0xe2, 0xc5, 0xc3, 0xd9, 0xc5, 0xe3, 0x13, 4, 10,
        ];
        tn5250_send_record(&mut s, &wtd);
        tn5250_send_record(&mut s, &[0x04, 0x52, 0x00, 0x00]); // Read MDT Fields
        let inbound = tn5250_read_record(&mut s);
        let _ = aid_tx.send(inbound);
        let mut buf = [0u8; 64];
        let _ = s.read(&mut buf);
    });

    let (_root, state) = state_dir();
    seed_configuration(
        &state,
        vec![make_system(
            "sys1",
            "127.0.0.1",
            tn_port,
            Security::Plaintext,
        )],
        vec![make_tn5250_session("term1", "sys1")],
    );

    let mut child = spawn_mcp_stdio(Some(&state), None);
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());

    let cfg = call_tool(
        &mut stdin,
        &mut stdout,
        1,
        "settings_list_configuration",
        json!({ "scope": "shared" }),
    );
    assert_eq!(cfg["isError"], false);
    assert_eq!(
        cfg["structuredContent"]["configuration"]["systems"][0]["id"],
        "sys1"
    );

    let connected = call_tool(
        &mut stdin,
        &mut stdout,
        2,
        "terminal_connect",
        json!({ "session": "term1" }),
    );
    assert_eq!(connected["isError"], false, "connect failed: {connected:?}");
    let terminal_id = connected["structuredContent"]["handle"]
        .as_str()
        .unwrap()
        .to_owned();

    let listed = call_tool(&mut stdin, &mut stdout, 3, "terminal_list", json!({}));
    assert_eq!(listed["isError"], false);
    assert_eq!(listed["structuredContent"].as_array().unwrap().len(), 1);

    // Wait for WTD screen to arrive; hidden field "SECRET" must NEVER appear.
    let mut snapshot = Value::Null;
    for attempt in 0..40 {
        let snap = call_tool(
            &mut stdin,
            &mut stdout,
            10 + attempt,
            "terminal_snapshot",
            json!({ "handle": terminal_id }),
        );
        if snap["isError"] == false
            && snap["structuredContent"]["view"]["cursor"] == 249
            && snap["structuredContent"]["view"]["locked"] == false
        {
            snapshot = snap;
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(snapshot["isError"], false);
    let snap_text = serde_json::to_string(&snapshot).unwrap();
    assert!(snap_text.contains('A'));
    assert!(
        !snap_text.contains("SECRET"),
        "hidden field leaked in snapshot"
    );
    let version = snapshot["structuredContent"]["view"]["version"]
        .as_str()
        .unwrap()
        .to_owned();

    // Type into input field, then send Enter.
    let typed = call_tool(
        &mut stdin,
        &mut stdout,
        50,
        "terminal_input",
        json!({ "handle": terminal_id, "version": version, "action": { "type": "text", "text": "XY" } }),
    );
    assert_eq!(typed["isError"], false, "typed failed: {typed:?}");
    let typed_text = serde_json::to_string(&typed).unwrap();
    assert!(
        !typed_text.contains("SECRET"),
        "hidden field leaked in input reply"
    );

    let snap2 = call_tool(
        &mut stdin,
        &mut stdout,
        51,
        "terminal_snapshot",
        json!({ "handle": terminal_id }),
    );
    assert_eq!(snap2["isError"], false);
    assert!(
        !serde_json::to_string(&snap2).unwrap().contains("SECRET"),
        "hidden field leaked in snapshot"
    );
    let version2 = snap2["structuredContent"]["view"]["version"]
        .as_str()
        .unwrap()
        .to_owned();

    let enter = call_tool(
        &mut stdin,
        &mut stdout,
        52,
        "terminal_input",
        json!({ "handle": terminal_id, "version": version2, "action": { "type": "aid", "key": "Enter" } }),
    );
    assert_eq!(enter["isError"], false);
    let inbound = aid_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    assert!(
        inbound.contains(&0xf1),
        "expected Enter AID 0xF1 in inbound"
    );

    let disc = call_tool(
        &mut stdin,
        &mut stdout,
        53,
        "terminal_disconnect",
        json!({ "handle": terminal_id }),
    );
    assert_eq!(disc["isError"], false);
    assert_eq!(disc["structuredContent"]["state"], "closed");

    drop(stdin);
    let status = wait_for_exit(&mut child, Duration::from_secs(5));
    assert!(status.success());
    peer.join().unwrap();
}

// ---------------------------------------------------------------------------
// Test 4: Host services, TLS fail-closed, and credential secrecy
// ---------------------------------------------------------------------------

#[test]
fn mcp_stdio_host_services_tls_fail_closed_and_secrecy() {
    let (_root, state) = state_dir();
    seed_configuration(
        &state,
        vec![
            make_system("plain1", "127.0.0.1", 23, Security::Plaintext),
            make_system("tls1", "127.0.0.1", 992, Security::Tls),
        ],
        vec![],
    );

    let mut child = spawn_mcp_stdio(Some(&state), None);
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let creds = json!({ "user": "USER", "password": SYNTHETIC_PASS });

    // 1. TLS without --host-ca-der uses OS roots and fails closed on unreachable/untrusted peer, no plaintext fallback.
    let tls_err = call_tool(
        &mut stdin,
        &mut stdout,
        1,
        "host_attributes",
        json!({
            "system": "tls1",
            "selection": { "scope": "shared" }
        }),
    );
    assert_eq!(tls_err["isError"], true);
    let err_code = tls_err["structuredContent"]["code"]
        .as_str()
        .or_else(|| tls_err["structuredContent"]["error"]["code"].as_str());
    assert!(
        matches!(err_code, Some("CONFLICT" | "HOST_ERROR")),
        "unexpected tls_err: {tls_err:?}"
    );

    // 2. host_attributes over synthetic signon peer.
    {
        let (signon_port, sp) = spawn_signon_attrs(1);
        let res = call_tool(
            &mut stdin,
            &mut stdout,
            2,
            "host_attributes",
            json!({
                "system": "plain1",
                "selection": { "scope": "shared" },
                "ports": { "signon_port": signon_port }
            }),
        );
        assert_eq!(res["isError"], false);
        assert_eq!(res["structuredContent"]["password_level"], 2);
        sp.join().unwrap();
    }

    // 3. host_signon_verify refusal must NOT leak SYNTHETIC_PASS.
    {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let signon_port = listener.local_addr().unwrap().port();
        let peer = thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let req = read_frame(&mut s);
            assert_eq!(frame_id(&req), 0x7003);
            s.write_all(&wire_frame(
                0xe009,
                0xf003,
                0,
                &0u32.to_be_bytes(),
                &[
                    (0x1101, &0x0007_0501u32.to_be_bytes()),
                    (0x1102, &18u16.to_be_bytes()),
                    (0x1103, &[8, 7, 6, 5, 4, 3, 2, 1]),
                    (0x1119, &[2]),
                ],
            ))
            .unwrap();
            let info = read_frame(&mut s);
            assert_eq!(frame_id(&info), 0x7004);
            s.write_all(&wire_frame(
                0xe009,
                0xf004,
                frame_corr(&info),
                &0x0002_0001u32.to_be_bytes(),
                &[],
            ))
            .unwrap();
            s.flush().unwrap();
        });
        let refused = call_tool(
            &mut stdin,
            &mut stdout,
            3,
            "host_signon_verify",
            json!({
                "system": "plain1",
                "selection": { "scope": "shared" },
                "ports": { "signon_port": signon_port },
                "credentials": creds
            }),
        );
        assert_eq!(refused["isError"], true);
        assert_eq!(
            refused["structuredContent"]["error"]["code"],
            "HOST_REJECTED"
        );
        assert!(
            !serde_json::to_string(&refused)
                .unwrap()
                .contains(SYNTHETIC_PASS)
        );
        peer.join().unwrap();
    }

    // 4. host_command over synthetic command server.
    {
        let (signon_port, sp) = spawn_signon_attrs(1);
        let svc = TcpListener::bind("127.0.0.1:0").unwrap();
        let svc_port = svc.local_addr().unwrap().port();
        let peer = thread::spawn(move || {
            let (mut s, _) = svc.accept().unwrap();
            serve_service_bootstrap(&mut s, 0xe008);
            let a = read_frame(&mut s);
            let mut tpl = vec![0u8; 16];
            tpl[2..6].copy_from_slice(&37u32.to_be_bytes());
            tpl[14..16].copy_from_slice(&11u16.to_be_bytes());
            s.write_all(&wire_frame(0xe008, 0x8001, frame_corr(&a), &tpl, &[]))
                .unwrap();
            let c = read_frame(&mut s);
            s.write_all(&wire_frame(0xe008, 0x8002, frame_corr(&c), &[0; 4], &[]))
                .unwrap();
            s.flush().unwrap();
            let _ = read_frame(&mut s);
        });
        let res = call_tool(
            &mut stdin,
            &mut stdout,
            4,
            "host_command",
            json!({
                "system": "plain1",
                "selection": { "scope": "shared" },
                "ports": { "signon_port": signon_port, "service_port": svc_port },
                "credentials": creds,
                "command": "DSPLIBL"
            }),
        );
        assert_eq!(res["isError"], false);
        assert_eq!(res["structuredContent"]["return_code"], 0);
        sp.join().unwrap();
        peer.join().unwrap();
    }

    // 5. host_sql_query over synthetic database server.
    {
        let (signon_port, sp) = spawn_signon_attrs(1);
        let svc = TcpListener::bind("127.0.0.1:0").unwrap();
        let svc_port = svc.local_addr().unwrap().port();
        let peer = thread::spawn(move || {
            let (mut s, _) = svc.accept().unwrap();
            serve_service_bootstrap(&mut s, 0xe004);
            let mut attrs = vec![0u8; 118];
            attrs[2..4].copy_from_slice(&5i16.to_be_bytes());
            attrs[6..8].copy_from_slice(&2i16.to_be_bytes());
            attrs[21..23].copy_from_slice(&37u16.to_be_bytes());
            attrs[52..62]
                .copy_from_slice(&[0xe5, 0xf7, 0xd9, 0xf5, 0xd4, 0xf0, 0xf0, 0xf0, 0xf0, 0xf5]);
            for _ in 0..2 {
                let r = read_frame(&mut s);
                s.write_all(&db_reply(frame_corr(&r), 0, 0, &[(0x3804, &attrs)]))
                    .unwrap();
            }
            let rpb = read_frame(&mut s);
            s.write_all(&db_reply(frame_corr(&rpb), 0, 0, &[])).unwrap();
            let prep = read_frame(&mut s);
            let mut meta = vec![0u8; 80];
            meta[4..8].copy_from_slice(&1i32.to_be_bytes());
            meta[12..16].copy_from_slice(&4i32.to_be_bytes());
            meta[18..20].copy_from_slice(&497u16.to_be_bytes());
            meta[20..24].copy_from_slice(&4i32.to_be_bytes());
            meta[30] = 0xf0;
            s.write_all(&db_reply(
                frame_corr(&prep),
                0,
                0,
                &[(0x380d, &[]), (0x380c, &meta)],
            ))
            .unwrap();
            let exec = read_frame(&mut s);
            let mut sqlca = [0u8; 136];
            sqlca[131..136].fill(0xf0);
            s.write_all(&db_reply(
                frame_corr(&exec),
                0,
                0,
                &[(0x3807, &sqlca), (0x380c, &meta)],
            ))
            .unwrap();
            let fetch = read_frame(&mut s);
            let mut end_sqlca = sqlca;
            end_sqlca[12..16].copy_from_slice(&100i32.to_be_bytes());
            let mut row = vec![0u8; 26];
            row[..4].copy_from_slice(&1i32.to_be_bytes());
            row[4..8].copy_from_slice(&1i32.to_be_bytes());
            row[8..10].copy_from_slice(&1i16.to_be_bytes());
            row[10..12].copy_from_slice(&2i16.to_be_bytes());
            row[16..20].copy_from_slice(&4i32.to_be_bytes());
            row[22..26].copy_from_slice(&42i32.to_be_bytes());
            s.write_all(&db_reply(
                frame_corr(&fetch),
                1,
                100,
                &[(0x3807, &end_sqlca), (0x380e, &row)],
            ))
            .unwrap();
            loop {
                let mut hdr = [0u8; 20];
                if s.read_exact(&mut hdr).is_err() {
                    break;
                }
                let len = u32::from_be_bytes(hdr[..4].try_into().unwrap()) as usize;
                let mut rest = vec![0u8; len - 20];
                if s.read_exact(&mut rest).is_err() {
                    break;
                }
                let corr = u32::from_be_bytes(hdr[12..16].try_into().unwrap());
                let id = u16::from_be_bytes(hdr[18..20].try_into().unwrap());
                if id == 0x7006 {
                    break;
                }
                let _ = s.write_all(&db_reply(corr, 0, 0, &[]));
            }
        });
        let res = call_tool(
            &mut stdin,
            &mut stdout,
            5,
            "host_sql_query",
            json!({
                "system": "plain1",
                "selection": { "scope": "shared" },
                "ports": { "signon_port": signon_port, "service_port": svc_port },
                "credentials": creds,
                "sql": "VALUES 42"
            }),
        );
        assert_eq!(res["isError"], false, "sql failed: {res:?}");
        assert_eq!(res["structuredContent"]["rows"], json!([[42]]));
        sp.join().unwrap();
        peer.join().unwrap();
    }

    // 6. host_list_objects over synthetic command server.
    {
        let (signon_port, sp) = spawn_signon_attrs(1);
        let svc = TcpListener::bind("127.0.0.1:0").unwrap();
        let svc_port = svc.local_addr().unwrap().port();
        let peer = thread::spawn(move || {
            let (mut s, _) = svc.accept().unwrap();
            serve_service_bootstrap(&mut s, 0xe008);
            let a = read_frame(&mut s);
            let mut tpl = vec![0u8; 16];
            tpl[2..6].copy_from_slice(&37u32.to_be_bytes());
            tpl[14..16].copy_from_slice(&11u16.to_be_bytes());
            s.write_all(&wire_frame(0xe008, 0x8001, frame_corr(&a), &tpl, &[]))
                .unwrap();
            let wrap = |payload: &[u8]| -> Vec<u8> {
                let used = payload.iter().rposition(|&b| b != 0).map_or(0, |i| i + 1);
                let mut buf = Vec::with_capacity(6 + used);
                buf.extend_from_slice(&(payload.len() as u32).to_be_bytes());
                buf.extend_from_slice(&12u16.to_be_bytes());
                buf.extend_from_slice(&payload[..used]);
                buf
            };
            let info = |first: i32, ret: i32| -> [u8; 80] {
                let mut o = [0u8; 80];
                o[..4].copy_from_slice(&1i32.to_be_bytes());
                o[4..8].copy_from_slice(&ret.to_be_bytes());
                o[8..12].copy_from_slice(&[0, 0xff, 0x55, 0xaa]);
                o[12..16].copy_from_slice(&36i32.to_be_bytes());
                o[16] = 0xc3;
                o[30] = 0xf2;
                o[32..36].copy_from_slice(&(ret * 36).to_be_bytes());
                o[36..40].copy_from_slice(&first.to_be_bytes());
                o
            };
            let api_ok = [0u8; 8];
            let open = read_frame(&mut s);
            let o0 = wrap(&info(0, 0));
            let o1 = wrap(&api_ok);
            s.write_all(&wire_frame(
                0xe008,
                0x8003,
                frame_corr(&open),
                &[0, 0, 0, 2],
                &[(0x1103, &o0), (0x1103, &o1)],
            ))
            .unwrap();
            let get = read_frame(&mut s);
            let mut row = ebcdic37_padded("QGYCLST", 10);
            row.extend_from_slice(&ebcdic37_padded("QSYS", 10));
            row.extend_from_slice(&ebcdic37_padded("*PGM", 10));
            row.extend_from_slice(&[0xf0, 0, 0, 0, 0, 0]);
            let p0 = wrap(&row);
            let p1 = wrap(&info(1, 1));
            let p2 = wrap(&api_ok);
            s.write_all(&wire_frame(
                0xe008,
                0x8003,
                frame_corr(&get),
                &[0, 0, 0, 3],
                &[(0x1103, &p0), (0x1103, &p1), (0x1103, &p2)],
            ))
            .unwrap();
            let close = read_frame(&mut s);
            let c0 = wrap(&api_ok);
            s.write_all(&wire_frame(
                0xe008,
                0x8003,
                frame_corr(&close),
                &[0, 0, 0, 1],
                &[(0x1103, &c0)],
            ))
            .unwrap();
            s.flush().unwrap();
            let _ = read_frame(&mut s);
        });
        let res = call_tool(
            &mut stdin,
            &mut stdout,
            6,
            "host_list_objects",
            json!({
                "system": "plain1",
                "selection": { "scope": "shared" },
                "ports": { "signon_port": signon_port, "service_port": svc_port },
                "credentials": creds,
                "library": "QSYS",
                "name": "QGYCLST",
                "object_type": "PGM",
                "page_size": 1
            }),
        );
        assert_eq!(res["isError"], false, "list_objects failed: {res:?}");
        assert_eq!(res["structuredContent"]["entries"][0]["name"], "QGYCLST");
        sp.join().unwrap();
        peer.join().unwrap();
    }

    // 7. host_ifs_list over synthetic file server.
    {
        let (signon_port, sp) = spawn_signon_attrs(1);
        let svc = TcpListener::bind("127.0.0.1:0").unwrap();
        let svc_port = svc.local_addr().unwrap().port();
        let peer = thread::spawn(move || {
            let (mut s, _) = svc.accept().unwrap();
            serve_service_bootstrap(&mut s, 0xe002);
            let a = read_frame(&mut s);
            let mut atpl = [0u8; 10];
            atpl[2..4].copy_from_slice(&16u16.to_be_bytes());
            atpl[6..10].copy_from_slice(&65536u32.to_be_bytes());
            s.write_all(&wire_frame(
                0xe002,
                0x8009,
                frame_corr(&a),
                &atpl,
                &[(10, &1200u16.to_be_bytes())],
            ))
            .unwrap();
            let l = read_frame(&mut s);
            let mut rtpl = vec![0u8; 93];
            rtpl[..2].copy_from_slice(&1u16.to_be_bytes());
            rtpl[34..36].copy_from_slice(&1u16.to_be_bytes());
            rtpl[57..61].copy_from_slice(&[1, 2, 3, 4]);
            rtpl[61..69].copy_from_slice(&7i64.to_be_bytes());
            let name_u16: Vec<u8> = "doc.txt"
                .encode_utf16()
                .flat_map(u16::to_be_bytes)
                .collect();
            s.write_all(&wire_frame(
                0xe002,
                0x8005,
                frame_corr(&l),
                &rtpl,
                &[(2, &name_u16)],
            ))
            .unwrap();
            s.write_all(&wire_frame(
                0xe002,
                0x8001,
                frame_corr(&l),
                &[0, 0, 0, 18],
                &[],
            ))
            .unwrap();
            s.flush().unwrap();
        });
        let res = call_tool(
            &mut stdin,
            &mut stdout,
            7,
            "host_ifs_list",
            json!({
                "system": "plain1",
                "selection": { "scope": "shared" },
                "ports": { "signon_port": signon_port, "service_port": svc_port },
                "credentials": creds,
                "path": "/home/admin"
            }),
        );
        assert_eq!(res["isError"], false, "ifs_list failed: {res:?}");
        assert_eq!(res["structuredContent"]["entries"][0]["name"], "doc.txt");
        sp.join().unwrap();
        peer.join().unwrap();
    }

    // 8. host_ifs_read over synthetic file server.
    {
        let (signon_port, sp) = spawn_signon_attrs(1);
        let svc = TcpListener::bind("127.0.0.1:0").unwrap();
        let svc_port = svc.local_addr().unwrap().port();
        let peer = thread::spawn(move || {
            let (mut s, _) = svc.accept().unwrap();
            serve_service_bootstrap(&mut s, 0xe002);
            let a = read_frame(&mut s);
            let mut atpl = [0u8; 10];
            atpl[2..4].copy_from_slice(&16u16.to_be_bytes());
            atpl[6..10].copy_from_slice(&65536u32.to_be_bytes());
            s.write_all(&wire_frame(
                0xe002,
                0x8009,
                frame_corr(&a),
                &atpl,
                &[(10, &1200u16.to_be_bytes())],
            ))
            .unwrap();
            let open = read_frame(&mut s);
            let mut otpl = vec![0u8; 77];
            otpl[2..6].copy_from_slice(&[1, 2, 3, 4]);
            otpl[69..77].copy_from_slice(&3u64.to_be_bytes());
            s.write_all(&wire_frame(0xe002, 0x8002, frame_corr(&open), &otpl, &[]))
                .unwrap();
            let r1 = read_frame(&mut s);
            s.write_all(&wire_frame(
                0xe002,
                0x8003,
                frame_corr(&r1),
                &[0, 0, 0, 0],
                &[(5, b"abc")],
            ))
            .unwrap();
            let r2 = read_frame(&mut s);
            s.write_all(&wire_frame(
                0xe002,
                0x8001,
                frame_corr(&r2),
                &[0, 0, 0, 22],
                &[],
            ))
            .unwrap();
            let close = read_frame(&mut s);
            s.write_all(&wire_frame(
                0xe002,
                0x8004,
                frame_corr(&close),
                &[0; 8],
                &[],
            ))
            .unwrap();
            s.flush().unwrap();
        });
        let res = call_tool(
            &mut stdin,
            &mut stdout,
            8,
            "host_ifs_read",
            json!({
                "system": "plain1",
                "selection": { "scope": "shared" },
                "ports": { "signon_port": signon_port, "service_port": svc_port },
                "credentials": creds,
                "path": "/home/admin/doc.txt",
                "mode": "bytes"
            }),
        );
        assert_eq!(res["isError"], false, "ifs_read failed: {res:?}");
        assert_eq!(res["structuredContent"]["bytes_base64"], "YWJj");
        sp.join().unwrap();
        peer.join().unwrap();
    }

    drop(stdin);
    let mut stderr = String::new();
    child
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut stderr)
        .unwrap();
    let status = wait_for_exit(&mut child, Duration::from_secs(5));
    assert!(status.success());
    assert!(!stderr.contains(SYNTHETIC_PASS));

    // 9. Valid --host-ca-der with untrusted CA rejects TLS handshake without plaintext fallback.
    {
        let ca_dir = tempfile::tempdir().unwrap();
        let other_ca_path = ca_dir.path().join("other-ca.der");
        fs::write(&other_ca_path, OTHER_CA_DER).unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let tls_port = listener.local_addr().unwrap().port();
        let cfg = tls_server_config(SERVER_CERT_DER, SERVER_KEY_DER);
        let peer = thread::spawn(move || {
            let (mut tcp, _) = listener.accept().unwrap();
            let mut conn = rustls::ServerConnection::new(cfg).unwrap();
            assert!(conn.complete_io(&mut tcp).is_err());
        });

        let mut tls_child = spawn_mcp_stdio(Some(&state), Some(&other_ca_path));
        let mut tls_stdin = tls_child.stdin.take().unwrap();
        let mut tls_stdout = BufReader::new(tls_child.stdout.take().unwrap());
        let untrusted = call_tool(
            &mut tls_stdin,
            &mut tls_stdout,
            9,
            "host_attributes",
            json!({
                "system": "tls1",
                "selection": { "scope": "shared" },
                "ports": { "signon_port": tls_port }
            }),
        );
        assert_eq!(untrusted["isError"], true);
        assert_eq!(
            untrusted["structuredContent"]["error"]["kind"], "tls",
            "expected TLS rejection: {untrusted:?}"
        );
        drop(tls_stdin);
        let status = wait_for_exit(&mut tls_child, Duration::from_secs(5));
        assert!(status.success());
        peer.join().unwrap();
    }
}

// ---------------------------------------------------------------------------
// Test 5: Clean shutdown on stdin EOF, SIGTERM, and stdout BrokenPipe
// ---------------------------------------------------------------------------

#[test]
fn mcp_stdio_shutdown_on_eof_sigterm_and_broken_pipe_releases_resources() {
    #[derive(Clone, Copy)]
    enum Mode {
        Eof,
        Sigterm,
        BrokenPipe,
    }

    for mode in [Mode::Eof, Mode::Sigterm, Mode::BrokenPipe] {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let tn_port = listener.local_addr().unwrap().port();
        let (ready_tx, ready_rx) = mpsc::channel::<()>();
        let (closed_tx, closed_rx) = mpsc::channel::<()>();
        let peer = thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            tn5250_negotiate(&mut s);
            tn5250_send_record(&mut s, &[4, 0x11, 0, 8, 0x11, 1, 1, 0xc1]);
            let _ = ready_tx.send(());
            // Block until client closes socket on shutdown.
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
        seed_configuration(
            &state,
            vec![make_system(
                "sys1",
                "127.0.0.1",
                tn_port,
                Security::Plaintext,
            )],
            vec![make_tn5250_session("term1", "sys1")],
        );

        let mut child = spawn_mcp_stdio(Some(&state), None);
        let mut stdin = child.stdin.take().unwrap();
        let mut stdout = BufReader::new(child.stdout.take().unwrap());

        let connected = call_tool(
            &mut stdin,
            &mut stdout,
            1,
            "terminal_connect",
            json!({ "session": "term1" }),
        );
        assert_eq!(connected["isError"], false, "connect failed: {connected:?}");
        ready_rx
            .recv_timeout(Duration::from_secs(3))
            .expect("TN5250 peer negotiation did not complete");

        match mode {
            Mode::Eof => {
                drop(stdin);
            }
            Mode::Sigterm => {
                // Keep stdin open to prove SIGTERM interrupts without waiting for stdin EOF.
                let kill = Command::new("/bin/kill")
                    .args(["-TERM", &child.id().to_string()])
                    .status()
                    .unwrap();
                assert!(kill.success());
            }
            Mode::BrokenPipe => {
                // Close stdout reader first, then send a ping so writing reply hits BrokenPipe.
                drop(stdout);
                send_json(
                    &mut stdin,
                    &json!({ "jsonrpc": "2.0", "id": 2, "method": "ping" }),
                );
            }
        }

        let status = wait_for_exit(&mut child, Duration::from_secs(5));
        assert!(status.success(), "expected clean exit 0");
        let mut stderr = String::new();
        child
            .stderr
            .take()
            .unwrap()
            .read_to_string(&mut stderr)
            .unwrap();
        assert!(
            stderr.is_empty(),
            "expected empty stderr on clean exit, got: {stderr:?}"
        );
        closed_rx
            .recv_timeout(Duration::from_secs(3))
            .expect("peer TN5250 socket must close on shutdown");
        peer.join().unwrap();

        // settings.lock must be released immediately after exit.
        let reopened = SettingsStore::open(&state, Authentication::Local, None);
        assert!(
            reopened.is_ok(),
            "settings.lock was not released after shutdown: {:?}",
            reopened.err()
        );
    }
}
