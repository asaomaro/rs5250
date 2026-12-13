//! Integration tests for `POST /api/hllapi` (`T13.hllapi`).
//!
//! Verifies authentication & ownership isolation, masked screen copy (`COPY_PS`, `COPY_PS_TO_STR`),
//! session query/status, cursor get/set, `SEND_KEY` with mnemonics (`@E`) reaching a synthetic
//! TN5250 host, `WAIT`, unknown function rejection (`rc=10`), `DISCONNECT_PS`, and `RESET_SYSTEM`.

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
    bearer: Option<&str>,
    body: Option<&[u8]>,
) -> Reply {
    let mut stream = TcpStream::connect(addr).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let payload = body.unwrap_or(&[]);
    let mut req = format!(
        "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nOrigin: http://{addr}\r\nConnection: close\r\n"
    );
    if let Some(c) = cookie {
        req.push_str(&format!("Cookie: {c}\r\n"));
    }
    if let Some(t) = bearer {
        req.push_str(&format!("Authorization: Bearer {t}\r\n"));
    }
    if body.is_some() {
        req.push_str(&format!(
            "Content-Type: application/json\r\nContent-Length: {}\r\n",
            payload.len()
        ));
    }
    req.push_str("\r\n");
    stream.write_all(req.as_bytes()).unwrap();
    if !payload.is_empty() {
        stream.write_all(payload).unwrap();
    }
    stream.flush().unwrap();

    let mut raw = Vec::new();
    let _ = stream.read_to_end(&mut raw);
    let sep = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("missing HTTP header separator");
    let head = String::from_utf8_lossy(&raw[..sep]);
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
        body: raw[sep + 4..].to_vec(),
    }
}

fn sign_in(addr: SocketAddr, user: &str, password: &str) -> String {
    let body = serde_json::to_vec(&json!({ "id": user, "password": password })).unwrap();
    let reply = http_request(addr, "POST", "/api/access/sessions", None, None, Some(&body));
    assert_eq!(
        reply.status,
        201,
        "sign-in failed for {user}: {:?}",
        String::from_utf8_lossy(&reply.body)
    );
    reply.cookie().expect("missing session cookie")
}

fn mint_token(addr: SocketAddr, admin_cookie: &str, user: &str) -> String {
    let reply = http_request(
        addr,
        "POST",
        &format!("/api/accounts/{user}/bearer"),
        Some(admin_cookie),
        None,
        None,
    );
    assert_eq!(
        reply.status,
        200,
        "mint_token failed: {:?}",
        String::from_utf8_lossy(&reply.body)
    );
    reply.json()["bearer"].as_str().unwrap().to_string()
}

fn create_user(addr: SocketAddr, admin_cookie: &str, user: &str, password: &str) {
    let body = serde_json::to_vec(&json!({
        "id": user,
        "password": password,
        "role": "user"
    }))
    .unwrap();
    let reply = http_request(
        addr,
        "POST",
        "/api/accounts",
        Some(admin_cookie),
        None,
        Some(&body),
    );
    assert_eq!(
        reply.status,
        200,
        "create_user failed: {:?}",
        String::from_utf8_lossy(&reply.body)
    );
}

fn b64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    let mut chunks = input.chunks_exact(3);
    for c in &mut chunks {
        let n = ((c[0] as u32) << 16) | ((c[1] as u32) << 8) | (c[2] as u32);
        out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 6) & 0x3f) as usize] as char);
        out.push(TABLE[(n & 0x3f) as usize] as char);
    }
    match chunks.remainder() {
        [a] => {
            let n = (*a as u32) << 16;
            out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
            out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
            out.push('=');
            out.push('=');
        }
        [a, b] => {
            let n = ((*a as u32) << 16) | ((*b as u32) << 8);
            out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
            out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
            out.push(TABLE[((n >> 6) & 0x3f) as usize] as char);
            out.push('=');
        }
        _ => {}
    }
    out
}

