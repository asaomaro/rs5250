//! End-to-end loopback HTTP integration tests for `/api/host/*` (T13.host-api).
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

const CA_DER: &[u8] = include_bytes!("../../hostserver/tests/data/client_tls/ca.der");
const OTHER_CA_DER: &[u8] = include_bytes!("../../hostserver/tests/data/client_tls/other-ca.der");
const SERVER_CERT_DER: &[u8] = include_bytes!("../../hostserver/tests/data/client_tls/server.der");
const SERVER_KEY_DER: &[u8] =
    include_bytes!("../../hostserver/tests/data/client_tls/server-key.der");
const WRONG_NAME_CERT_DER: &[u8] =
    include_bytes!("../../hostserver/tests/data/client_tls/wrong-name.der");
const WRONG_NAME_KEY_DER: &[u8] =
    include_bytes!("../../hostserver/tests/data/client_tls/wrong-name-key.der");

const SYNTHETIC_PASS: &str = "SYNTHETIC_HOST_SECRET_99";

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

fn post_json(server: &RunningServer, path: &str, cookie: Option<&str>, body: &Value) -> Reply {
    let origin = server.url().trim_end_matches('/');
    let payload = serde_json::to_vec(body).unwrap();
    let mut headers = vec![("Content-Type", "application/json")];
    if let Some(cookie) = cookie {
        headers.push(("Cookie", cookie));
    }
    http_request(
        address(server),
        Some(origin),
        "POST",
        path,
        &headers,
        &payload,
    )
}

fn login(server: &RunningServer, user: &str, password: &str) -> String {
    let reply = post_json(
        server,
        "/api/access/sessions",
        None,
        &json!({ "id": user, "password": password }),
    );
    assert_eq!(reply.status, 201, "login failed: {}", reply.status);
    reply
        .headers
        .get("set-cookie")
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned()
}

fn save_system(
    server: &RunningServer,
    scope: &str,
    cookie: Option<&str>,
    id: &str,
    host: &str,
    security: &str,
) {
    let origin = server.url().trim_end_matches('/');
    let path = format!("/api/settings?scope={scope}");
    let mut headers = Vec::new();
    if let Some(cookie) = cookie {
        headers.push(("Cookie", cookie));
    }
    let get = http_request(address(server), Some(origin), "GET", &path, &headers, &[]);
    assert_eq!(get.status, 200);
    let mut doc = get.json();
    let version = doc["version"].as_str().unwrap().to_owned();
    let mut config = doc["configuration"].take();
    // Deliberately use TN5250 port 23/992 to prove /api/host/* ignores System.endpoint.port.
    let port = if security == "tls" { 992 } else { 23 };
    config["systems"].as_array_mut().unwrap().push(json!({
        "id": id,
        "label": format!("System {id}"),
        "endpoint": { "host": host, "port": port, "security": security }
    }));
    let body = serde_json::to_vec(&json!({ "version": version, "configuration": config })).unwrap();
    headers.push(("Content-Type", "application/json"));
    let put = http_request(address(server), Some(origin), "PUT", &path, &headers, &body);
    assert_eq!(put.status, 200, "save_system failed: {:?}", put.json());
}

// ---------------------------------------------------------------------------
// Synthetic hostserver wire helpers
// ---------------------------------------------------------------------------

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

fn read_frame(stream: &mut impl Read) -> Vec<u8> {
    let mut header = [0u8; 20];
    stream.read_exact(&mut header).unwrap();
    let len = u32::from_be_bytes(header[..4].try_into().unwrap()) as usize;
    assert!((20..=1 << 20).contains(&len), "unexpected frame len {len}");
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

fn serve_signon_attributes_only(stream: &mut impl ReadWrite, rc: u32) {
    let req = read_frame(stream);
    assert_eq!(frame_id(&req), 0x7003);
    let version = 0x0007_0501u32.to_be_bytes();
    let level = 18u16.to_be_bytes();
    let seed = [8u8, 7, 6, 5, 4, 3, 2, 1];
    let pw_level = [2u8];
    let reply = wire_frame(
        0xe009,
        0xf003,
        0,
        &rc.to_be_bytes(),
        &[
            (0x1101, &version),
            (0x1102, &level),
            (0x1103, &seed),
            (0x1119, &pw_level),
        ],
    );
    stream.write_all(&reply).unwrap();
    stream.flush().unwrap();
    if rc == 0 {
        let _ = read_frame(stream); // 0x7006 EndJob
    }
}

fn serve_signon_verify(stream: &mut impl ReadWrite, verify_rc: u32) {
    let req = read_frame(stream);
    assert_eq!(frame_id(&req), 0x7003);
    let version = 0x0007_0501u32.to_be_bytes();
    let level = 18u16.to_be_bytes();
    let seed = [8u8, 7, 6, 5, 4, 3, 2, 1];
    let pw_level = [2u8];
    stream
        .write_all(&wire_frame(
            0xe009,
            0xf003,
            0,
            &0u32.to_be_bytes(),
            &[
                (0x1101, &version),
                (0x1102, &level),
                (0x1103, &seed),
                (0x1119, &pw_level),
            ],
        ))
        .unwrap();
    stream.flush().unwrap();

    let signon_req = read_frame(stream);
    assert_eq!(frame_id(&signon_req), 0x7004);
    let ccsid = 37u32.to_be_bytes();
    let warning = 14i32.to_be_bytes();
    // 8-byte CP1106/1107/1108 with unknown trailing byte (must NOT be exposed raw).
    let d1106 = [0x07, 0xea, 12, 12, 10, 30, 45, 0xaa];
    let d1107 = [0x07, 0xea, 12, 11, 9, 15, 0, 0xbb];
    let d1108 = [0x07, 0xeb, 3, 1, 0, 0, 0, 0xcc];
    stream
        .write_all(&wire_frame(
            0xe009,
            0xf004,
            frame_corr(&signon_req),
            &verify_rc.to_be_bytes(),
            &[
                (0x1114, &ccsid),
                (0x112c, &warning),
                (0x1106, &d1106),
                (0x1107, &d1107),
                (0x1108, &d1108),
            ],
        ))
        .unwrap();
    stream.flush().unwrap();
    if verify_rc == 0 {
        let _ = read_frame(stream); // 0x7006 EndJob
    }
}

fn serve_service_bootstrap(stream: &mut TcpStream, server_id: u16) {
    let r1 = read_frame(stream);
    assert_eq!(frame_id(&r1), 0x7001);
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
    assert_eq!(frame_id(&r2), 0x7002);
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

fn spawn_signon_server(count: usize) -> (u16, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let handle = thread::spawn(move || {
        for _ in 0..count {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            serve_signon_attributes_only(&mut stream, 0);
        }
    });
    (port, handle)
}

trait ReadWrite: Read + Write {}
impl<T: Read + Write> ReadWrite for T {}

fn tls_server_config(cert: &[u8], key: &[u8]) -> Arc<rustls::ServerConfig> {
    use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let cfg = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(
            vec![CertificateDer::from(cert.to_vec())],
            PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key.to_vec())),
        )
        .unwrap();
    Arc::new(cfg)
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
            b' ' => 0x40,
            b'_' => 0x6d,
            b'-' => 0x60,
            _ => 0x40,
        };
    }
    out
}

fn ebcdic37_nul(text: &str) -> Vec<u8> {
    let mut v = ebcdic37_padded(text, text.len());
    v.push(0);
    v
}

// ---------------------------------------------------------------------------
// Test 1: Auth, scope/role, validation, missing store, stored credentials
// ---------------------------------------------------------------------------

