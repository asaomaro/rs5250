//! Integration tests for `/api/settings/appearance`, `/api/macros`, and
//! `/api/terminals/{handle}/macro-step` (`T13.customization-linux`).

use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    io::{Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    path::PathBuf,
    sync::{Mutex, atomic::AtomicBool, mpsc},
    thread,
    time::{Duration, Instant},
};
use tempfile::TempDir;
use ts5250_server::{
    RunningServer, ServerOptions,
    settings::{Authentication, Identifier, initialize_accounts},
};

static ENV_LOCK: Mutex<()> = Mutex::new(());
const TEST_STATE_KEY_HEX: &str = "0102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f20";

struct StateKeyGuard;

impl StateKeyGuard {
    fn set(hex: Option<&str>) -> Self {
        match hex {
            Some(value) => unsafe { std::env::set_var("TS5250_STATE_KEY", value) },
            None => unsafe { std::env::remove_var("TS5250_STATE_KEY") },
        }
        Self
    }
}

impl Drop for StateKeyGuard {
    fn drop(&mut self) {
        unsafe { std::env::remove_var("TS5250_STATE_KEY") };
    }
}

fn dist() -> TempDir {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("index.html"), "<!doctype html><main/>").unwrap();
    root
}

fn state_dir() -> (TempDir, PathBuf) {
    let root = tempfile::tempdir().unwrap();
    let state = root.path().join("state");
    (root, state)
}

fn addr_of(server: &RunningServer) -> SocketAddr {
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

    fn cookie(&self) -> Option<String> {
        self.headers
            .get("set-cookie")
            .and_then(|v| v.split(';').next())
            .map(ToString::to_string)
    }
}

fn http_request(
    addr: SocketAddr,
    method: &str,
    path: &str,
    cookie: Option<&str>,
    body: Option<&Value>,
) -> Reply {
    let mut socket = TcpStream::connect_timeout(&addr, Duration::from_secs(3)).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let origin = format!("http://{addr}");
    let encoded = body
        .map(|v| serde_json::to_vec(v).unwrap())
        .unwrap_or_default();
    write!(
        socket,
        "{method} {path} HTTP/1.0\r\nHost: {addr}\r\nOrigin: {origin}\r\nConnection: close\r\n"
    )
    .unwrap();
    if let Some(cookie) = cookie {
        write!(socket, "Cookie: {cookie}\r\n").unwrap();
    }
    if body.is_some() {
        write!(
            socket,
            "Content-Type: application/json\r\nContent-Length: {}\r\n",
            encoded.len()
        )
        .unwrap();
    }
    write!(socket, "\r\n").unwrap();
    if !encoded.is_empty() {
        socket.write_all(&encoded).unwrap();
    }
    socket.flush().unwrap();

    let mut raw = Vec::new();
    socket.read_to_end(&mut raw).unwrap();
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("missing HTTP header separator");
    let head = String::from_utf8_lossy(&raw[..split]);
    let mut lines = head.lines();
    let status_line = lines.next().unwrap();
    let status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    let mut headers = BTreeMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }
    Reply {
        status,
        headers,
        body: raw[split + 4..].to_vec(),
    }
}

fn sign_in(addr: SocketAddr, id: &str, password: &str) -> String {
    let reply = http_request(
        addr,
        "POST",
        "/api/access/sessions",
        None,
        Some(&json!({ "id": id, "password": password })),
    );
    assert_eq!(
        reply.status,
        201,
        "sign_in failed: {:?}",
        String::from_utf8_lossy(&reply.body)
    );
    reply.cookie().expect("missing session cookie")
}

fn create_user(addr: SocketAddr, admin_cookie: &str, id: &str, password: &str) {
    let reply = http_request(
        addr,
        "POST",
        "/api/accounts",
        Some(admin_cookie),
        Some(&json!({ "id": id, "role": "user", "password": password })),
    );
    assert_eq!(
        reply.status,
        200,
        "create_user failed: {:?}",
        String::from_utf8_lossy(&reply.body)
    );
}

