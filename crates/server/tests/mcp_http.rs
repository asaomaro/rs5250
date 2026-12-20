//! End-to-end loopback HTTP integration tests for `POST /api/mcp` (T13.mcp-http).
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    io::{Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};
use tempfile::TempDir;
use ts5250_server::{
    RunningServer, ServerOptions,
    settings::{Authentication, Identifier, initialize_accounts},
};

const SYNTHETIC_PASS: &str = "SYNTHETIC_MCP_SECRET_77";

fn dist() -> TempDir {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("index.html"), "<!doctype html><main/>").unwrap();
    root
}

fn state_dir() -> (TempDir, std::path::PathBuf) {
    let root = tempfile::tempdir().unwrap();
    let state = root.path().join("state");
    (root, state)
}

fn address(server: &RunningServer) -> SocketAddr {
    server
        .url()
        .strip_prefix("http://")
        .unwrap()
        .trim_end_matches('/')
        .parse()
        .unwrap()
}

struct Reply {
    status: u16,
    headers: BTreeMap<String, String>,
    body: Vec<u8>,
}

impl Reply {
    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or_else(|e| {
            panic!(
                "invalid JSON (status {}): {e}: {:?}",
                self.status,
                String::from_utf8_lossy(&self.body)
            )
        })
    }
}

fn http_request(
    addr: SocketAddr,
    origin: Option<&str>,
    method: &str,
    path: &str,
    extra_headers: &[(&str, &str)],
    body: &[u8],
) -> Reply {
    let mut socket = TcpStream::connect_timeout(&addr, Duration::from_secs(3)).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    write!(
        socket,
        "{method} {path} HTTP/1.0\r\nHost: {addr}\r\nConnection: close\r\n"
    )
    .unwrap();
    if let Some(origin) = origin {
        write!(socket, "Origin: {origin}\r\n").unwrap();
    }
    for (name, value) in extra_headers {
        write!(socket, "{name}: {value}\r\n").unwrap();
    }
    write!(socket, "Content-Length: {}\r\n\r\n", body.len()).unwrap();
    socket.write_all(body).unwrap();
    let mut bytes = Vec::new();
    socket.read_to_end(&mut bytes).unwrap();
    let split = bytes.windows(4).position(|v| v == b"\r\n\r\n").unwrap();
    let header = std::str::from_utf8(&bytes[..split]).unwrap();
    let mut lines = header.split("\r\n");
    let status = lines
        .next()
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    let headers = lines
        .filter_map(|line| {
            let (name, value) = line.split_once(':')?;
            Some((name.to_ascii_lowercase(), value.trim().to_owned()))
        })
        .collect();
    Reply {
        status,
        headers,
        body: bytes[split + 4..].to_vec(),
    }
}

fn login(server: &RunningServer, user: &str, password: &str) -> String {
    let origin = server.url().trim_end_matches('/');
    let body = serde_json::to_vec(&json!({ "id": user, "password": password })).unwrap();
    let reply = http_request(
        address(server),
        Some(origin),
        "POST",
        "/api/access/sessions",
        &[("Content-Type", "application/json")],
        &body,
    );
    assert_eq!(reply.status, 201);
    reply
        .headers
        .get("set-cookie")
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned()
}

fn issue_bearer(server: &RunningServer, admin_cookie: &str, user_id: &str) -> String {
    let origin = server.url().trim_end_matches('/');
    let reply = http_request(
        address(server),
        Some(origin),
        "POST",
        &format!("/api/accounts/{user_id}/bearer"),
        &[("Cookie", admin_cookie)],
        &[],
    );
    assert_eq!(reply.status, 200, "issue_bearer failed: {:?}", reply.json());
    reply.json()["bearer"].as_str().unwrap().to_owned()
}

fn mcp_bearer(server: &RunningServer, token: &str, body: &Value) -> Reply {
    let payload = serde_json::to_vec(body).unwrap();
    let auth = format!("Bearer {token}");
    http_request(
        address(server),
        None,
        "POST",
        "/api/mcp",
        &[
            ("Content-Type", "application/json"),
            ("Authorization", &auth),
        ],
        &payload,
    )
}