#[test]
fn host_api_auth_scope_validation_and_stored_credentials() {
    let web = dist();

    // 1. Missing settings store -> 404
    let mut no_state_server = RunningServer::start(&ServerOptions {
        web_root: web.path().to_owned(),
        port: 0,
        state_dir: None,
    })
    .unwrap();
    let r = post_json(
        &no_state_server,
        "/api/host/attributes",
        None,
        &json!({ "system": "sys1" }),
    );
    assert_eq!(r.status, 404);
    assert_eq!(
        r.headers.get("cache-control").map(String::as_str),
        Some("no-store")
    );
    assert_eq!(
        r.headers.get("x-content-type-options").map(String::as_str),
        Some("nosniff")
    );
    no_state_server.shutdown();

    // 2. Authenticated mode: admin + alice + bob
    let (_state_root, state) = state_dir();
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

    // Unauthenticated -> 401
    let r = post_json(
        &server,
        "/api/host/attributes",
        None,
        &json!({ "system": "s1" }),
    );
    assert_eq!(r.status, 401);

    // Wrong Origin -> 403
    let r = http_request(
        address(&server),
        Some("http://evil.example"),
        "POST",
        "/api/host/attributes",
        &[("Content-Type", "application/json")],
        br#"{"system":"s1"}"#,
    );
    assert_eq!(r.status, 403);

    // GET rejected -> 405
    let admin = login(&server, "admin", "AdminPass-12345678");
    let r = http_request(
        address(&server),
        Some(server.url().trim_end_matches('/')),
        "GET",
        "/api/host/attributes",
        &[("Cookie", &admin)],
        &[],
    );
    assert_eq!(r.status, 405);

    // Create alice and bob
    for (id, pass) in [("alice", "AlicePass-12345678"), ("bob", "BobPass-12345678")] {
        let r = post_json(
            &server,
            "/api/accounts",
            Some(&admin),
            &json!({ "id": id, "password": pass, "role": "user" }),
        );
        assert_eq!(r.status, 200);
    }
    let alice = login(&server, "alice", "AlicePass-12345678");

    save_system(
        &server,
        "shared",
        Some(&admin),
        "shared-sys",
        "127.0.0.1",
        "plaintext",
    );
    save_system(
        &server,
        "personal",
        Some(&alice),
        "alice-sys",
        "127.0.0.1",
        "plaintext",
    );

    // Unknown field -> 400
    let r = post_json(
        &server,
        "/api/host/attributes",
        Some(&admin),
        &json!({ "system": "shared-sys", "extra": 1 }),
    );
    assert_eq!(r.status, 400);

    // Oversized body (> 1 MiB) -> 413
    let huge = "a".repeat(1_100 * 1024);
    let r = post_json(
        &server,
        "/api/host/attributes",
        Some(&admin),
        &json!({ "system": huge }),
    );
    assert_eq!(r.status, 413);

    // Out-of-range timeout_ms -> 400
    for bad_timeout in [0u64, 60_001] {
        let r = post_json(
            &server,
            "/api/host/attributes",
            Some(&admin),
            &json!({ "system": "shared-sys", "selection": { "scope": "shared" }, "timeout_ms": bad_timeout }),
        );
        assert_eq!(r.status, 400);
    }

    // dtaq/receive wait_seconds > 60 -> 400
    let r = post_json(
        &server,
        "/api/host/dtaq/receive",
        Some(&admin),
        &json!({
            "system": "shared-sys",
            "selection": { "scope": "shared" },
            "credentials": { "user": "USER", "password": "PWD" },
            "library": "LIB",
            "name": "QUEUE",
            "wait_seconds": 61
        }),
    );
    assert_eq!(r.status, 400);

    // service_port rejected on /api/host/attributes and /api/host/signon/verify -> 400
    let r = post_json(
        &server,
        "/api/host/attributes",
        Some(&admin),
        &json!({
            "system": "shared-sys",
            "selection": { "scope": "shared" },
            "ports": { "service_port": 8475 }
        }),
    );
    assert_eq!(r.status, 400);

    let r = post_json(
        &server,
        "/api/host/signon/verify",
        Some(&admin),
        &json!({
            "system": "shared-sys",
            "selection": { "scope": "shared" },
            "ports": { "service_port": 8475 },
            "credentials": { "user": "USER", "password": "PWD" }
        }),
    );
    assert_eq!(r.status, 400);

    // Unknown system -> 404
    let r = post_json(
        &server,
        "/api/host/attributes",
        Some(&admin),
        &json!({ "system": "missing", "selection": { "scope": "shared" } }),
    );
    assert_eq!(r.status, 404);

    // Scope/role boundaries: alice cannot access shared or bob's scope -> 403
    let r = post_json(
        &server,
        "/api/host/attributes",
        Some(&alice),
        &json!({ "system": "shared-sys", "selection": { "scope": "shared" } }),
    );
    assert_eq!(r.status, 403);

    let r = post_json(
        &server,
        "/api/host/attributes",
        Some(&alice),
        &json!({ "system": "alice-sys", "selection": { "scope": "personal", "owner": "bob" } }),
    );
    assert_eq!(r.status, 403);

    // alice CAN access own personal scope
    let (signon_port, peer) = spawn_signon_server(1);
    let r = post_json(
        &server,
        "/api/host/attributes",
        Some(&alice),
        &json!({
            "system": "alice-sys",
            "ports": { "signon_port": signon_port }
        }),
    );
    assert_eq!(r.status, 200);
    assert_eq!(r.json()["server_version"], 0x0007_0501);
    peer.join().unwrap();

    // use_stored_credential rules:
    // (a) both password and use_stored_credential -> 400
    let r = post_json(
        &server,
        "/api/host/signon/verify",
        Some(&admin),
        &json!({
            "system": "shared-sys",
            "selection": { "scope": "shared" },
            "credentials": { "user": "USER", "password": "PWD", "use_stored_credential": true }
        }),
    );
    assert_eq!(r.status, 400);

    // (b) neither password nor use_stored_credential -> 400
    let r = post_json(
        &server,
        "/api/host/signon/verify",
        Some(&admin),
        &json!({
            "system": "shared-sys",
            "selection": { "scope": "shared" },
            "credentials": { "user": "USER" }
        }),
    );
    assert_eq!(r.status, 400);

    // (c) use_stored_credential on personal scope -> 400
    let r = post_json(
        &server,
        "/api/host/signon/verify",
        Some(&alice),
        &json!({
            "system": "alice-sys",
            "credentials": { "user": "USER", "use_stored_credential": true }
        }),
    );
    assert_eq!(r.status, 400);

    // (d) shared system with no stored credential -> 409
    let r = post_json(
        &server,
        "/api/host/signon/verify",
        Some(&admin),
        &json!({
            "system": "shared-sys",
            "selection": { "scope": "shared" },
            "credentials": { "user": "USER", "use_stored_credential": true }
        }),
    );
    assert_eq!(r.status, 409);

    // (e) shared system with unset environment credential -> 503 (never leaks env var name)
    let origin = server.url().trim_end_matches('/');
    let env_name = "TS5250_TEST_ABSENT_HOST_CRED_991";
    let put_cred = http_request(
        address(&server),
        Some(origin),
        "PUT",
        "/api/settings/credentials/shared-sys",
        &[("Cookie", &admin), ("Content-Type", "application/json")],
        serde_json::to_vec(&json!({ "kind": "environment", "provider": env_name }))
            .unwrap()
            .as_slice(),
    );
    assert_eq!(put_cred.status, 200);
    let r = post_json(
        &server,
        "/api/host/signon/verify",
        Some(&admin),
        &json!({
            "system": "shared-sys",
            "selection": { "scope": "shared" },
            "credentials": { "user": "USER", "use_stored_credential": true }
        }),
    );
    assert_eq!(r.status, 503);
    assert!(
        !String::from_utf8_lossy(&r.body).contains(env_name),
        "env var name must never leak"
    );

    server.shutdown();
}

// ---------------------------------------------------------------------------
// Test 2: TLS verification & no plaintext fallback
// ---------------------------------------------------------------------------