fn sample_macro_form(name: &str, secret_value: Option<&str>) -> Value {
    let mut step = json!({
        "screen": {
            "rows": 24,
            "cols": 80,
            "targets": [
                { "field": 0, "row": 4, "col": 10, "len": 6 },
                { "field": 1, "row": 6, "col": 10, "len": 6 }
            ]
        },
        "fields": [{ "field": 0, "value": "USER01" }],
        "key": "Enter",
        "cursor": { "row": 4, "col": 10 }
    });
    if let Some(secret) = secret_value {
        step["plainSecrets"] = json!([{ "field": 1, "value": secret }]);
    }
    json!({
        "name": name,
        "steps": [step]
    })
}

// ---------------------------------------------------------------------------
// Synthetic TN5250 loopback peer helpers
// ---------------------------------------------------------------------------

fn tn5250_negotiate(stream: &mut TcpStream) {
    stream.write_all(&[255, 253, 24]).unwrap();
    let mut buf = [0u8; 256];
    let _ = stream.read(&mut buf).unwrap();
    stream.write_all(&[255, 250, 24, 1, 255, 240]).unwrap();
    let _ = stream.read(&mut buf).unwrap();
    stream
        .write_all(&[255, 253, 19, 255, 251, 19, 255, 253, 0, 255, 251, 0])
        .unwrap();
    let _ = stream.read(&mut buf).unwrap();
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
    let mut acc = Vec::new();
    let mut buf = [0u8; 256];
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                acc.extend_from_slice(&buf[..n]);
                if acc.windows(2).any(|w| w == [0xff, 0xef]) {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    acc
}

// ---------------------------------------------------------------------------
// Test 1: Appearance API (local, authenticated isolation, validation, restart)
// ---------------------------------------------------------------------------

#[test]
fn appearance_api_enforces_scope_validation_and_restart_persistence() {
    let _env_guard = ENV_LOCK.lock().unwrap();
    let _key_guard = StateKeyGuard::set(None);
    let assets = dist();
    let (_root, state) = state_dir();
    let opts = ServerOptions {
        web_root: assets.path().to_path_buf(),
        port: 0,
        state_dir: Some(state.clone()),
    };

    // Local mode: default, update, preserve font_points on omit, reject out-of-range, restart
    let server = RunningServer::start(&opts).unwrap();
    let addr = addr_of(&server);
    let initial = http_request(addr, "GET", "/api/settings/appearance", None, None);
    assert_eq!(initial.status, 200);
    assert_eq!(
        initial.json(),
        json!({ "theme": "system", "font_points": 12 })
    );

    let updated = http_request(
        addr,
        "PUT",
        "/api/settings/appearance",
        None,
        Some(&json!({ "theme": "dark", "font_points": 16 })),
    );
    assert_eq!(updated.status, 200);
    assert_eq!(
        updated.json(),
        json!({ "theme": "dark", "font_points": 16 })
    );

    // Omitting font_points preserves existing value (16)
    let theme_only = http_request(
        addr,
        "PUT",
        "/api/settings/appearance",
        None,
        Some(&json!({ "theme": "light" })),
    );
    assert_eq!(theme_only.status, 200);
    assert_eq!(
        theme_only.json(),
        json!({ "theme": "light", "font_points": 16 })
    );

    // Out-of-range font_points rejected with 400
    let too_small = http_request(
        addr,
        "PUT",
        "/api/settings/appearance",
        None,
        Some(&json!({ "theme": "dark", "font_points": 7 })),
    );
    assert_eq!(too_small.status, 400);
    let too_large = http_request(
        addr,
        "PUT",
        "/api/settings/appearance",
        None,
        Some(&json!({ "theme": "dark", "font_points": 49 })),
    );
    assert_eq!(too_large.status, 400);
    drop(server);

    // Restart server and verify persistence
    let restarted = RunningServer::start(&opts).unwrap();
    let after = http_request(
        addr_of(&restarted),
        "GET",
        "/api/settings/appearance",
        None,
        None,
    );
    assert_eq!(after.status, 200);
    assert_eq!(after.json(), json!({ "theme": "light", "font_points": 16 }));
    drop(restarted);

    // Authenticated mode: unauthenticated rejected; admin & user isolated
    let (_auth_root, auth_state) = state_dir();
    initialize_accounts(
        &auth_state,
        Identifier::new("admin").unwrap(),
        &b"AdminPassword123!"[..],
    )
    .unwrap();
    let auth_opts = ServerOptions {
        web_root: assets.path().to_path_buf(),
        port: 0,
        state_dir: Some(auth_state),
    };
    let cancel = AtomicBool::new(false);
    let auth_server =
        RunningServer::start_with_access(&auth_opts, Authentication::Authenticated, None, &cancel)
            .unwrap();
    let auth_addr = addr_of(&auth_server);

    let unauth = http_request(auth_addr, "GET", "/api/settings/appearance", None, None);
    assert_eq!(unauth.status, 401);

    let admin_cookie = sign_in(auth_addr, "admin", "AdminPassword123!");
    create_user(auth_addr, &admin_cookie, "alice", "AlicePassword123!");
    let alice_cookie = sign_in(auth_addr, "alice", "AlicePassword123!");

    let admin_put = http_request(
        auth_addr,
        "PUT",
        "/api/settings/appearance",
        Some(&admin_cookie),
        Some(&json!({ "theme": "dark", "font_points": 20 })),
    );
    assert_eq!(admin_put.status, 200);

    let alice_get = http_request(
        auth_addr,
        "GET",
        "/api/settings/appearance",
        Some(&alice_cookie),
        None,
    );
    assert_eq!(alice_get.status, 200);
    assert_eq!(
        alice_get.json(),
        json!({ "theme": "system", "font_points": 12 })
    );
}

// ---------------------------------------------------------------------------
// Test 2: Macros API CRUD, encryption, secrecy, owner isolation, no-key fail-closed
// ---------------------------------------------------------------------------

#[test]
fn macros_api_crud_encryption_secrecy_isolation_and_no_key_fail_closed() {
    let _env_guard = ENV_LOCK.lock().unwrap();
    let assets = dist();

    // Part A: No state key -> non-secret macros succeed (canStoreSecrets=false), secret macros fail-closed (409 MISSING_KEY)
    {
        let _key_guard = StateKeyGuard::set(None);
        let (_root, state) = state_dir();
        let opts = ServerOptions {
            web_root: assets.path().to_path_buf(),
            port: 0,
            state_dir: Some(state),
        };
        let server = RunningServer::start(&opts).unwrap();
        let addr = addr_of(&server);
        let listed = http_request(addr, "GET", "/api/macros", None, None);
        assert_eq!(listed.status, 200);
        assert_eq!(
            listed.json(),
            json!({ "macros": [], "canStoreSecrets": false })
        );
        let created_plain = http_request(
            addr,
            "POST",
            "/api/macros",
            None,
            Some(&sample_macro_form("NoKeyMacro", None)),
        );
        assert_eq!(created_plain.status, 201);
        let listed_after = http_request(addr, "GET", "/api/macros", None, None);
        assert_eq!(listed_after.status, 200);
        assert_eq!(listed_after.json()["canStoreSecrets"], false);
        assert_eq!(listed_after.json()["macros"].as_array().unwrap().len(), 1);
        let created_secret = http_request(
            addr,
            "POST",
            "/api/macros",
            None,
            Some(&sample_macro_form("NoKeySecretMacro", Some("S3CR3T"))),
        );
        assert_eq!(created_secret.status, 409);
        assert_eq!(created_secret.json()["code"], "MISSING_KEY");
    }

    // Part B: With state key + authenticated multi-user isolation
    {
        let _key_guard = StateKeyGuard::set(Some(TEST_STATE_KEY_HEX));
        let (_root, state) = state_dir();
        initialize_accounts(
            &state,
            Identifier::new("admin").unwrap(),
            &b"AdminPassword123!"[..],
        )
        .unwrap();
        let opts = ServerOptions {
            web_root: assets.path().to_path_buf(),
            port: 0,
            state_dir: Some(state.clone()),
        };
        let cancel = AtomicBool::new(false);
        let server =
            RunningServer::start_with_access(&opts, Authentication::Authenticated, None, &cancel)
                .unwrap();
        let addr = addr_of(&server);

        let admin_cookie = sign_in(addr, "admin", "AdminPassword123!");
        create_user(addr, &admin_cookie, "alice", "AlicePassword123!");
        create_user(addr, &admin_cookie, "bob", "BobPassword123!");
        let alice_cookie = sign_in(addr, "alice", "AlicePassword123!");
        let bob_cookie = sign_in(addr, "bob", "BobPassword123!");

        let secret = "S3CR3T_PW_99";
        let created = http_request(
            addr,
            "POST",
            "/api/macros",
            Some(&alice_cookie),
            Some(&sample_macro_form("Signon", Some(secret))),
        );
        assert_eq!(created.status, 201);
        let created_text = String::from_utf8_lossy(&created.body);
        assert!(
            !created_text.contains(secret),
            "secret leaked in POST response"
        );
        let created_json = created.json();
        let macro_id = created_json["macro"]["id"].as_str().unwrap().to_string();
        assert_eq!(created_json["macro"]["name"], "Signon");
        assert_eq!(created_json["macro"]["hasSecret"], true);
        assert_eq!(
            created_json["macro"]["steps"][0]["secretFields"],
            json!([1])
        );

        // Disk file must NOT contain plaintext secret
        let disk_bytes = fs::read(state.join("personal-state.json")).unwrap();
        assert!(
            !disk_bytes
                .windows(secret.len())
                .any(|w| w == secret.as_bytes()),
            "plaintext secret leaked to personal-state.json"
        );

        // Alice sees it (without secret), Bob & Admin do NOT
        let alice_list = http_request(addr, "GET", "/api/macros", Some(&alice_cookie), None);
        assert_eq!(alice_list.status, 200);
        assert!(!String::from_utf8_lossy(&alice_list.body).contains(secret));
        assert_eq!(alice_list.json()["macros"].as_array().unwrap().len(), 1);

        let bob_list = http_request(addr, "GET", "/api/macros", Some(&bob_cookie), None);
        assert_eq!(bob_list.status, 200);
        assert_eq!(bob_list.json()["macros"].as_array().unwrap().len(), 0);

        // Bob cannot rename or delete Alice's macro
        let bob_rename = http_request(
            addr,
            "PUT",
            &format!("/api/macros/{macro_id}"),
            Some(&bob_cookie),
            Some(&json!({ "name": "Hijack" })),
        );
        assert_eq!(bob_rename.status, 404);
        let bob_delete = http_request(
            addr,
            "DELETE",
            &format!("/api/macros/{macro_id}"),
            Some(&bob_cookie),
            None,
        );
        assert_eq!(bob_delete.status, 404);

        // Alice renames macro -> hasSecret preserved, secret still not leaked
        let renamed = http_request(
            addr,
            "PUT",
            &format!("/api/macros/{macro_id}"),
            Some(&alice_cookie),
            Some(&json!({ "name": "Signon Renamed" })),
        );
        assert_eq!(renamed.status, 200);
        assert!(!String::from_utf8_lossy(&renamed.body).contains(secret));
        assert_eq!(renamed.json()["macro"]["name"], "Signon Renamed");
        assert_eq!(renamed.json()["macro"]["hasSecret"], true);
        drop(server);

        // Restart server -> Alice's macro persists
        let restarted =
            RunningServer::start_with_access(&opts, Authentication::Authenticated, None, &cancel)
                .unwrap();
        let addr2 = addr_of(&restarted);
        let alice_cookie2 = sign_in(addr2, "alice", "AlicePassword123!");
        let after = http_request(addr2, "GET", "/api/macros", Some(&alice_cookie2), None);
        assert_eq!(after.status, 200);
        assert_eq!(after.json()["macros"][0]["name"], "Signon Renamed");
        assert_eq!(after.json()["macros"][0]["hasSecret"], true);

        // Delete macro -> 204 and empty list
        let deleted = http_request(
            addr2,
            "DELETE",
            &format!("/api/macros/{macro_id}"),
            Some(&alice_cookie2),
            None,
        );
        assert_eq!(deleted.status, 204);
        let empty = http_request(addr2, "GET", "/api/macros", Some(&alice_cookie2), None);
        assert_eq!(empty.json()["macros"].as_array().unwrap().len(), 0);
    }
}

// ---------------------------------------------------------------------------
// Test 3: POST /api/terminals/{handle}/macro-step secret injection + authZ
// ---------------------------------------------------------------------------

#[test]
fn macro_step_resolves_server_secrets_into_tn5250_and_rejects_unauthorized() {
    let _env_guard = ENV_LOCK.lock().unwrap();
    let _key_guard = StateKeyGuard::set(Some(TEST_STATE_KEY_HEX));

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let tn_port = listener.local_addr().unwrap().port();
    let (inbound_tx, inbound_rx) = mpsc::channel::<Vec<u8>>();
    let peer = thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        tn5250_negotiate(&mut s);
        // WTD: normal field at (4,10) len 6 (0x20), hidden field at (6,10) len 6 (0x27), IC at (4,10)
        tn5250_send_record(
            &mut s,
            &[
                4, 0x11, 0, 8, 0x11, 1, 1, 0xc1, 0x11, 4, 9, 0x1d, 0x48, 0, 0x20, 0, 6, 0x11, 6, 9,
                0x1d, 0x48, 0, 0x27, 0, 6, 0x13, 4, 10,
            ],
        );
        // Read MDT
        tn5250_send_record(&mut s, &[4, 0x52, 0, 0]);
        let inbound = tn5250_read_record(&mut s);
        let _ = inbound_tx.send(inbound);
        let mut buf = [0u8; 64];
        let _ = s.read(&mut buf);
    });

    let assets = dist();
    let (_root, state) = state_dir();
    initialize_accounts(
        &state,
        Identifier::new("admin").unwrap(),
        &b"AdminPassword123!"[..],
    )
    .unwrap();

    let opts = ServerOptions {
        web_root: assets.path().to_path_buf(),
        port: 0,
        state_dir: Some(state),
    };
    let cancel = AtomicBool::new(false);
    let server =
        RunningServer::start_with_access(&opts, Authentication::Authenticated, None, &cancel)
            .unwrap();
    let addr = addr_of(&server);

    let admin_cookie = sign_in(addr, "admin", "AdminPassword123!");
    create_user(addr, &admin_cookie, "alice", "AlicePassword123!");
    create_user(addr, &admin_cookie, "bob", "BobPassword123!");
    let alice_cookie = sign_in(addr, "alice", "AlicePassword123!");
    let bob_cookie = sign_in(addr, "bob", "BobPassword123!");

    // Alice saves her personal display session pointing to the synthetic TN5250 peer
    let settings_get = http_request(addr, "GET", "/api/settings", Some(&alice_cookie), None);
    assert_eq!(settings_get.status, 200);
    let settings_ver = settings_get.json()["version"].as_str().unwrap().to_string();
    let settings_put = http_request(
        addr,
        "PUT",
        "/api/settings",
        Some(&alice_cookie),
        Some(&json!({
            "version": settings_ver,
            "configuration": {
                "systems": [{
                    "id": "sys1",
                    "label": "Sys1",
                    "endpoint": { "host": "127.0.0.1", "port": tn_port, "security": "plaintext" }
                }],
                "sessions": [{
                    "id": "disp1",
                    "label": "Disp1",
                    "system": "sys1",
                    "kind": "display",
                    "ccsid": null,
                    "device": null
                }]
            }
        })),
    );
    assert_eq!(
        settings_put.status,
        200,
        "PUT /api/settings failed: {:?}",
        String::from_utf8_lossy(&settings_put.body)
    );

    // Alice saves a macro with secret "PW1234"
    let created = http_request(
        addr,
        "POST",
        "/api/macros",
        Some(&alice_cookie),
        Some(&sample_macro_form("Login", Some("PW1234"))),
    );
    assert_eq!(created.status, 201);
    let macro_id = created.json()["macro"]["id"].as_str().unwrap().to_string();

    // Alice opens display terminal
    let started = http_request(
        addr,
        "POST",
        "/api/terminals",
        Some(&alice_cookie),
        Some(&json!({ "session": "disp1" })),
    );
    assert_eq!(started.status, 202);
    let handle = started.json()["handle"].as_str().unwrap().to_string();

    // Poll until screen is open and has fields
    let version = {
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut found = None;
        while Instant::now() < deadline {
            let snap = http_request(
                addr,
                "GET",
                &format!("/api/terminals/{handle}"),
                Some(&alice_cookie),
                None,
            );
            if snap.status == 200 {
                let body = snap.json();
                if body["state"] == "open"
                    && body["view"]["fields"]
                        .as_array()
                        .is_some_and(|f| f.len() == 2)
                {
                    found = body["view"]["version"].as_str().map(ToString::to_string);
                    break;
                }
            }
            thread::sleep(Duration::from_millis(25));
        }
        found.expect("terminal did not become open with 2 fields")
    };

    let normal_start = (4 - 1) * 80 + (10 - 1); // 249
    let secret_start = (6 - 1) * 80 + (10 - 1); // 409
    let valid_step = json!({
        "version": version,
        "aid": "Enter",
        "cursor": normal_start,
        "fields": [
            {
                "draft": {
                    "start": normal_start,
                    "length": 6,
                    "edits": [
                        { "offset": 0, "value": { "kind": "character", "character": "U" } },
                        { "offset": 1, "value": { "kind": "character", "character": "S" } },
                        { "offset": 2, "value": { "kind": "character", "character": "E" } },
                        { "offset": 3, "value": { "kind": "character", "character": "R" } },
                        { "offset": 4, "value": { "kind": "character", "character": "0" } },
                        { "offset": 5, "value": { "kind": "character", "character": "1" } }
                    ]
                }
            },
            {
                "secret": {
                    "start": secret_start,
                    "length": 6,
                    "macroId": macro_id,
                    "step": 0,
                    "field": 1
                }
            }
        ]
    });

    // Unauthenticated rejected (401)
    let unauth = http_request(
        addr,
        "POST",
        &format!("/api/terminals/{handle}/macro-step"),
        None,
        Some(&valid_step),
    );
    assert_eq!(unauth.status, 401);

    // Bob rejected on Alice's terminal handle (403/404)
    let bob_step = http_request(
        addr,
        "POST",
        &format!("/api/terminals/{handle}/macro-step"),
        Some(&bob_cookie),
        Some(&valid_step),
    );
    assert!(
        bob_step.status == 403 || bob_step.status == 404,
        "expected 403/404 for cross-user terminal handle, got {}",
        bob_step.status
    );

    // Nonexistent macroId rejected (404)
    let mut bad_macro = valid_step.clone();
    bad_macro["fields"][1]["secret"]["macroId"] = json!("m-0000000000000000");
    let missing_macro = http_request(
        addr,
        "POST",
        &format!("/api/terminals/{handle}/macro-step"),
        Some(&alice_cookie),
        Some(&bad_macro),
    );
    assert_eq!(missing_macro.status, 404);

    // Duplicate/overlapping start rejected (400)
    let dup_start = json!({
        "version": version,
        "aid": "Enter",
        "cursor": normal_start,
        "fields": [
            { "secret": { "start": normal_start, "length": 6, "macroId": macro_id, "step": 0, "field": 1 } },
            { "secret": { "start": normal_start, "length": 6, "macroId": macro_id, "step": 0, "field": 1 } }
        ]
    });
    let overlap = http_request(
        addr,
        "POST",
        &format!("/api/terminals/{handle}/macro-step"),
        Some(&alice_cookie),
        Some(&dup_start),
    );
    assert_eq!(overlap.status, 400);

    // Valid step succeeds, does NOT echo secret in response, and delivers both fields + Enter AID to host
    let ok = http_request(
        addr,
        "POST",
        &format!("/api/terminals/{handle}/macro-step"),
        Some(&alice_cookie),
        Some(&valid_step),
    );
    assert_eq!(
        ok.status,
        200,
        "macro-step failed: {:?}",
        String::from_utf8_lossy(&ok.body)
    );
    assert!(
        !String::from_utf8_lossy(&ok.body).contains("PW1234"),
        "secret leaked in macro-step response"
    );

    let inbound = inbound_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    // Enter AID = 0xF1; EBCDIC "USER01" = E4 E2 C5 D9 F0 F1; EBCDIC "PW1234" = D7 E6 F1 F2 F3 F4
    assert!(inbound.contains(&0xf1), "expected Enter AID 0xF1");
    assert!(
        inbound
            .windows(6)
            .any(|w| w == [0xe4, 0xe2, 0xc5, 0xd9, 0xf0, 0xf1]),
        "expected EBCDIC USER01 in host record: {inbound:02x?}"
    );
    assert!(
        inbound
            .windows(6)
            .any(|w| w == [0xd7, 0xe6, 0xf1, 0xf2, 0xf3, 0xf4]),
        "expected server-decrypted EBCDIC PW1234 in host record: {inbound:02x?}"
    );

    let _ = http_request(
        addr,
        "DELETE",
        &format!("/api/terminals/{handle}"),
        Some(&alice_cookie),
        None,
    );
    peer.join().unwrap();
}