fn mcp_call_tool(server: &RunningServer, token: &str, id: i64, name: &str, args: Value) -> Value {
    let reply = mcp_bearer(
        server,
        token,
        &json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "tools/call",
            "params": { "name": name, "arguments": args }
        }),
    );
    assert_eq!(reply.status, 200, "mcp_call_tool HTTP {}", reply.status);
    let body = reply.json();
    assert!(
        body.get("error").is_none(),
        "unexpected rpc error: {body:?}"
    );
    body["result"].clone()
}

fn save_config(server: &RunningServer, scope: &str, cookie: &str, systems: Value, sessions: Value) {
    let origin = server.url().trim_end_matches('/');
    let path = format!("/api/settings?scope={scope}");
    let get = http_request(
        address(server),
        Some(origin),
        "GET",
        &path,
        &[("Cookie", cookie)],
        &[],
    );
    assert_eq!(get.status, 200);
    let version = get.json()["version"].as_str().unwrap().to_owned();
    let payload = serde_json::to_vec(&json!({
        "version": version,
        "configuration": { "systems": systems, "sessions": sessions }
    }))
    .unwrap();
    let put = http_request(
        address(server),
        Some(origin),
        "PUT",
        &path,
        &[("Cookie", cookie), ("Content-Type", "application/json")],
        &payload,
    );
    assert_eq!(put.status, 200, "save_config failed: {:?}", put.json());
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
    let _ = tn5250_read_record(stream);
}

fn wire_frame(
    server: u16,
    id: u16,
    corr: u32,
    template: &[u8],
    params: &[(u16, &[u8])],
) -> Vec<u8> {
    let mut raw = vec![0; 20];
    raw[6..8].copy_from_slice(&server.to_be_bytes());
    raw[12..16].copy_from_slice(&corr.to_be_bytes());
    raw[16..18].copy_from_slice(&(template.len() as u16).to_be_bytes());
    raw[18..20].copy_from_slice(&id.to_be_bytes());
    raw.extend_from_slice(template);
    for (cp, data) in params {
        raw.extend_from_slice(&((data.len() + 6) as u32).to_be_bytes());
        raw.extend_from_slice(&cp.to_be_bytes());
        raw.extend_from_slice(data);
    }
    let n = raw.len() as u32;
    raw[..4].copy_from_slice(&n.to_be_bytes());
    raw
}