#[test]
fn host_api_tls_verification_and_no_plaintext_fallback() {
    let web = dist();

    // (a) Security::Tls without HostTrust -> 409 fail-closed
    let (_s1, state_no_ca) = state_dir();
    let mut server_no_ca = RunningServer::start(&ServerOptions {
        web_root: web.path().to_owned(),
        port: 0,
        state_dir: Some(state_no_ca),
    })
    .unwrap();
    save_system(&server_no_ca, "shared", None, "tls-sys", "127.0.0.1", "tls");
    let r = post_json(
        &server_no_ca,
        "/api/host/attributes",
        None,
        &json!({ "system": "tls-sys", "selection": { "scope": "shared" } }),
    );
    assert_eq!(r.status, 409);
    server_no_ca.shutdown();

    // (b) Valid CA-verified TLS succeeds; hostname mismatch fails with 502 kind=tls and no plaintext fallback
    let ca_dir = tempfile::tempdir().unwrap();
    let ca_path = ca_dir.path().join("ca.der");
    fs::write(&ca_path, CA_DER).unwrap();
    let (_s2, state_tls) = state_dir();
    let mut server_tls = RunningServer::start_with_access(
        &ServerOptions {
            web_root: web.path().to_owned(),
            port: 0,
            state_dir: Some(state_tls),
        },
        Authentication::Local,
        Some(&ca_path),
        &AtomicBool::new(false),
    )
    .unwrap();
    save_system(&server_tls, "shared", None, "tls-sys", "127.0.0.1", "tls");

    // Valid server cert
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let cfg = tls_server_config(SERVER_CERT_DER, SERVER_KEY_DER);
    let peer = thread::spawn(move || {
        let (tcp, _) = listener.accept().unwrap();
        let conn = rustls::ServerConnection::new(cfg).unwrap();
        let mut stream = rustls::StreamOwned::new(conn, tcp);
        serve_signon_attributes_only(&mut stream, 0);
    });
    let r = post_json(
        &server_tls,
        "/api/host/attributes",
        None,
        &json!({
            "system": "tls-sys",
            "selection": { "scope": "shared" },
            "ports": { "signon_port": port }
        }),
    );
    assert_eq!(r.status, 200, "valid TLS failed: {:?}", r.json());
    assert_eq!(r.json()["server_version"], 0x0007_0501);
    peer.join().unwrap();

    // Wrong hostname cert -> rejected as TLS, no second (plaintext) accept!
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(false).unwrap();
    let port = listener.local_addr().unwrap().port();
    let cfg = tls_server_config(WRONG_NAME_CERT_DER, WRONG_NAME_KEY_DER);
    let peer = thread::spawn(move || {
        let (mut tcp, _) = listener.accept().unwrap();
        let mut conn = rustls::ServerConnection::new(cfg).unwrap();
        assert!(conn.complete_io(&mut tcp).is_err());
        // Verify no plaintext retry arrives
        listener.set_nonblocking(true).unwrap();
        thread::sleep(Duration::from_millis(80));
        assert!(listener.accept().is_err(), "must not retry in plaintext");
    });
    let r = post_json(
        &server_tls,
        "/api/host/attributes",
        None,
        &json!({
            "system": "tls-sys",
            "selection": { "scope": "shared" },
            "ports": { "signon_port": port }
        }),
    );
    assert_eq!(r.status, 502);
    assert_eq!(r.json()["error"]["kind"], "tls");
    peer.join().unwrap();
    server_tls.shutdown();

    // (c) Untrusted CA -> rejected as TLS, no plaintext fallback
    let other_ca_path = ca_dir.path().join("other-ca.der");
    fs::write(&other_ca_path, OTHER_CA_DER).unwrap();
    let (_s3, state_untrusted) = state_dir();
    let mut server_untrusted = RunningServer::start_with_access(
        &ServerOptions {
            web_root: web.path().to_owned(),
            port: 0,
            state_dir: Some(state_untrusted),
        },
        Authentication::Local,
        Some(&other_ca_path),
        &AtomicBool::new(false),
    )
    .unwrap();
    save_system(
        &server_untrusted,
        "shared",
        None,
        "tls-sys",
        "127.0.0.1",
        "tls",
    );

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let cfg = tls_server_config(SERVER_CERT_DER, SERVER_KEY_DER);
    let peer = thread::spawn(move || {
        let (mut tcp, _) = listener.accept().unwrap();
        let mut conn = rustls::ServerConnection::new(cfg).unwrap();
        assert!(conn.complete_io(&mut tcp).is_err());
    });
    let r = post_json(
        &server_untrusted,
        "/api/host/attributes",
        None,
        &json!({
            "system": "tls-sys",
            "selection": { "scope": "shared" },
            "ports": { "signon_port": port }
        }),
    );
    assert_eq!(r.status, 502);
    assert_eq!(r.json()["error"]["kind"], "tls");
    peer.join().unwrap();
    server_untrusted.shutdown();
}

// ---------------------------------------------------------------------------
// Test 3: Cancellation on logout/revocation, server shutdown, client disconnect
// ---------------------------------------------------------------------------

#[test]
fn host_api_cancellation_on_logout_shutdown_and_client_disconnect() {
    let web = dist();

    // (a) Logout cancels in-flight host operation and closes host socket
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
    let admin = login(&server, "admin", "AdminPass-12345678");
    save_system(
        &server,
        "shared",
        Some(&admin),
        "s1",
        "127.0.0.1",
        "plaintext",
    );

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (accepted_tx, accepted_rx) = mpsc::channel();
    let peer_closed = Arc::new(AtomicBool::new(false));
    let peer_closed_flag = Arc::clone(&peer_closed);
    let peer = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let _ = read_frame(&mut stream); // 0x7003 received, now stall
        accepted_tx.send(()).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut buf = [0u8; 1];
        let res = stream.read(&mut buf);
        assert!(
            matches!(res, Ok(0)) || res.is_err(),
            "expected peer socket close"
        );
        peer_closed_flag.store(true, Ordering::SeqCst);
    });

    let addr = address(&server);
    let origin = server.url().trim_end_matches('/').to_owned();
    let cookie_clone = admin.clone();
    let inflight = thread::spawn(move || {
        http_request(
            addr,
            Some(&origin),
            "POST",
            "/api/host/attributes",
            &[
                ("Content-Type", "application/json"),
                ("Cookie", &cookie_clone),
            ],
            serde_json::to_vec(&json!({
                "system": "s1",
                "selection": { "scope": "shared" },
                "ports": { "signon_port": port },
                "timeout_ms": 30_000
            }))
            .unwrap()
            .as_slice(),
        )
    });

    accepted_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    let logout = http_request(
        address(&server),
        Some(server.url().trim_end_matches('/')),
        "DELETE",
        "/api/access/sessions/current",
        &[("Cookie", &admin)],
        &[],
    );
    assert_eq!(logout.status, 204);
    peer.join().unwrap();
    assert!(peer_closed.load(Ordering::SeqCst));
    let inflight_reply = inflight.join().unwrap();
    assert_ne!(inflight_reply.status, 200);

    // (b) Client HTTP disconnect closes host socket and releases permits
    let admin2 = login(&server, "admin", "AdminPass-12345678");
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (accepted_tx, accepted_rx) = mpsc::channel();
    let peer = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let _ = read_frame(&mut stream);
        accepted_tx.send(()).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut buf = [0u8; 1];
        let res = stream.read(&mut buf);
        assert!(matches!(res, Ok(0)) || res.is_err());
    });
    let mut raw_client = TcpStream::connect(address(&server)).unwrap();
    let payload = serde_json::to_vec(&json!({
        "system": "s1",
        "selection": { "scope": "shared" },
        "ports": { "signon_port": port },
        "timeout_ms": 30_000
    }))
    .unwrap();
    write!(
        raw_client,
        "POST /api/host/attributes HTTP/1.1\r\nHost: {}\r\nOrigin: {}\r\nCookie: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
        address(&server),
        server.url().trim_end_matches('/'),
        admin2,
        payload.len()
    )
    .unwrap();
    raw_client.write_all(&payload).unwrap();
    accepted_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    drop(raw_client); // client disconnects mid-request
    peer.join().unwrap();

    // (c) Server shutdown cancels in-flight operation and closes host socket
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (accepted_tx, accepted_rx) = mpsc::channel();
    let peer = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let _ = read_frame(&mut stream);
        accepted_tx.send(()).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut buf = [0u8; 1];
        let res = stream.read(&mut buf);
        assert!(matches!(res, Ok(0)) || res.is_err());
    });
    let addr = address(&server);
    let origin = server.url().trim_end_matches('/').to_owned();
    let cookie_clone = admin2.clone();
    let inflight = thread::spawn(move || {
        let _ = TcpStream::connect_timeout(&addr, Duration::from_secs(2)).map(|mut s| {
            let body = serde_json::to_vec(&json!({
                "system": "s1",
                "selection": { "scope": "shared" },
                "ports": { "signon_port": port },
                "timeout_ms": 30_000
            }))
            .unwrap();
            let _ = write!(
                s,
                "POST /api/host/attributes HTTP/1.0\r\nHost: {addr}\r\nOrigin: {origin}\r\nCookie: {cookie_clone}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
                body.len()
            );
            let _ = s.write_all(&body);
            let mut out = Vec::new();
            let _ = s.read_to_end(&mut out);
        });
    });
    accepted_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    let started = Instant::now();
    server.shutdown();
    assert!(started.elapsed() < Duration::from_secs(5));
    peer.join().unwrap();
    inflight.join().unwrap();
}