fn b64_decode(input: &str) -> Vec<u8> {
    fn v(b: u8) -> u8 {
        match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => panic!("bad b64 byte {b}"),
        }
    }
    let bytes = input.as_bytes();
    let mut out = Vec::new();
    for c in bytes.chunks_exact(4) {
        let a = v(c[0]);
        let b = v(c[1]);
        if c[2] == b'=' {
            out.push((a << 2) | (b >> 4));
        } else if c[3] == b'=' {
            let x = v(c[2]);
            out.push((a << 2) | (b >> 4));
            out.push((b << 4) | (x >> 2));
        } else {
            let x = v(c[2]);
            let d = v(c[3]);
            out.push((a << 2) | (b >> 4));
            out.push((b << 4) | (x >> 2));
            out.push((x << 6) | d);
        }
    }
    out
}

fn call_hllapi(
    addr: SocketAddr,
    bearer: Option<&str>,
    function: i32,
    data: &[u8],
    length: i32,
    pos: i32,
) -> Reply {
    let body = serde_json::to_vec(&json!({
        "function": function,
        "dataB64": b64_encode(data),
        "length": length,
        "pos": pos
    }))
    .unwrap();
    http_request(addr, "POST", "/api/hllapi", None, bearer, Some(&body))
}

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

#[test]
fn hllapi_auth_isolation_masked_read_send_key_and_disconnect() {
    let _env_guard = ENV_LOCK.lock().unwrap();
    let _key_guard = StateKeyGuard::set(Some(TEST_STATE_KEY_HEX));

    let assets = dist();
    let (_root, state) = state_dir();
    initialize_accounts(
        &state,
        Identifier::new("testadmin").unwrap(),
        &b"AdminPassphrase123!"[..],
    )
    .unwrap();

    // Start synthetic TN5250 host with visible label "SIGNON", editable field at (5,11) len 6,
    // and non-display password field (attr 0x27) at (7,11) pre-filled with "SECRET" (EBCDIC).
    let host_listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let host_port = host_listener.local_addr().unwrap().port();
    let (aid_tx, aid_rx) = mpsc::channel::<Vec<u8>>();
    let host_thread = thread::spawn(move || {
        let (mut stream, _) = host_listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        tn5250_negotiate(&mut stream);

        // ESC (0x04), Clear Unit (0x40), ESC (0x04), Write To Display (0x11), CC1=0x00, CC2=0x18
        // SBA (2, 10): "SIGNON" (EBCDIC: 0xE2, 0xC9, 0xC7, 0xD5, 0xD6, 0xD5)
        // SBA (5, 10): SF FFW=0x4000, attr=0x20 (normal), len=6 -> field starts at (row 5, col 11) (1-based pos = 4*80 + 11 = 331)
        // SBA (7, 10): SF FFW=0x4000, attr=0x27 (non-display), len=6 + "SECRET" (0xE2,0xC5,0xC3,0xD9,0xC5,0xE3)
        // IC (5, 11)
        let wtd: Vec<u8> = vec![
            0x04, 0x40, 0x04, 0x11, 0x00, 0x08, // Clear + WTD
            0x11, 2, 10, 0xE2, 0xC9, 0xC7, 0xD5, 0xD6, 0xD5, // "SIGNON"
            0x11, 5, 10, 0x1D, 0x40, 0x00, 0x20, 0x00, 0x06, // Visible input field at (5,11) len 6
            0x11, 7, 10, 0x1D, 0x40, 0x00, 0x27, 0x00, 0x06, // Hidden password field at (7,11) len 6
            0xE2, 0xC5, 0xC3, 0xD9, 0xC5, 0xE3, // "SECRET" in hidden field
            0x13, 5, 11, // IC (5,11)
        ];
        tn5250_send_record(&mut stream, &wtd);
        // Read MDT Fields (unlocks keyboard and invites AID)
        tn5250_send_record(&mut stream, &[0x04, 0x52, 0x00, 0x00]);

        // Keep reading records until Enter AID (0xF1) arrives, then keep socket open briefly
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            let reply = tn5250_read_record(&mut stream);
            if reply.contains(&0xF1) {
                let _ = aid_tx.send(reply);
                break;
            }
            if reply.is_empty() {
                break;
            }
        }
        let mut drain = [0u8; 64];
        let _ = stream.read(&mut drain);
    });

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

    let admin_cookie = sign_in(addr, "testadmin", "AdminPassphrase123!");
    create_user(addr, &admin_cookie, "alice", "AlicePassphrase123!");
    create_user(addr, &admin_cookie, "bob", "BobPassphrase1234!");

    let alice_cookie = sign_in(addr, "alice", "AlicePassphrase123!");
    let alice_token = mint_token(addr, &admin_cookie, "alice");
    let bob_token = mint_token(addr, &admin_cookie, "bob");

    // Save Alice's personal TN5250 display session pointing to the synthetic peer
    let settings_get = http_request(addr, "GET", "/api/settings", Some(&alice_cookie), None, None);
    assert_eq!(settings_get.status, 200);
    let settings_ver = settings_get.json()["version"].as_str().unwrap().to_string();
    let settings_body = serde_json::to_vec(&json!({
        "version": settings_ver,
        "configuration": {
            "systems": [{
                "id": "sys1",
                "label": "Sys1",
                "endpoint": { "host": "127.0.0.1", "port": host_port, "security": "plaintext" }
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
    }))
    .unwrap();
    let created = http_request(
        addr,
        "PUT",
        "/api/settings",
        Some(&alice_cookie),
        None,
        Some(&settings_body),
    );
    assert_eq!(
        created.status,
        200,
        "PUT /api/settings failed: {:?}",
        String::from_utf8_lossy(&created.body)
    );

    // Start TN5250 display session as alice
    let start_body = serde_json::to_vec(&json!({ "session": "disp1" })).unwrap();
    let started = http_request(
        addr,
        "POST",
        "/api/terminals",
        Some(&alice_cookie),
        None,
        Some(&start_body),
    );
    assert_eq!(
        started.status,
        202,
        "start terminal failed: {:?}",
        String::from_utf8_lossy(&started.body)
    );
    let handle = started.json()["handle"].as_str().unwrap().to_string();

    // Wait until the synthetic screen is published
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let snap = http_request(
            addr,
            "GET",
            &format!("/api/terminals/{handle}"),
            Some(&alice_cookie),
            None,
            None,
        );
        if snap.status == 200 && snap.json().get("view").is_some_and(|v| !v.is_null()) {
            break;
        }
        assert!(Instant::now() < deadline, "timed out waiting for TN5250 screen");
        thread::sleep(Duration::from_millis(50));
    }

    // 1. Unauthenticated request -> HTTP 401
    let unauth = call_hllapi(addr, None, 10, &[], 0, 0);
    assert_eq!(unauth.status, 401);

    // 2. Bob cannot see Alice's session or connect to 'A'
    let bob_sessions = call_hllapi(addr, Some(&bob_token), 10, &[], 256, 0);
    assert_eq!(bob_sessions.status, 200);
    assert_eq!(bob_sessions.json()["rc"], 0);
    assert!(b64_decode(bob_sessions.json()["dataB64"].as_str().unwrap()).is_empty());

    let bob_connect = call_hllapi(addr, Some(&bob_token), 1, b"A", 1, 0);
    assert_eq!(bob_connect.status, 200);
    assert_eq!(bob_connect.json()["rc"], 1);

    // 3. Alice queries sessions -> 'A'
    let alice_sessions = call_hllapi(addr, Some(&alice_token), 10, &[], 256, 0);
    assert_eq!(alice_sessions.status, 200);
    assert_eq!(alice_sessions.json()["rc"], 0);
    let sess_bytes = b64_decode(alice_sessions.json()["dataB64"].as_str().unwrap());
    assert_eq!(sess_bytes.len(), 12);
    assert_eq!(sess_bytes[0], b'A');
    assert_eq!(sess_bytes[9], b'H');

    // 4. Alice connects to 'A', checks status, reads masked screen (COPY_PS & COPY_PS_TO_STR)
    let conn = call_hllapi(addr, Some(&alice_token), 1, b"A", 1, 0);
    assert_eq!(conn.json()["rc"], 0);

    let st = call_hllapi(addr, Some(&alice_token), 22, &[], 18, 0);
    assert_eq!(st.json()["rc"], 0);
    let st_bytes = b64_decode(st.json()["dataB64"].as_str().unwrap());
    assert_eq!(st_bytes.len(), 18);
    assert_eq!(st_bytes[0], b'A');
    assert_eq!(u16::from_le_bytes([st_bytes[12], st_bytes[13]]), 24);
    assert_eq!(u16::from_le_bytes([st_bytes[14], st_bytes[15]]), 80);

    let ps = call_hllapi(addr, Some(&alice_token), 5, &[], 1920, 0);
    assert_eq!(ps.json()["rc"], 0);
    let ps_text = String::from_utf8(b64_decode(ps.json()["dataB64"].as_str().unwrap())).unwrap();
    assert!(ps_text.contains("SIGNON"), "expected SIGNON on screen");
    assert!(
        !ps_text.contains("SECRET"),
        "hidden password field must be masked"
    );

    // COPY_PS_TO_STR at 1-based pos (row 2, col 10 -> 1*80 + 10 = 90) len 6 -> "SIGNON"
    let sub = call_hllapi(addr, Some(&alice_token), 8, &[], 6, 90);
    assert_eq!(sub.json()["rc"], 0);
    let sub_text = String::from_utf8(b64_decode(sub.json()["dataB64"].as_str().unwrap())).unwrap();
    assert_eq!(sub_text, "SIGNON");

    // 4b. SEND_KEY on protected cell (pos=1, row 1 col 1) must be rejected with rc = 5 (HRC_INPUT_INHIBITED),
    // then @R (Reset) clears the operator-error lock so subsequent input succeeds.
    let set_prot = call_hllapi(addr, Some(&alice_token), 40, &[], 0, 1);
    assert_eq!(set_prot.json()["rc"], 0);
    let send_prot = call_hllapi(addr, Some(&alice_token), 3, b"X", 1, 0);
    assert_eq!(
        send_prot.json()["rc"],
        5,
        "typing onto protected cell must return HRC_INPUT_INHIBITED (5)"
    );
    let reset_err = call_hllapi(addr, Some(&alice_token), 3, b"@R", 2, 0);
    assert_eq!(reset_err.json()["rc"], 0, "@R must clear operator-error lock");

    // 5. SET_CURSOR to editable field (row 5, col 11 -> 1-based pos = 4*80 + 11 = 331) -> QUERY_CURSOR_LOC -> SEND_KEY("USER01@E") -> WAIT
    let set_cur = call_hllapi(addr, Some(&alice_token), 40, &[], 0, 331);
    assert_eq!(set_cur.json()["rc"], 0);
    let q_cur = call_hllapi(addr, Some(&alice_token), 7, &[], 0, 0);
    assert_eq!(q_cur.json()["rc"], 0);
    assert_eq!(q_cur.json()["length"], 331);

    let send = call_hllapi(addr, Some(&alice_token), 3, b"USER01@E", 8, 0);
    assert_eq!(send.json()["rc"], 0);

    let wire = aid_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("synthetic host did not receive Enter AID");
    // Enter AID is 0xF1; EBCDIC "USER01" is [0xE4, 0xE2, 0xC5, 0xD9, 0xF0, 0xF1]
    assert!(wire.contains(&0xF1), "expected Enter AID 0xF1 in {wire:02x?}");
    assert!(
        wire.windows(6)
            .any(|w| w == [0xE4, 0xE2, 0xC5, 0xD9, 0xF0, 0xF1]),
        "expected EBCDIC USER01 in {wire:02x?}"
    );

    // 6. Unknown function -> rc = 10 (HRC_FUNCTION_UNAVAILABLE)
    let unk = call_hllapi(addr, Some(&alice_token), 999, &[], 0, 0);
    assert_eq!(unk.json()["rc"], 10);

    // 7. DISCONNECT_PS -> rc = 0; subsequent COPY_PS -> rc = 1 (HRC_NOT_CONNECTED)
    let disc = call_hllapi(addr, Some(&alice_token), 2, &[], 0, 0);
    assert_eq!(disc.json()["rc"], 0);
    let after_disc = call_hllapi(addr, Some(&alice_token), 5, &[], 1920, 0);
    assert_eq!(after_disc.json()["rc"], 1);

    // 8. RESET_SYSTEM -> rc = 0
    let reset = call_hllapi(addr, Some(&alice_token), 21, &[], 0, 0);
    assert_eq!(reset.json()["rc"], 0);

    let _ = host_thread.join();
    drop(server);
}