fn read_frame(stream: &mut TcpStream) -> Vec<u8> {
    let mut header = [0u8; 20];
    stream.read_exact(&mut header).unwrap();
    let len = u32::from_be_bytes(header[..4].try_into().unwrap()) as usize;
    let mut raw = header.to_vec();
    raw.resize(len, 0);
    stream.read_exact(&mut raw[20..]).unwrap();
    raw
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
// Test 1: Auth, boundary, method, size, JSON-RPC errors, lifecycle
// ---------------------------------------------------------------------------

#[test]
fn mcp_http_auth_boundary_and_jsonrpc_errors() {
    let web = dist();
    let (_s, state) = state_dir();
    initialize_accounts(
        &state,
        Identifier::new("admin").unwrap(),
        b"AdminPass-12345678".as_slice(),
    )
    .unwrap();
    let mut server = RunningServer::start_with_access(
        &ServerOptions {
            web_root: web.path().to_owned(),
            port: 0,
            state_dir: Some(state),
        },
        Authentication::Authenticated,
        None,
        &AtomicBool::new(false),
    )
    .unwrap();

    let origin = server.url().trim_end_matches('/').to_owned();
    let ping_bytes = br#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;

    // Unauthenticated POST without Origin -> 403 InvalidBoundary
    let r = http_request(
        address(&server),
        None,
        "POST",
        "/api/mcp",
        &[("Content-Type", "application/json")],
        ping_bytes,
    );
    assert_eq!(r.status, 403);
    assert_eq!(
        r.headers.get("cache-control").map(String::as_str),
        Some("no-store")
    );
    assert_eq!(
        r.headers.get("x-content-type-options").map(String::as_str),
        Some("nosniff")
    );

    // Unauthenticated POST with matching Origin -> 401
    let r = http_request(
        address(&server),
        Some(&origin),
        "POST",
        "/api/mcp",
        &[("Content-Type", "application/json")],
        ping_bytes,
    );
    assert_eq!(r.status, 401);

    // Malformed Authorization header -> 400
    let r = http_request(
        address(&server),
        None,
        "POST",
        "/api/mcp",
        &[
            ("Content-Type", "application/json"),
            ("Authorization", "Basic abc"),
        ],
        ping_bytes,
    );
    assert_eq!(r.status, 400);

    // Invalid Bearer token -> 401
    let r = http_request(
        address(&server),
        None,
        "POST",
        "/api/mcp",
        &[
            ("Content-Type", "application/json"),
            (
                "Authorization",
                "Bearer 0000000000000000000000000000000000000000000000000000000000000000",
            ),
        ],
        ping_bytes,
    );
    assert_eq!(r.status, 401);

    let admin_cookie = login(&server, "admin", "AdminPass-12345678");
    let token = issue_bearer(&server, &admin_cookie, "admin");
    let auth = format!("Bearer {token}");

    // GET /api/mcp with valid Bearer -> 405
    let r = http_request(
        address(&server),
        None,
        "GET",
        "/api/mcp",
        &[("Authorization", &auth)],
        &[],
    );
    assert_eq!(r.status, 405);

    // Non-JSON Content-Type -> 400
    let r = http_request(
        address(&server),
        None,
        "POST",
        "/api/mcp",
        &[("Content-Type", "text/plain"), ("Authorization", &auth)],
        ping_bytes,
    );
    assert_eq!(r.status, 400);

    // Oversized body (> 64 KiB) -> 413
    let huge = vec![b' '; 70 * 1024];
    let r = http_request(
        address(&server),
        None,
        "POST",
        "/api/mcp",
        &[
            ("Content-Type", "application/json"),
            ("Authorization", &auth),
        ],
        &huge,
    );
    assert_eq!(r.status, 413);

    // Malformed JSON -> HTTP 200, JSON-RPC -32700
    let r = http_request(
        address(&server),
        None,
        "POST",
        "/api/mcp",
        &[
            ("Content-Type", "application/json"),
            ("Authorization", &auth),
        ],
        b"{broken",
    );
    assert_eq!(r.status, 200);
    assert_eq!(r.json()["error"]["code"], -32700);

    // Batch array -> -32600
    let r = mcp_bearer(
        &server,
        &token,
        &json!([{ "jsonrpc": "2.0", "id": 1, "method": "ping" }]),
    );
    assert_eq!(r.status, 200);
    assert_eq!(r.json()["error"]["code"], -32600);

    // Explicit `"id": null` -> -32600 (never silently treated as notification)
    let r = mcp_bearer(
        &server,
        &token,
        &json!({ "jsonrpc": "2.0", "id": null, "method": "ping" }),
    );
    assert_eq!(r.status, 200);
    assert_eq!(r.json()["error"]["code"], -32600);

    // `notifications/initialized` with `id` -> -32600
    let r = mcp_bearer(
        &server,
        &token,
        &json!({ "jsonrpc": "2.0", "id": 2, "method": "notifications/initialized" }),
    );
    assert_eq!(r.status, 200);
    assert_eq!(r.json()["error"]["code"], -32600);

    // Unknown method -> -32601
    let r = mcp_bearer(
        &server,
        &token,
        &json!({ "jsonrpc": "2.0", "id": 3, "method": "unknown/method" }),
    );
    assert_eq!(r.status, 200);
    assert_eq!(r.json()["error"]["code"], -32601);

    // Unknown tool & non-object arguments -> -32602
    let r = mcp_bearer(
        &server,
        &token,
        &json!({ "jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": { "name": "no_such_tool" } }),
    );
    assert_eq!(r.status, 200);
    assert_eq!(r.json()["error"]["code"], -32602);

    let r = mcp_bearer(
        &server,
        &token,
        &json!({ "jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": { "name": "terminal_list", "arguments": [1, 2] } }),
    );
    assert_eq!(r.status, 200);
    assert_eq!(r.json()["error"]["code"], -32602);

    // MCP lifecycle: initialize, notifications/initialized (202 empty), ping, tools/list (13 tools)
    let init = mcp_bearer(
        &server,
        &token,
        &json!({ "jsonrpc": "2.0", "id": "init-1", "method": "initialize", "params": {} }),
    );
    assert_eq!(init.status, 200);
    assert_eq!(init.json()["id"], "init-1");
    assert_eq!(init.json()["result"]["protocolVersion"], "2025-03-26");
    assert!(init.json()["result"]["capabilities"]["tools"].is_object());

    let notif = mcp_bearer(
        &server,
        &token,
        &json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
    );
    assert_eq!(notif.status, 202);
    assert!(notif.body.is_empty());

    let ping = mcp_bearer(
        &server,
        &token,
        &json!({ "jsonrpc": "2.0", "id": 6, "method": "ping" }),
    );
    assert_eq!(ping.status, 200);
    assert_eq!(ping.json()["result"], json!({}));

    let tools = mcp_bearer(
        &server,
        &token,
        &json!({ "jsonrpc": "2.0", "id": 7, "method": "tools/list" }),
    );
    assert_eq!(tools.status, 200);
    assert_eq!(
        tools.json()["result"]["tools"].as_array().unwrap().len(),
        45
    );

    server.shutdown();

    // Local mode: Bearer rejected (401); POST requires matching Origin (403 without, 200 with)
    let (_sl, state_local) = state_dir();
    let mut local = RunningServer::start(&ServerOptions {
        web_root: web.path().to_owned(),
        port: 0,
        state_dir: Some(state_local),
    })
    .unwrap();
    let local_origin = local.url().trim_end_matches('/').to_owned();
    let r = http_request(
        address(&local),
        Some(&local_origin),
        "POST",
        "/api/mcp",
        &[
            ("Content-Type", "application/json"),
            ("Authorization", &auth),
        ],
        ping_bytes,
    );
    assert_eq!(r.status, 401);

    let r = http_request(
        address(&local),
        None,
        "POST",
        "/api/mcp",
        &[("Content-Type", "application/json")],
        ping_bytes,
    );
    assert_eq!(r.status, 403);

    let r = http_request(
        address(&local),
        Some(&local_origin),
        "POST",
        "/api/mcp",
        &[("Content-Type", "application/json")],
        ping_bytes,
    );
    assert_eq!(r.status, 200);
    assert_eq!(r.json()["result"], json!({}));
    local.shutdown();
}

// ---------------------------------------------------------------------------
// Test 2: Full terminal flow + hidden-field masking + cross-user isolation
// ---------------------------------------------------------------------------

#[test]
fn mcp_http_terminal_end_to_end_with_hidden_field_masking_and_isolation() {
    let web = dist();
    let (_s, state) = state_dir();
    initialize_accounts(
        &state,
        Identifier::new("admin").unwrap(),
        b"AdminPass-12345678".as_slice(),
    )
    .unwrap();
    let mut server = RunningServer::start_with_access(
        &ServerOptions {
            web_root: web.path().to_owned(),
            port: 0,
            state_dir: Some(state),
        },
        Authentication::Authenticated,
        None,
        &AtomicBool::new(false),
    )
    .unwrap();

    let admin_cookie = login(&server, "admin", "AdminPass-12345678");
    let origin = server.url().trim_end_matches('/').to_owned();
    for (id, pass) in [("alice", "AlicePass-12345678"), ("bob", "BobPass-12345678")] {
        let r = http_request(
            address(&server),
            Some(&origin),
            "POST",
            "/api/accounts",
            &[
                ("Cookie", &admin_cookie),
                ("Content-Type", "application/json"),
            ],
            serde_json::to_vec(&json!({ "id": id, "password": pass, "role": "user" }))
                .unwrap()
                .as_slice(),
        );
        assert_eq!(r.status, 200);
    }
    let alice_cookie = login(&server, "alice", "AlicePass-12345678");
    let alice_token = issue_bearer(&server, &admin_cookie, "alice");
    let bob_token = issue_bearer(&server, &admin_cookie, "bob");

    // Start synthetic TN5250 host
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let host_port = listener.local_addr().unwrap().port();
    let (aid_tx, aid_rx) = mpsc::channel();
    let host = thread::spawn(move || {
        let (mut peer, _) = listener.accept().unwrap();
        peer.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        tn5250_negotiate(&mut peer);
        // Send Write-To-Display with 'A' at (1,1), input field at (4,9), hidden field (0x27) "SECRET" at (6,9)
        tn5250_send_record(
            &mut peer,
            &[
                4, 0x11, 0, 8, 0x11, 1, 1, 0xc1, 0x11, 4, 9, 0x1d, 0x48, 0, 0x20, 0, 6, 0x11, 6, 9,
                0x1d, 0x48, 0, 0x27, 0, 6, 0xe2, 0xc5, 0xc3, 0xd9, 0xc5, 0xe3, 0x13, 4, 10,
            ],
        );
        // Put session into Read MDT Fields so Enter AID transmits to host
        tn5250_send_record(&mut peer, &[4, 0x52, 0, 0]);
        let inbound = tn5250_read_record(&mut peer);
        aid_tx.send(inbound).unwrap();
        // Wait for disconnect
        let mut b = [0u8; 1];
        let _ = peer.read(&mut b);
    });

    save_config(
        &server,
        "personal",
        &alice_cookie,
        json!([{
            "id": "ibmi",
            "label": "IBM i",
            "endpoint": { "host": "127.0.0.1", "port": host_port, "security": "plaintext" }
        }]),
        json!([{
            "id": "disp1",
            "label": "Display 1",
            "system": "ibmi",
            "kind": "display",
            "ccsid": 37
        }]),
    );

    // 1. settings_list_configuration
    let cfg = mcp_call_tool(
        &server,
        &alice_token,
        1,
        "settings_list_configuration",
        json!({}),
    );
    assert_eq!(cfg["isError"], false);
    assert_eq!(
        cfg["structuredContent"]["configuration"]["sessions"][0]["id"],
        "disp1"
    );

    // 2. terminal_connect
    let conn = mcp_call_tool(
        &server,
        &alice_token,
        2,
        "terminal_connect",
        json!({ "session": "disp1" }),
    );
    assert_eq!(conn["isError"], false);
    let handle = conn["structuredContent"]["handle"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(handle.len(), 32);

    // 3. terminal_list (alice sees it; bob does not)
    let list_a = mcp_call_tool(&server, &alice_token, 3, "terminal_list", json!({}));
    assert_eq!(list_a["isError"], false);
    assert_eq!(list_a["structuredContent"].as_array().unwrap().len(), 1);

    let list_b = mcp_call_tool(&server, &bob_token, 4, "terminal_list", json!({}));
    assert_eq!(list_b["isError"], false);
    assert!(list_b["structuredContent"].as_array().unwrap().is_empty());

    // 4. terminal_snapshot (wait until screen arrives; hidden field "SECRET" must NEVER appear)
    let mut snap = Value::Null;
    let mut last = Value::Null;
    for _ in 0..40 {
        let res = mcp_call_tool(
            &server,
            &alice_token,
            5,
            "terminal_snapshot",
            json!({ "handle": handle }),
        );
        last = res.clone();
        if res["isError"] == false
            && res["structuredContent"]["view"]["cursor"] == 249
            && res["structuredContent"]["view"]["locked"] == false
        {
            snap = res["structuredContent"].clone();
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    assert!(
        snap != Value::Null,
        "snapshot never reached cursor 249; last={last:?}"
    );
    let snap_text = serde_json::to_string(&snap).unwrap();
    assert!(snap_text.contains('A'));
    assert!(
        !snap_text.contains("SECRET"),
        "hidden field leaked: {snap_text}"
    );
    let version = snap["view"]["version"].as_str().unwrap().to_owned();

    // bob cannot access alice's terminal handle
    let bob_snap = mcp_call_tool(
        &server,
        &bob_token,
        6,
        "terminal_snapshot",
        json!({ "handle": handle }),
    );
    assert_eq!(bob_snap["isError"], true);

    // 5. terminal_input (text "XY" + Enter AID)
    let txt = mcp_call_tool(
        &server,
        &alice_token,
        7,
        "terminal_input",
        json!({
            "handle": handle,
            "version": version,
            "action": { "type": "text", "text": "XY" }
        }),
    );
    assert_eq!(txt["isError"], false, "terminal_input text failed: {txt:?}");
    assert_eq!(txt["structuredContent"]["applied"], 2);
    let next_version = txt["structuredContent"]["next"]["view"]["version"]
        .as_str()
        .unwrap()
        .to_owned();

    let inp = mcp_call_tool(
        &server,
        &alice_token,
        8,
        "terminal_input",
        json!({
            "handle": handle,
            "version": next_version,
            "action": { "type": "aid", "key": "Enter" }
        }),
    );
    assert_eq!(inp["isError"], false, "terminal_input aid failed: {inp:?}");
    let inbound = aid_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    assert!(
        inbound.contains(&0xf1),
        "expected Enter AID 0xF1 in inbound record"
    );

    // 6. terminal_disconnect -> {"state":"closed"}
    let disc = mcp_call_tool(
        &server,
        &alice_token,
        9,
        "terminal_disconnect",
        json!({ "handle": handle }),
    );
    assert_eq!(disc["isError"], false);
    assert_eq!(disc["structuredContent"]["state"], "closed");

    host.join().unwrap();
    server.shutdown();
}

// ---------------------------------------------------------------------------
// Test 3: All 7 host tools + scope isolation + TLS fail-closed + secrecy
// ---------------------------------------------------------------------------

#[test]
fn mcp_http_host_tools_scope_tls_and_secrecy() {
    let web = dist();
    let (_s, state) = state_dir();
    initialize_accounts(
        &state,
        Identifier::new("admin").unwrap(),
        b"AdminPass-12345678".as_slice(),
    )
    .unwrap();
    let mut server = RunningServer::start_with_access(
        &ServerOptions {
            web_root: web.path().to_owned(),
            port: 0,
            state_dir: Some(state),
        },
        Authentication::Authenticated,
        None,
        &AtomicBool::new(false),
    )
    .unwrap();

    let admin_cookie = login(&server, "admin", "AdminPass-12345678");
    let origin = server.url().trim_end_matches('/').to_owned();
    let r = http_request(
        address(&server),
        Some(&origin),
        "POST",
        "/api/accounts",
        &[
            ("Cookie", &admin_cookie),
            ("Content-Type", "application/json"),
        ],
        serde_json::to_vec(
            &json!({ "id": "alice", "password": "AlicePass-12345678", "role": "user" }),
        )
        .unwrap()
        .as_slice(),
    );
    assert_eq!(r.status, 200);

    let admin_token = issue_bearer(&server, &admin_cookie, "admin");
    let alice_token = issue_bearer(&server, &admin_cookie, "alice");

    save_config(
        &server,
        "shared",
        &admin_cookie,
        json!([
            {
                "id": "s1",
                "label": "Plain",
                "endpoint": { "host": "127.0.0.1", "port": 23, "security": "plaintext" }
            },
            {
                "id": "tls1",
                "label": "TLS",
                "endpoint": { "host": "127.0.0.1", "port": 992, "security": "tls" }
            }
        ]),
        json!([]),
    );

    // Scope isolation: alice cannot access shared scope
    let denied = mcp_call_tool(
        &server,
        &alice_token,
        1,
        "host_attributes",
        json!({ "system": "s1", "selection": { "scope": "shared" } }),
    );
    assert_eq!(denied["isError"], true);
    assert_eq!(denied["structuredContent"]["code"], "FORBIDDEN");

    // TLS fail-closed without HostTrust -> isError: true, CONFLICT
    let tls_err = mcp_call_tool(
        &server,
        &admin_token,
        2,
        "host_attributes",
        json!({ "system": "tls1", "selection": { "scope": "shared" } }),
    );
    assert_eq!(tls_err["isError"], true);
    assert_eq!(tls_err["structuredContent"]["code"], "CONFLICT");

    let creds = json!({ "user": "USER", "password": "PWD" });

    // 1. host_attributes
    {
        let (signon_port, peer) = spawn_signon_attrs(1);
        let res = mcp_call_tool(
            &server,
            &admin_token,
            10,
            "host_attributes",
            json!({
                "system": "s1",
                "selection": { "scope": "shared" },
                "ports": { "signon_port": signon_port }
            }),
        );
        assert_eq!(res["isError"], false);
        assert_eq!(res["structuredContent"]["server_version"], 0x0007_0501);
        peer.join().unwrap();
    }

    // 2. host_signon_verify (success + refusal secrecy check)
    {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let signon_port = listener.local_addr().unwrap().port();
        let peer = thread::spawn(move || {
            for rc in [0u32, 0x0002_0001u32] {
                let (mut s, _) = listener.accept().unwrap();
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
                let sreq = read_frame(&mut s);
                s.write_all(&wire_frame(
                    0xe009,
                    0xf004,
                    frame_corr(&sreq),
                    &rc.to_be_bytes(),
                    &[(0x1114, &37u32.to_be_bytes())],
                ))
                .unwrap();
                s.flush().unwrap();
                if rc == 0 {
                    let _ = read_frame(&mut s);
                }
            }
        });
        let ok = mcp_call_tool(
            &server,
            &admin_token,
            11,
            "host_signon_verify",
            json!({
                "system": "s1",
                "selection": { "scope": "shared" },
                "ports": { "signon_port": signon_port },
                "credentials": creds
            }),
        );
        assert_eq!(ok["isError"], false);
        assert_eq!(ok["structuredContent"]["authenticated"], true);

        let refused = mcp_call_tool(
            &server,
            &admin_token,
            12,
            "host_signon_verify",
            json!({
                "system": "s1",
                "selection": { "scope": "shared" },
                "ports": { "signon_port": signon_port },
                "credentials": { "user": "USER", "password": SYNTHETIC_PASS }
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

    // 3. host_command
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
        let res = mcp_call_tool(
            &server,
            &admin_token,
            13,
            "host_command",
            json!({
                "system": "s1",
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

    // 4. host_list_objects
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
        let res = mcp_call_tool(
            &server,
            &admin_token,
            14,
            "host_list_objects",
            json!({
                "system": "s1",
                "selection": { "scope": "shared" },
                "ports": { "signon_port": signon_port, "service_port": svc_port },
                "credentials": creds,
                "library": "QSYS",
                "name": "QGYCLST",
                "object_type": "PGM",
                "page_size": 1
            }),
        );
        assert_eq!(res["isError"], false);
        assert_eq!(res["structuredContent"]["entries"][0]["name"], "QGYCLST");
        sp.join().unwrap();
        peer.join().unwrap();
    }

    // 5. host_sql_query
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
            attrs[52..62].copy_from_slice(&ebcdic37_padded("V7R5M00005", 10));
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
            row[22..26].copy_from_slice(&99i32.to_be_bytes());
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
        let res = mcp_call_tool(
            &server,
            &admin_token,
            15,
            "host_sql_query",
            json!({
                "system": "s1",
                "selection": { "scope": "shared" },
                "ports": { "signon_port": signon_port, "service_port": svc_port },
                "credentials": creds,
                "sql": "VALUES 99"
            }),
        );
        assert_eq!(res["isError"], false);
        assert_eq!(res["structuredContent"]["rows"], json!([[99]]));
        sp.join().unwrap();
        peer.join().unwrap();
    }

    // 6. host_ifs_list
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
        let res = mcp_call_tool(
            &server,
            &admin_token,
            16,
            "host_ifs_list",
            json!({
                "system": "s1",
                "selection": { "scope": "shared" },
                "ports": { "signon_port": signon_port, "service_port": svc_port },
                "credentials": creds,
                "path": "/home/admin"
            }),
        );
        assert_eq!(res["isError"], false);
        assert_eq!(res["structuredContent"]["entries"][0]["name"], "doc.txt");
        sp.join().unwrap();
        peer.join().unwrap();
    }

    // 7. host_ifs_read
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
        let res = mcp_call_tool(
            &server,
            &admin_token,
            17,
            "host_ifs_read",
            json!({
                "system": "s1",
                "selection": { "scope": "shared" },
                "ports": { "signon_port": signon_port, "service_port": svc_port },
                "credentials": creds,
                "path": "/home/admin/doc.txt",
                "mode": "bytes"
            }),
        );
        assert_eq!(res["isError"], false);
        assert_eq!(res["structuredContent"]["bytes_base64"], "YWJj");
        sp.join().unwrap();
        peer.join().unwrap();
    }

    server.shutdown();
}

// ---------------------------------------------------------------------------
// Test 4: Bearer revocation cancellation (HTTP 401) & server shutdown cancellation
// ---------------------------------------------------------------------------

#[test]
fn mcp_http_bearer_revocation_and_shutdown_cancellation() {
    let web = dist();
    let (_s, state) = state_dir();
    initialize_accounts(
        &state,
        Identifier::new("admin").unwrap(),
        b"AdminPass-12345678".as_slice(),
    )
    .unwrap();
    let mut server = RunningServer::start_with_access(
        &ServerOptions {
            web_root: web.path().to_owned(),
            port: 0,
            state_dir: Some(state),
        },
        Authentication::Authenticated,
        None,
        &AtomicBool::new(false),
    )
    .unwrap();

    let admin_cookie = login(&server, "admin", "AdminPass-12345678");
    let origin = server.url().trim_end_matches('/').to_owned();
    let r = http_request(
        address(&server),
        Some(&origin),
        "POST",
        "/api/accounts",
        &[
            ("Cookie", &admin_cookie),
            ("Content-Type", "application/json"),
        ],
        serde_json::to_vec(
            &json!({ "id": "alice", "password": "AlicePass-12345678", "role": "user" }),
        )
        .unwrap()
        .as_slice(),
    );
    assert_eq!(r.status, 200);
    let alice_cookie = login(&server, "alice", "AlicePass-12345678");
    let alice_token = issue_bearer(&server, &admin_cookie, "alice");

    save_config(
        &server,
        "personal",
        &alice_cookie,
        json!([{
            "id": "s1",
            "label": "Personal",
            "endpoint": { "host": "127.0.0.1", "port": 23, "security": "plaintext" }
        }]),
        json!([]),
    );

    // (a) Bearer token revocation cancels in-flight MCP tool call and returns HTTP 401
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (acc_tx, acc_rx) = mpsc::channel();
    let peer_closed = Arc::new(AtomicBool::new(false));
    let closed_flag = Arc::clone(&peer_closed);
    let peer = thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        let _ = read_frame(&mut s);
        acc_tx.send(()).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut b = [0u8; 1];
        let res = s.read(&mut b);
        assert!(matches!(res, Ok(0)) || res.is_err());
        closed_flag.store(true, Ordering::SeqCst);
    });

    let addr = address(&server);
    let auth_header = format!("Bearer {alice_token}");
    let inflight = thread::spawn(move || {
        http_request(
            addr,
            None,
            "POST",
            "/api/mcp",
            &[
                ("Content-Type", "application/json"),
                ("Authorization", &auth_header),
            ],
            serde_json::to_vec(&json!({
                "jsonrpc": "2.0",
                "id": 99,
                "method": "tools/call",
                "params": {
                    "name": "host_attributes",
                    "arguments": {
                        "system": "s1",
                        "ports": { "signon_port": port },
                        "timeout_ms": 30_000
                    }
                }
            }))
            .unwrap()
            .as_slice(),
        )
    });

    acc_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    let revoke = http_request(
        address(&server),
        Some(&origin),
        "DELETE",
        "/api/accounts/alice/bearer",
        &[("Cookie", &admin_cookie)],
        &[],
    );
    assert_eq!(revoke.status, 200);
    peer.join().unwrap();
    assert!(peer_closed.load(Ordering::SeqCst));
    let reply = inflight.join().unwrap();
    assert_eq!(
        reply.status, 401,
        "revoked bearer must get HTTP 401, not 200"
    );

    // (b) Server shutdown cancels in-flight MCP tool call promptly
    let alice_token2 = issue_bearer(&server, &admin_cookie, "alice");
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (acc_tx, acc_rx) = mpsc::channel();
    let peer = thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        let _ = read_frame(&mut s);
        acc_tx.send(()).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut b = [0u8; 1];
        let res = s.read(&mut b);
        assert!(matches!(res, Ok(0)) || res.is_err());
    });
    let auth_header2 = format!("Bearer {alice_token2}");
    let inflight = thread::spawn(move || {
        let _ = TcpStream::connect_timeout(&addr, Duration::from_secs(2)).map(|mut s| {
            let body = serde_json::to_vec(&json!({
                "jsonrpc": "2.0",
                "id": 100,
                "method": "tools/call",
                "params": {
                    "name": "host_attributes",
                    "arguments": {
                        "system": "s1",
                        "ports": { "signon_port": port },
                        "timeout_ms": 30_000
                    }
                }
            }))
            .unwrap();
            let _ = write!(
                s,
                "POST /api/mcp HTTP/1.0\r\nHost: {addr}\r\nAuthorization: {auth_header2}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
                body.len()
            );
            let _ = s.write_all(&body);
            let mut out = Vec::new();
            let _ = s.read_to_end(&mut out);
        });
    });
    acc_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    let started = Instant::now();
    server.shutdown();
    assert!(started.elapsed() < Duration::from_secs(5));
    peer.join().unwrap();
    inflight.join().unwrap();
}