// ---------------------------------------------------------------------------
// Test 4: Timeout, host refusal, concurrency capacity (429), secrecy
// ---------------------------------------------------------------------------

#[test]
fn host_api_timeout_refusal_capacity_and_secrecy() {
    let web = dist();
    let (_s, state) = state_dir();
    let mut server = RunningServer::start(&ServerOptions {
        web_root: web.path().to_owned(),
        port: 0,
        state_dir: Some(state),
    })
    .unwrap();
    save_system(&server, "shared", None, "s1", "127.0.0.1", "plaintext");

    // (a) Timeout -> 504 HOST_TIMEOUT
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let _stall = thread::spawn(move || {
        let (_stream, _) = listener.accept().unwrap();
        thread::sleep(Duration::from_secs(2));
    });
    let r = post_json(
        &server,
        "/api/host/attributes",
        None,
        &json!({
            "system": "s1",
            "selection": { "scope": "shared" },
            "ports": { "signon_port": port },
            "timeout_ms": 150
        }),
    );
    assert_eq!(r.status, 504);
    assert_eq!(r.json()["error"]["code"], "HOST_TIMEOUT");
    assert_eq!(r.json()["error"]["kind"], "timeout");

    // (b) Host refusal on signon -> 422 HOST_REJECTED, secret password never echoed
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let peer = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        serve_signon_verify(&mut stream, 0x0002_0001);
    });
    let r = post_json(
        &server,
        "/api/host/signon/verify",
        None,
        &json!({
            "system": "s1",
            "selection": { "scope": "shared" },
            "ports": { "signon_port": port },
            "credentials": { "user": "USER", "password": SYNTHETIC_PASS }
        }),
    );
    assert_eq!(r.status, 422);
    let body_text = String::from_utf8_lossy(&r.body);
    assert!(!body_text.contains(SYNTHETIC_PASS));
    assert_eq!(r.json()["error"]["code"], "HOST_REJECTED");
    assert_eq!(r.json()["error"]["host_return_code"], 0x0002_0001u32);
    peer.join().unwrap();

    // (c) Concurrency saturation (16 slots) -> 17th gets 429 CAPACITY
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tx, rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel::<()>();
    let stall_peer = thread::spawn(move || {
        let mut held = Vec::new();
        for _ in 0..16 {
            let (mut s, _) = listener.accept().unwrap();
            let _ = read_frame(&mut s);
            held.push(s);
            tx.send(()).unwrap();
        }
        let _ = release_rx.recv();
        drop(held);
    });
    let addr = address(&server);
    let origin = server.url().trim_end_matches('/').to_owned();
    let mut workers = Vec::new();
    for _ in 0..16 {
        let origin = origin.clone();
        workers.push(thread::spawn(move || {
            let _ = http_request(
                addr,
                Some(&origin),
                "POST",
                "/api/host/attributes",
                &[("Content-Type", "application/json")],
                serde_json::to_vec(&json!({
                    "system": "s1",
                    "selection": { "scope": "shared" },
                    "ports": { "signon_port": port },
                    "timeout_ms": 10_000
                }))
                .unwrap()
                .as_slice(),
            );
        }));
        // Wait until this request passes settings resolution and reaches the stalled peer.
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
    }
    let saturated = post_json(
        &server,
        "/api/host/attributes",
        None,
        &json!({
            "system": "s1",
            "selection": { "scope": "shared" },
            "ports": { "signon_port": port }
        }),
    );
    assert_eq!(saturated.status, 429);
    assert_eq!(saturated.json()["code"], "CAPACITY");

    release_tx.send(()).unwrap();
    stall_peer.join().unwrap();
    for w in workers {
        w.join().unwrap();
    }
    server.shutdown();
}

// ---------------------------------------------------------------------------
// Test 5: End-to-end loopback execution of all 14 endpoints
// ---------------------------------------------------------------------------

fn qgy_list_info(total: i32, first: i32, returned: i32, width: i32) -> [u8; 80] {
    let mut out = [0u8; 80];
    out[..4].copy_from_slice(&total.to_be_bytes());
    out[4..8].copy_from_slice(&returned.to_be_bytes());
    out[8..12].copy_from_slice(&[0x00, 0xff, 0x55, 0xaa]); // handle
    out[12..16].copy_from_slice(&width.to_be_bytes());
    out[16] = 0xc3; // 'C' complete
    out[30] = 0xf2; // '2' complete
    out[32..36].copy_from_slice(&(returned * width).to_be_bytes());
    out[36..40].copy_from_slice(&first.to_be_bytes());
    out
}

fn cmd_attrs_reply(corr: u32) -> Vec<u8> {
    let mut tpl = vec![0u8; 16];
    tpl[2..6].copy_from_slice(&37u32.to_be_bytes());
    tpl[14..16].copy_from_slice(&11u16.to_be_bytes());
    wire_frame(0xe008, 0x8001, corr, &tpl, &[])
}

fn serve_qgy_single_page(
    stream: &mut TcpStream,
    row_bytes: Vec<u8>,
    width: i32,
    extra_open_def: bool,
) {
    serve_service_bootstrap(stream, 0xe008);
    // Command attributes (0x1001)
    let attr_req = read_frame(stream);
    assert_eq!(frame_id(&attr_req), 0x1001);
    stream
        .write_all(&cmd_attrs_reply(frame_corr(&attr_req)))
        .unwrap();

    // Output records in CP 0x1103: (data_len: u32, usage: u16, non-zero prefix)
    let wrap = |payload: &[u8]| -> Vec<u8> {
        let used = payload
            .iter()
            .rposition(|&b| b != 0)
            .map_or(0, |last| last + 1);
        let mut buf = Vec::with_capacity(6 + used);
        buf.extend_from_slice(&(payload.len() as u32).to_be_bytes());
        buf.extend_from_slice(&12u16.to_be_bytes());
        buf.extend_from_slice(&payload[..used]);
        buf
    };
    let api_ok = [0u8; 8];

    // 1. Open QGY list call (0x1003)
    let open_req = read_frame(stream);
    assert_eq!(frame_id(&open_req), 0x1003);
    let open_info = qgy_list_info(1, 0, 0, width);
    let def_zero = wrap(&[0u8; 4]);
    let o0 = wrap(&open_info);
    let o1 = wrap(&api_ok);
    if extra_open_def {
        let mut tpl3 = [0u8; 4];
        tpl3[2..4].copy_from_slice(&3u16.to_be_bytes());
        stream
            .write_all(&wire_frame(
                0xe008,
                0x8003,
                frame_corr(&open_req),
                &tpl3,
                &[(0x1103, &def_zero), (0x1103, &o0), (0x1103, &o1)],
            ))
            .unwrap();
    } else {
        let mut tpl2 = [0u8; 4];
        tpl2[2..4].copy_from_slice(&2u16.to_be_bytes());
        stream
            .write_all(&wire_frame(
                0xe008,
                0x8003,
                frame_corr(&open_req),
                &tpl2,
                &[(0x1103, &o0), (0x1103, &o1)],
            ))
            .unwrap();
    }

    // 2. QGYGTLE (0x1003) -> 3 outputs: row_bytes + list_info (returned=1) + error_code
    let get_req = read_frame(stream);
    assert_eq!(frame_id(&get_req), 0x1003);
    let page_info = qgy_list_info(1, 1, 1, width);
    let p0 = wrap(&row_bytes);
    let p1 = wrap(&page_info);
    let p2 = wrap(&api_ok);
    let mut tpl3 = [0u8; 4];
    tpl3[2..4].copy_from_slice(&3u16.to_be_bytes());
    stream
        .write_all(&wire_frame(
            0xe008,
            0x8003,
            frame_corr(&get_req),
            &tpl3,
            &[(0x1103, &p0), (0x1103, &p1), (0x1103, &p2)],
        ))
        .unwrap();

    // 3. Close QGY list call (QGYCLST, 0x1003) -> 1 output: error_code
    let close_req = read_frame(stream);
    assert_eq!(frame_id(&close_req), 0x1003);
    let c0 = wrap(&api_ok);
    let mut tpl1 = [0u8; 4];
    tpl1[2..4].copy_from_slice(&1u16.to_be_bytes());
    stream
        .write_all(&wire_frame(
            0xe008,
            0x8003,
            frame_corr(&close_req),
            &tpl1,
            &[(0x1103, &c0)],
        ))
        .unwrap();
    stream.flush().unwrap();
    let _ = read_frame(stream); // EndJob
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

fn db_sqlca(result_count: i32, updated: i32) -> [u8; 136] {
    let mut b = [0u8; 136];
    b[100..104].copy_from_slice(&result_count.to_be_bytes());
    b[104..108].copy_from_slice(&updated.to_be_bytes());
    b[131..136].fill(0xf0);
    b
}

fn db_int_col_meta() -> Vec<u8> {
    let mut b = vec![0u8; 16 + 64];
    b[4..8].copy_from_slice(&1i32.to_be_bytes());
    b[12..16].copy_from_slice(&4i32.to_be_bytes());
    b[16 + 2..16 + 4].copy_from_slice(&497u16.to_be_bytes()); // nullable INT
    b[16 + 4..16 + 8].copy_from_slice(&4i32.to_be_bytes());
    b[16 + 14] = 0xf0;
    b
}

fn db_int_row(val: i32) -> Vec<u8> {
    let mut b = vec![0u8; 26];
    b[..4].copy_from_slice(&1i32.to_be_bytes());
    b[4..8].copy_from_slice(&1i32.to_be_bytes());
    b[8..10].copy_from_slice(&1i16.to_be_bytes());
    b[10..12].copy_from_slice(&2i16.to_be_bytes());
    b[16..20].copy_from_slice(&4i32.to_be_bytes());
    b[20..22].copy_from_slice(&0i16.to_be_bytes()); // non-null indicator
    b[22..26].copy_from_slice(&val.to_be_bytes());
    b
}

fn print_values(fields: &[(u16, u16, &[u8])]) -> Vec<u8> {
    let table_end = 4 + fields.len() * 12;
    let mut out = vec![0u8; table_end];
    out[..2].copy_from_slice(&(fields.len() as u16).to_be_bytes());
    out[2..4].copy_from_slice(&12u16.to_be_bytes());
    for (idx, &(id, kind, bytes)) in fields.iter().enumerate() {
        let at = 4 + idx * 12;
        out[at..at + 2].copy_from_slice(&id.to_be_bytes());
        out[at + 2..at + 4].copy_from_slice(&kind.to_be_bytes());
        out[at + 4..at + 8].copy_from_slice(&(bytes.len() as u32).to_be_bytes());
        let offset = (out.len() + 6) as u32;
        out[at + 8..at + 12].copy_from_slice(&offset.to_be_bytes());
        out.extend_from_slice(bytes);
    }
    out
}

fn print_reply(
    corr: u32,
    role: u16,
    verb: u16,
    flags: u32,
    rc: u16,
    cps: &[(u16, &[u8])],
) -> Vec<u8> {
    let mut tpl = [0u8; 12];
    tpl[..2].copy_from_slice(&verb.to_be_bytes());
    tpl[2..6].copy_from_slice(&flags.to_be_bytes());
    tpl[6..8].copy_from_slice(&rc.to_be_bytes());
    wire_frame(0xe003, role | 0x8000, corr, &tpl, cps)
}

#[test]
fn host_api_all_fourteen_endpoints_end_to_end() {
    let web = dist();
    let (_s, state) = state_dir();
    let mut server = RunningServer::start(&ServerOptions {
        web_root: web.path().to_owned(),
        port: 0,
        state_dir: Some(state),
    })
    .unwrap();
    save_system(&server, "shared", None, "s1", "127.0.0.1", "plaintext");

    let creds = json!({ "user": "USER", "password": "PWD" });

    // 1. POST /api/host/attributes
    {
        let (signon_port, peer) = spawn_signon_server(1);
        let r = post_json(
            &server,
            "/api/host/attributes",
            None,
            &json!({
                "system": "s1",
                "selection": { "scope": "shared" },
                "ports": { "signon_port": signon_port }
            }),
        );
        assert_eq!(r.status, 200);
        assert_eq!(r.json()["server_version"], 0x0007_0501);
        assert_eq!(r.json()["password_level"], 2);
        peer.join().unwrap();
    }

    // 2. POST /api/host/signon/verify
    {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let signon_port = listener.local_addr().unwrap().port();
        let peer = thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            serve_signon_verify(&mut s, 0);
        });
        let r = post_json(
            &server,
            "/api/host/signon/verify",
            None,
            &json!({
                "system": "s1",
                "selection": { "scope": "shared" },
                "ports": { "signon_port": signon_port },
                "credentials": creds
            }),
        );
        assert_eq!(r.status, 200);
        let j = r.json();
        assert_eq!(j["authenticated"], true);
        assert_eq!(j["server_ccsid"], 37);
        assert_eq!(j["password_expiration_warning_days"], 14);
        assert_eq!(j["has_current_signon_date"], true);
        assert_eq!(j["has_last_signon_date"], true);
        assert_eq!(j["has_password_expiration_date"], true);
        peer.join().unwrap();
    }

    // 3. POST /api/host/command
    {
        let (signon_port, signon_peer) = spawn_signon_server(1);
        let svc = TcpListener::bind("127.0.0.1:0").unwrap();
        let svc_port = svc.local_addr().unwrap().port();
        let svc_peer = thread::spawn(move || {
            let (mut s, _) = svc.accept().unwrap();
            serve_service_bootstrap(&mut s, 0xe008);
            let a = read_frame(&mut s);
            s.write_all(&cmd_attrs_reply(frame_corr(&a))).unwrap();
            let c = read_frame(&mut s);
            assert_eq!(frame_id(&c), 0x1002);
            s.write_all(&wire_frame(0xe008, 0x8002, frame_corr(&c), &[0u8; 4], &[]))
                .unwrap();
            s.flush().unwrap();
            let _ = read_frame(&mut s);
        });
        let r = post_json(
            &server,
            "/api/host/command",
            None,
            &json!({
                "system": "s1",
                "selection": { "scope": "shared" },
                "ports": { "signon_port": signon_port, "service_port": svc_port },
                "credentials": creds,
                "command": "DSPLIBL"
            }),
        );
        assert_eq!(r.status, 200, "command failed: {:?}", r.json());
        assert_eq!(r.json()["return_code"], 0);
        assert_eq!(r.json()["disposition"], "ready");
        signon_peer.join().unwrap();
        svc_peer.join().unwrap();
    }

    // 4. POST /api/host/lists/objects
    {
        let (signon_port, signon_peer) = spawn_signon_server(1);
        let svc = TcpListener::bind("127.0.0.1:0").unwrap();
        let svc_port = svc.local_addr().unwrap().port();
        let svc_peer = thread::spawn(move || {
            let (mut s, _) = svc.accept().unwrap();
            let mut row = ebcdic37_padded("QGYCLST", 10);
            row.extend_from_slice(&ebcdic37_padded("QSYS", 10));
            row.extend_from_slice(&ebcdic37_padded("*PGM", 10));
            row.extend_from_slice(&[0xf0, 0, 0, 0, 0, 0]);
            serve_qgy_single_page(&mut s, row, 36, false);
        });
        let r = post_json(
            &server,
            "/api/host/lists/objects",
            None,
            &json!({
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
        assert_eq!(r.status, 200, "list_objects failed: {:?}", r.json());
        assert_eq!(r.json()["entries"][0]["name"], "QGYCLST");
        assert_eq!(r.json()["entries"][0]["library"], "QSYS");
        assert_eq!(r.json()["entries"][0]["object_type"], "PGM");
        assert_eq!(r.json()["cleanup"], "acknowledged");
        signon_peer.join().unwrap();
        svc_peer.join().unwrap();
    }

    // 5. POST /api/host/lists/users
    {
        let (signon_port, signon_peer) = spawn_signon_server(1);
        let svc = TcpListener::bind("127.0.0.1:0").unwrap();
        let svc_port = svc.local_addr().unwrap().port();
        let svc_peer = thread::spawn(move || {
            let (mut s, _) = svc.accept().unwrap();
            // AUTU0250 row (228 bytes): name[0..10], indicator[10]=0xf0(user), members[11]=0xf0, desc[12..62], pad[62..64], num_groups[64..68]=0, groups[68..228]
            let mut row = vec![0x40u8; 228];
            row[0..10].copy_from_slice(&ebcdic37_padded("ALICE", 10));
            row[10] = 0xf0;
            row[11] = 0xf0;
            row[12..62].copy_from_slice(&ebcdic37_padded("ALICE DESC", 50));
            row[64..68].copy_from_slice(&0i32.to_be_bytes());
            serve_qgy_single_page(&mut s, row, 228, false);
        });
        let r = post_json(
            &server,
            "/api/host/lists/users",
            None,
            &json!({
                "system": "s1",
                "selection": { "scope": "shared" },
                "ports": { "signon_port": signon_port, "service_port": svc_port },
                "credentials": creds,
                "name": "ALICE",
                "page_size": 1
            }),
        );
        assert_eq!(r.status, 200, "list_users failed: {:?}", r.json());
        assert_eq!(r.json()["entries"][0]["profile"], "ALICE");
        assert_eq!(r.json()["entries"][0]["kind"], "user");
        signon_peer.join().unwrap();
        svc_peer.join().unwrap();
    }

    // 6. POST /api/host/lists/jobs
    {
        let (signon_port, signon_peer) = spawn_signon_server(1);
        let svc = TcpListener::bind("127.0.0.1:0").unwrap();
        let svc_port = svc.local_addr().unwrap().port();
        let svc_peer = thread::spawn(move || {
            let (mut s, _) = svc.accept().unwrap();
            // OLJB0200 row (60 bytes): name[0..10], user[10..20], number[20..26], internal[26..42], status[42..52], type[52], subtype[53], reserved[54..56], info_status[56]=0x40, reserved[57..60]
            let mut row = vec![0x40u8; 60];
            row[0..10].copy_from_slice(&ebcdic37_padded("QZRCSRVS", 10));
            row[10..20].copy_from_slice(&ebcdic37_padded("QUSER", 10));
            row[20..26].copy_from_slice(&ebcdic37_padded("123456", 6));
            row[42..52].copy_from_slice(&ebcdic37_padded("*ACTIVE", 10));
            row[52] = 0xc9; // 'I' interactive
            row[53] = 0x40;
            row[56] = 0x40; // available
            serve_qgy_single_page(&mut s, row, 60, true);
        });
        let r = post_json(
            &server,
            "/api/host/lists/jobs",
            None,
            &json!({
                "system": "s1",
                "selection": { "scope": "shared" },
                "ports": { "signon_port": signon_port, "service_port": svc_port },
                "credentials": creds,
                "name": "QZRCSRVS",
                "page_size": 1
            }),
        );
        assert_eq!(r.status, 200, "list_jobs failed: {:?}", r.json());
        assert_eq!(r.json()["entries"][0]["name"], "QZRCSRVS");
        assert_eq!(r.json()["entries"][0]["number"], "123456");
        assert_eq!(r.json()["entries"][0]["status"], "active");
        signon_peer.join().unwrap();
        svc_peer.join().unwrap();
    }

    // 7. POST /api/host/lists/spools
    {
        let (signon_port, signon_peer) = spawn_signon_server(1);
        let svc = TcpListener::bind("127.0.0.1:0").unwrap();
        let svc_port = svc.local_addr().unwrap().port();
        let svc_peer = thread::spawn(move || {
            let (mut s, _) = svc.accept().unwrap();
            // OSPL0300 row (136 bytes)
            let mut row = vec![0u8; 136];
            for (from, to, text) in [
                (0, 10, "SPOOLJOB"),
                (10, 20, "TESTUSER"),
                (20, 26, "000123"),
                (26, 36, "QPRINT"),
                (44, 51, "1261101"),
                (51, 57, "012345"),
                (58, 68, "TESTSYS"),
                (68, 78, "REPORT"),
                (78, 88, "*STD"),
                (88, 98, "QPRINT"),
                (98, 108, "QUSRSYS"),
                (128, 129, "5"),
            ] {
                row[from..to].copy_from_slice(&ebcdic37_padded(text, to - from));
            }
            for (from, value) in [
                (36, 7i32),
                (40, 1i32), // Ready
                (112, 4i32),
                (116, 1024i32),
                (120, 2i32),
                (124, 1i32),
            ] {
                row[from..from + 4].copy_from_slice(&value.to_be_bytes());
            }
            serve_qgy_single_page(&mut s, row, 136, false);
        });
        let r = post_json(
            &server,
            "/api/host/lists/spools",
            None,
            &json!({
                "system": "s1",
                "selection": { "scope": "shared" },
                "ports": { "signon_port": signon_port, "service_port": svc_port },
                "credentials": creds,
                "user": "TESTUSER",
                "page_size": 1
            }),
        );
        assert_eq!(r.status, 200, "list_spools failed: {:?}", r.json());
        assert_eq!(r.json()["entries"][0]["name"], "QPRINT");
        assert_eq!(r.json()["entries"][0]["spool_number"], 7);
        assert_eq!(r.json()["entries"][0]["status"], "ready");
        signon_peer.join().unwrap();
        svc_peer.join().unwrap();
    }

    // 8. POST /api/host/sql/query
    {
        let (signon_port, signon_peer) = spawn_signon_server(1);
        let svc = TcpListener::bind("127.0.0.1:0").unwrap();
        let svc_port = svc.local_addr().unwrap().port();
        let svc_peer = thread::spawn(move || {
            let (mut s, _) = svc.accept().unwrap();
            serve_service_bootstrap(&mut s, 0xe004);
            let mut attrs = vec![0u8; 118];
            attrs[2..4].copy_from_slice(&5i16.to_be_bytes());
            attrs[6..8].copy_from_slice(&2i16.to_be_bytes());
            attrs[16..18].copy_from_slice(&0i16.to_be_bytes());
            attrs[21..23].copy_from_slice(&37u16.to_be_bytes());
            attrs[52..62].copy_from_slice(&ebcdic37_padded("V7R5M00005", 10));
            // 1: set attributes (0x1f80), 2: retrieve attributes (0x1f81)
            for expected_id in [0x1f80u16, 0x1f81u16] {
                let req = read_frame(&mut s);
                assert_eq!(frame_id(&req), expected_id);
                s.write_all(&db_reply(frame_corr(&req), 0, 0, &[(0x3804, &attrs)]))
                    .unwrap();
            }
            // 3: create RPB (0x1d00)
            let rpb = read_frame(&mut s);
            assert_eq!(frame_id(&rpb), 0x1d00);
            s.write_all(&db_reply(frame_corr(&rpb), 0, 0, &[])).unwrap();
            // 4: prepare (0x1803)
            let prep = read_frame(&mut s);
            assert_eq!(frame_id(&prep), 0x1803);
            let col_meta = db_int_col_meta();
            s.write_all(&db_reply(
                frame_corr(&prep),
                0,
                0,
                &[(0x380d, &[]), (0x380c, &col_meta)],
            ))
            .unwrap();
            // 5: execute/open (0x1804)
            let exec = read_frame(&mut s);
            assert_eq!(frame_id(&exec), 0x1804);
            let sqlca = db_sqlca(0, 0);
            s.write_all(&db_reply(
                frame_corr(&exec),
                0,
                0,
                &[(0x3807, &sqlca), (0x380c, &col_meta)],
            ))
            .unwrap();
            // 6: fetch (0x180b) -> 1 row with value 42 + end-of-block (class 1, code 700, SQLCA +100)
            let fetch = read_frame(&mut s);
            assert_eq!(frame_id(&fetch), 0x180b);
            let row = db_int_row(42);
            let mut end_sqlca = db_sqlca(0, 0);
            end_sqlca[12..16].copy_from_slice(&100i32.to_be_bytes());
            s.write_all(&db_reply(
                frame_corr(&fetch),
                1,
                100,
                &[(0x3807, &end_sqlca), (0x380e, &row)],
            ))
            .unwrap();
            // 7: close cursor (0x180a), 8: close RPB/desc, ...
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
        let r = post_json(
            &server,
            "/api/host/sql/query",
            None,
            &json!({
                "system": "s1",
                "selection": { "scope": "shared" },
                "ports": { "signon_port": signon_port, "service_port": svc_port },
                "credentials": creds,
                "sql": "VALUES 42"
            }),
        );
        assert_eq!(r.status, 200, "sql_query failed: {:?}", r.json());
        assert_eq!(r.json()["rows"], json!([[42]]));
        assert_eq!(r.json()["truncated"], false);
        signon_peer.join().unwrap();
        svc_peer.join().unwrap();
    }

    // 9. POST /api/host/ifs/list
    {
        let (signon_port, signon_peer) = spawn_signon_server(1);
        let svc = TcpListener::bind("127.0.0.1:0").unwrap();
        let svc_port = svc.local_addr().unwrap().port();
        let svc_peer = thread::spawn(move || {
            let (mut s, _) = svc.accept().unwrap();
            serve_service_bootstrap(&mut s, 0xe002);
            // Exchange attributes (0x0016)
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
            // List directory (0x000a)
            let l = read_frame(&mut s);
            let mut rtpl = vec![0u8; 93];
            rtpl[..2].copy_from_slice(&1u16.to_be_bytes());
            rtpl[34..36].copy_from_slice(&1u16.to_be_bytes()); // File
            rtpl[57..61].copy_from_slice(&[1, 2, 3, 4]);
            rtpl[61..69].copy_from_slice(&123i64.to_be_bytes());
            let name_u16: Vec<u8> = "hello.txt"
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
        let r = post_json(
            &server,
            "/api/host/ifs/list",
            None,
            &json!({
                "system": "s1",
                "selection": { "scope": "shared" },
                "ports": { "signon_port": signon_port, "service_port": svc_port },
                "credentials": creds,
                "path": "/home/alice"
            }),
        );
        assert_eq!(r.status, 200, "ifs_list failed: {:?}", r.json());
        assert_eq!(r.json()["entries"][0]["name"], "hello.txt");
        assert_eq!(r.json()["entries"][0]["kind"], "file");
        assert_eq!(r.json()["entries"][0]["size_bytes"], 123);
        signon_peer.join().unwrap();
        svc_peer.join().unwrap();
    }

    // 10. POST /api/host/ifs/read (bytes mode)
    {
        let (signon_port, signon_peer) = spawn_signon_server(1);
        let svc = TcpListener::bind("127.0.0.1:0").unwrap();
        let svc_port = svc.local_addr().unwrap().port();
        let svc_peer = thread::spawn(move || {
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
            // Open (id 2)
            let open = read_frame(&mut s);
            let mut otpl = vec![0u8; 77];
            otpl[2..6].copy_from_slice(&[0x31, 0x42, 0x53, 0x64]);
            otpl[69..77].copy_from_slice(&5u64.to_be_bytes());
            s.write_all(&wire_frame(0xe002, 0x8002, frame_corr(&open), &otpl, &[]))
                .unwrap();
            // Read (id 3) -> data + EOF (rc 20 on next read)
            let r1 = read_frame(&mut s);
            s.write_all(&wire_frame(
                0xe002,
                0x8003,
                frame_corr(&r1),
                &[0, 0, 0, 0],
                &[(5, b"hello")],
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
            // Close (id 9)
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
        let r = post_json(
            &server,
            "/api/host/ifs/read",
            None,
            &json!({
                "system": "s1",
                "selection": { "scope": "shared" },
                "ports": { "signon_port": signon_port, "service_port": svc_port },
                "credentials": creds,
                "path": "/home/alice/hello.txt",
                "mode": "bytes"
            }),
        );
        assert_eq!(r.status, 200, "ifs_read failed: {:?}", r.json());
        assert_eq!(r.json()["bytes_base64"], "aGVsbG8=");
        assert_eq!(r.json()["bytes_read"], 5);
        assert_eq!(r.json()["eof"], true);
        signon_peer.join().unwrap();
        svc_peer.join().unwrap();
    }

    // 10b. POST /api/host/ifs/read host refusal -> 422 HOST_REJECTED with host_return_code
    {
        let (signon_port, signon_peer) = spawn_signon_server(1);
        let svc = TcpListener::bind("127.0.0.1:0").unwrap();
        let svc_port = svc.local_addr().unwrap().port();
        let svc_peer = thread::spawn(move || {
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
            // rc = 2 (file not found)
            s.write_all(&wire_frame(
                0xe002,
                0x8001,
                frame_corr(&open),
                &[0, 0, 0, 2],
                &[],
            ))
            .unwrap();
            s.flush().unwrap();
        });
        let r = post_json(
            &server,
            "/api/host/ifs/read",
            None,
            &json!({
                "system": "s1",
                "selection": { "scope": "shared" },
                "ports": { "signon_port": signon_port, "service_port": svc_port },
                "credentials": creds,
                "path": "/home/alice/missing.txt",
                "mode": "bytes"
            }),
        );
        assert_eq!(r.status, 422);
        assert_eq!(r.json()["error"]["code"], "HOST_REJECTED");
        assert_eq!(r.json()["error"]["kind"], "host_refused");
        assert_eq!(r.json()["error"]["host_return_code"], 2);
        signon_peer.join().unwrap();
        svc_peer.join().unwrap();
    }

    // 11. POST /api/host/spool/read
    {
        let (signon_port, signon_peer) = spawn_signon_server(1);
        let svc = TcpListener::bind("127.0.0.1:0").unwrap();
        let svc_port = svc.local_addr().unwrap().port();
        let svc_peer = thread::spawn(move || {
            let (mut s, _) = svc.accept().unwrap();
            serve_service_bootstrap(&mut s, 0xe003);
            // Bootstrap: 1=CCSID, 2=Language (rc 28 unavailable), 3=ServerDetails
            let r1 = read_frame(&mut s);
            let ccsid_attrs = print_values(&[(138, 3, &37i32.to_be_bytes())]);
            s.write_all(&print_reply(
                frame_corr(&r1),
                8,
                15,
                0,
                0,
                &[(8, &ccsid_attrs)],
            ))
            .unwrap();
            let r2 = read_frame(&mut s);
            s.write_all(&print_reply(frame_corr(&r2), 8, 14, 0, 28, &[]))
                .unwrap();
            let r3 = read_frame(&mut s);
            let details = print_values(&[
                (59, 5, &ebcdic37_nul("QNPSERVS")),
                (60, 5, &ebcdic37_nul("000001")),
                (62, 5, &ebcdic37_nul("QUSER")),
                (141, 5, &ebcdic37_nul("V7R5M0")),
            ]);
            s.write_all(&print_reply(frame_corr(&r3), 8, 15, 0, 0, &[(8, &details)]))
                .unwrap();
            // 4: Spool open (verb 2)
            let r4 = read_frame(&mut s);
            s.write_all(&print_reply(
                frame_corr(&r4),
                1,
                2,
                0,
                0,
                &[(12, b"HANDLE01")],
            ))
            .unwrap();
            // 5: Spool attributes (verb 15)
            let r5 = read_frame(&mut s);
            let sattrs = print_values(&[
                (90, 5, &ebcdic37_nul("*SCS")),
                (125, 3, &4i32.to_be_bytes()),
                (334, 3, &37i32.to_be_bytes()),
            ]);
            s.write_all(&print_reply(frame_corr(&r5), 1, 15, 0, 0, &[(8, &sattrs)]))
                .unwrap();
            // 6: Spool read (data)
            let r6 = read_frame(&mut s);
            s.write_all(&print_reply(
                frame_corr(&r6),
                1,
                3,
                0x4000_0000,
                0,
                &[(9, &[0xc1, 0xc2, 0x0d, 0x25])],
            ))
            .unwrap();
            // 7: Spool read (EOF = rc 19)
            let r7 = read_frame(&mut s);
            s.write_all(&print_reply(frame_corr(&r7), 1, 3, 0x4000_0000, 19, &[]))
                .unwrap();
            // 8: Spool close
            let r8 = read_frame(&mut s);
            s.write_all(&print_reply(frame_corr(&r8), 1, 5, 0, 0, &[]))
                .unwrap();
            s.flush().unwrap();
        });
        let r = post_json(
            &server,
            "/api/host/spool/read",
            None,
            &json!({
                "system": "s1",
                "selection": { "scope": "shared" },
                "ports": { "signon_port": signon_port, "service_port": svc_port },
                "credentials": creds,
                "spool_name": "QPRINT",
                "spool_number": 7,
                "job_name": "SPOOLJOB",
                "job_user": "TESTUSER",
                "job_number": "000123",
                "system_name": "TESTSYS",
                "created_date": "1261101",
                "created_time": "012345"
            }),
        );
        assert_eq!(r.status, 200, "spool_read failed: {:?}", r.json());
        assert_eq!(r.json()["bytes_read"], 4);
        assert_eq!(r.json()["eof"], true);
        assert_eq!(r.json()["cleanup"], "acknowledged");
        signon_peer.join().unwrap();
        svc_peer.join().unwrap();
    }

    // 12. POST /api/host/dtaq/attributes
    {
        let (signon_port, signon_peer) = spawn_signon_server(1);
        let svc = TcpListener::bind("127.0.0.1:0").unwrap();
        let svc_port = svc.local_addr().unwrap().port();
        let svc_peer = thread::spawn(move || {
            let (mut s, _) = svc.accept().unwrap();
            serve_service_bootstrap(&mut s, 0xe007);
            let ex = read_frame(&mut s);
            s.write_all(&wire_frame(
                0xe007,
                0x8000,
                frame_corr(&ex),
                &[0xf0, 0, 0xe5, 0xf7, 0xd9, 0xf5, 0xd4, 0xf0, 0, 0],
                &[],
            ))
            .unwrap();
            let req = read_frame(&mut s);
            let mut body = [0x40u8; 61];
            body[2..6].copy_from_slice(&256u32.to_be_bytes());
            body[6] = 0xf1; // saves sender
            body[7] = 0xf0; // FIFO
            body[8..10].copy_from_slice(&0u16.to_be_bytes());
            body[10] = 0xf0;
            s.write_all(&wire_frame(0xe007, 0x8001, frame_corr(&req), &body, &[]))
                .unwrap();
            s.flush().unwrap();
        });
        let r = post_json(
            &server,
            "/api/host/dtaq/attributes",
            None,
            &json!({
                "system": "s1",
                "selection": { "scope": "shared" },
                "ports": { "signon_port": signon_port, "service_port": svc_port },
                "credentials": creds,
                "library": "LIB",
                "name": "QUEUE"
            }),
        );
        assert_eq!(r.status, 200, "dtaq_attributes failed: {:?}", r.json());
        assert_eq!(r.json()["max_entry_length"], 256);
        assert_eq!(r.json()["sequence"], "fifo");
        assert_eq!(r.json()["sender_id"], true);
        signon_peer.join().unwrap();
        svc_peer.join().unwrap();
    }

    // 13. POST /api/host/dtaq/send
    {
        let (signon_port, signon_peer) = spawn_signon_server(1);
        let svc = TcpListener::bind("127.0.0.1:0").unwrap();
        let svc_port = svc.local_addr().unwrap().port();
        let svc_peer = thread::spawn(move || {
            let (mut s, _) = svc.accept().unwrap();
            serve_service_bootstrap(&mut s, 0xe007);
            let ex = read_frame(&mut s);
            s.write_all(&wire_frame(
                0xe007,
                0x8000,
                frame_corr(&ex),
                &[0xf0, 0, 0xe5, 0xf7, 0xd9, 0xf5, 0xd4, 0xf0, 0, 0],
                &[],
            ))
            .unwrap();
            let req = read_frame(&mut s);
            s.write_all(&wire_frame(
                0xe007,
                0x8002,
                frame_corr(&req),
                &[0xf0, 0],
                &[],
            ))
            .unwrap();
            s.flush().unwrap();
        });
        let r = post_json(
            &server,
            "/api/host/dtaq/send",
            None,
            &json!({
                "system": "s1",
                "selection": { "scope": "shared" },
                "ports": { "signon_port": signon_port, "service_port": svc_port },
                "credentials": creds,
                "library": "LIB",
                "name": "QUEUE",
                "data_base64": "aGVsbG8="
            }),
        );
        assert_eq!(r.status, 200, "dtaq_send failed: {:?}", r.json());
        assert_eq!(r.json()["outcome"], "acknowledged");
        signon_peer.join().unwrap();
        svc_peer.join().unwrap();
    }

    // 14. POST /api/host/dtaq/receive
    {
        let (signon_port, signon_peer) = spawn_signon_server(1);
        let svc = TcpListener::bind("127.0.0.1:0").unwrap();
        let svc_port = svc.local_addr().unwrap().port();
        let svc_peer = thread::spawn(move || {
            let (mut s, _) = svc.accept().unwrap();
            serve_service_bootstrap(&mut s, 0xe007);
            let ex = read_frame(&mut s);
            s.write_all(&wire_frame(
                0xe007,
                0x8000,
                frame_corr(&ex),
                &[0xf0, 0, 0xe5, 0xf7, 0xd9, 0xf5, 0xd4, 0xf0, 0, 0],
                &[],
            ))
            .unwrap();
            let req = read_frame(&mut s);
            let mut tpl = [0x40u8; 38];
            tpl[0] = 0xf0; // unkeyed
            s.write_all(&wire_frame(
                0xe007,
                0x8003,
                frame_corr(&req),
                &tpl,
                &[(0x5001, b"world")],
            ))
            .unwrap();
            s.flush().unwrap();
        });
        let r = post_json(
            &server,
            "/api/host/dtaq/receive",
            None,
            &json!({
                "system": "s1",
                "selection": { "scope": "shared" },
                "ports": { "signon_port": signon_port, "service_port": svc_port },
                "credentials": creds,
                "library": "LIB",
                "name": "QUEUE",
                "peek": true
            }),
        );
        assert_eq!(r.status, 200, "dtaq_receive failed: {:?}", r.json());
        assert_eq!(r.json()["status"], "entry");
        assert_eq!(r.json()["data_base64"], "d29ybGQ=");
        signon_peer.join().unwrap();
        svc_peer.join().unwrap();
    }

    server.shutdown();
}
