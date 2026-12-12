//! End-to-end integration tests for Windows OS printer auto-print via Win32 `winspool.drv`
//! (`T13.auto-print-windows`).
#![cfg(target_os = "windows")]

use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    io::{Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
    thread,
    time::{Duration, Instant},
};
use tempfile::TempDir;
use ts5250_server::{
    RunningServer, ServerOptions,
    settings::{Authentication, Identifier, initialize_accounts},
};

const POSITIVE_ACK: [u8; 10] = [0x00, 0x0a, 0x12, 0xa0, 0x01, 0x02, 0x04, 0x00, 0x00, 0x01];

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
    headers: BTreeMap<String, Vec<String>>,
    body: Vec<u8>,
}

impl Reply {
    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap()
    }

    fn cookie(&self) -> String {
        self.headers
            .get("set-cookie")
            .and_then(|values| values.first())
            .and_then(|value| value.split(';').next())
            .unwrap()
            .to_owned()
    }
}

fn request(
    addr: SocketAddr,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &[u8],
) -> Reply {
    let mut stream = TcpStream::connect(addr).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    write!(stream, "{method} {path} HTTP/1.1\r\nHost: {addr}\r\n").unwrap();
    for (name, value) in headers {
        write!(stream, "{name}: {value}\r\n").unwrap();
    }
    if !body.is_empty() {
        write!(stream, "Content-Length: {}\r\n", body.len()).unwrap();
    }
    write!(stream, "Connection: close\r\n\r\n").unwrap();
    stream.write_all(body).unwrap();
    stream.flush().unwrap();

    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).unwrap();
    let split = raw
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .unwrap();
    let head = std::str::from_utf8(&raw[..split]).unwrap();
    let mut lines = head.split("\r\n");
    let status = lines
        .next()
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    let mut map: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            map.entry(name.trim().to_ascii_lowercase())
                .or_default()
                .push(value.trim().to_owned());
        }
    }
    Reply {
        status,
        headers: map,
        body: raw[split + 4..].to_vec(),
    }
}

fn json_request(
    addr: SocketAddr,
    method: &str,
    path: &str,
    cookie: Option<&str>,
    body: Option<Value>,
) -> Reply {
    let origin = format!("http://{addr}");
    let mut headers = vec![("Origin", origin.as_str())];
    let payload = body.map(|v| serde_json::to_vec(&v).unwrap());
    if payload.is_some() {
        headers.push(("Content-Type", "application/json"));
    }
    if let Some(cookie) = cookie {
        headers.push(("Cookie", cookie));
    }
    request(addr, method, path, &headers, payload.as_deref().unwrap_or(&[]))
}

fn printer_host_record(peer: &mut (impl Write + ?Sized), opcode: u8, flags: u8, body: &[u8]) {
    let length = body.len() + 10;
    let mut record = Vec::with_capacity(length);
    record.extend_from_slice(&[
        (length >> 8) as u8,
        length as u8,
        0x12,
        0xa0,
        if opcode == 0 { 0x90 } else { 0x00 },
        0x00,
        0x04,
        flags,
        0x00,
        opcode,
    ]);
    record.extend_from_slice(body);
    let mut escaped = Vec::new();
    for byte in record {
        escaped.push(byte);
        if byte == 0xff {
            escaped.push(0xff);
        }
    }
    escaped.extend([0xff, 0xef]);
    peer.write_all(&escaped).unwrap();
    peer.flush().unwrap();
}

fn configured_printer(peer: &mut (impl Read + Write)) {
    peer.write_all(&[255, 253, 0, 255, 251, 0]).unwrap();
    peer.flush().unwrap();
    let mut greeting = [0u8; 6];
    peer.read_exact(&mut greeting).unwrap();
    assert_eq!(greeting, [255, 251, 0, 255, 253, 0]);
    let mut status = [0x40; 62];
    status[6..10].copy_from_slice(&[0xc9, 0xf9, 0xf0, 0xf2]);
    printer_host_record(peer, 0, 0, &status);
}

fn read_printer_reply(peer: &mut TcpStream) -> Vec<u8> {
    peer.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut acc = Vec::new();
    let mut buf = [0u8; 256];
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        match peer.read(&mut buf) {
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
    let end = acc
        .windows(2)
        .position(|w| w == [0xff, 0xef])
        .unwrap_or(acc.len());
    let mut unescaped = Vec::new();
    let mut i = 0;
    while i < end {
        unescaped.push(acc[i]);
        if acc[i] == 0xff && i + 1 < end && acc[i + 1] == 0xff {
            i += 2;
        } else {
            i += 1;
        }
    }
    unescaped
}

fn accept_peer(listener: &TcpListener) -> TcpStream {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        match listener.accept() {
            Ok((stream, _)) => {
                stream.set_nonblocking(false).unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                return stream;
            }
            Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(15));
            }
            Err(err) => panic!("accept failed: {err}"),
        }
    }
    panic!("timed out waiting for peer connection");
}

fn start_accounts_server(web: &Path, state: &Path) -> RunningServer {
    initialize_accounts(
        state,
        Identifier::new("admin01").unwrap(),
        &b"AdminPassword123!"[..],
    )
    .unwrap();
    let cancel = AtomicBool::new(false);
    RunningServer::start_with_access(
        &ServerOptions {
            web_root: web.to_path_buf(),
            port: 0,
            state_dir: Some(state.to_path_buf()),
        },
        Authentication::Authenticated,
        None,
        &cancel,
    )
    .unwrap()
}

fn sign_in(addr: SocketAddr, user: &str, pass: &str) -> String {
    let res = json_request(
        addr,
        "POST",
        "/api/access/sessions",
        None,
        Some(json!({ "id": user, "password": pass })),
    );
    assert_eq!(res.status, 201);
    res.cookie()
}

fn put_printer_settings(addr: SocketAddr, cookie: &str, scope: &str, port: u16, session_id: &str) {
    let cur = json_request(
        addr,
        "GET",
        &format!("/api/settings?scope={scope}"),
        Some(cookie),
        None,
    )
    .json();
    let put = json_request(
        addr,
        "PUT",
        &format!("/api/settings?scope={scope}"),
        Some(cookie),
        Some(json!({
            "version": cur["version"],
            "configuration": {
                "systems": [{
                    "id": "win-sys",
                    "label": "WinSys",
                    "endpoint": { "host": "127.0.0.1", "port": port, "security": "plaintext" }
                }],
                "sessions": [{
                    "id": session_id,
                    "label": "WinPrt",
                    "system": "win-sys",
                    "kind": "printer",
                    "ccsid": 37,
                    "device": null,
                    "printer_options": { "output_mode": "confirm" }
                }]
            }
        })),
    );
    assert_eq!(put.status, 200);
}

fn set_printer_policy(
    addr: SocketAddr,
    cookie: &str,
    session_id: &str,
    auto_pdf_dir: Option<&Path>,
    auto_print: bool,
    auto_print_printer: Option<&str>,
) -> Reply {
    json_request(
        addr,
        "PUT",
        &format!("/api/settings/printer-policy/{session_id}"),
        Some(cookie),
        Some(json!({
            "auto_pdf_directory": auto_pdf_dir.map(|p| p.to_str().unwrap()),
            "auto_print": auto_print,
            "auto_print_printer": auto_print_printer
        })),
    )
}

fn poll_printer_until(
    addr: SocketAddr,
    cookie: &str,
    handle: &str,
    pred: impl Fn(&Value) -> bool,
) -> Value {
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        let res = json_request(
            addr,
            "GET",
            &format!("/api/printers/{handle}"),
            Some(cookie),
            None,
        );
        if res.status == 200 {
            let body = res.json();
            if pred(&body) {
                return body;
            }
        }
        thread::sleep(Duration::from_millis(25));
    }
    panic!("timed out polling printer state for {handle}");
}

#[test]
fn windows_auto_print_policy_authority_and_invalid_name_rejected() {
    let web = dist();
    let (_root, state) = state_dir();
    let server = start_accounts_server(web.path(), &state);
    let addr = addr_of(&server);
    let admin_cookie = sign_in(addr, "admin01", "AdminPassword123!");

    let create_user = json_request(
        addr,
        "POST",
        "/api/accounts",
        Some(&admin_cookie),
        Some(json!({
            "id": "user01",
            "password": "UserPassword123!",
            "role": "user"
        })),
    );
    assert_eq!(create_user.status, 200);
    let user_cookie = sign_in(addr, "user01", "UserPassword123!");

    put_printer_settings(addr, &admin_cookie, "shared", 23, "win-prt");

    // Non-admin cannot update printer policy -> 403
    let denied = set_printer_policy(addr, &user_cookie, "win-prt", None, true, Some("valid-win-prt"));
    assert_eq!(denied.status, 403);

    // Invalid printer names rejected with 400
    let long_name = "a".repeat(129);
    for bad in ["", "-bad", "bad name", "bad;cmd", "a/b", long_name.as_str()] {
        let rejected = set_printer_policy(addr, &admin_cookie, "win-prt", None, true, Some(bad));
        assert_eq!(rejected.status, 400, "expected 400 for invalid printer name {bad:?}");
    }

    // Admin can save valid printer name -> 200
    let accepted = set_printer_policy(addr, &admin_cookie, "win-prt", None, true, Some("rs5250-win-queue"));
    assert_eq!(accepted.status, 200);
    drop(server);
}

#[test]
fn windows_auto_print_nonexistent_printer_fails_closed_without_eoj_ack() {
    let web = dist();
    let (_root, state) = state_dir();
    let server = start_accounts_server(web.path(), &state);
    let addr = addr_of(&server);
    let admin_cookie = sign_in(addr, "admin01", "AdminPassword123!");

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let host_port = listener.local_addr().unwrap().port();

    put_printer_settings(addr, &admin_cookie, "shared", host_port, "win-prt");
    let pol = set_printer_policy(
        addr,
        &admin_cookie,
        "win-prt",
        None,
        true,
        Some("rs5250-nonexistent-win-printer-0000"),
    );
    assert_eq!(pol.status, 200);

    let opened = json_request(
        addr,
        "POST",
        "/api/printers",
        Some(&admin_cookie),
        Some(json!({ "session": "win-prt", "selection": { "scope": "shared" } })),
    );
    assert_eq!(opened.status, 202);
    let handle = opened.json()["handle"].as_str().unwrap().to_owned();

    let mut peer = accept_peer(&listener);
    configured_printer(&mut peer);
    poll_printer_until(addr, &admin_cookie, &handle, |b| b["state"] == "ready");

    printer_host_record(&mut peer, 1, 0, &[0xC1, 0x0C]);
    assert_eq!(read_printer_reply(&mut peer), POSITIVE_ACK);
    printer_host_record(&mut peer, 1, 0x08, &[]);
    let _ = read_printer_reply(&mut peer);

    let snap = poll_printer_until(addr, &admin_cookie, &handle, |body| {
        body["jobs"]
            .as_array()
            .and_then(|jobs| jobs.first())
            .and_then(|j| j["judgment"].as_str())
            == Some("cancelled")
    });
    assert_eq!(snap["jobs"][0]["auto_print"]["status"].as_str(), Some("failed"));
    assert_eq!(snap["jobs"][0]["available"].as_bool(), Some(false));

    let del = json_request(
        addr,
        "DELETE",
        &format!("/api/printers/{handle}"),
        Some(&admin_cookie),
        None,
    );
    assert_eq!(del.status, 200);
    drop(server);
}

#[test]
fn windows_auto_pdf_failure_short_circuits_auto_print() {
    let web = dist();
    let (_root, state) = state_dir();
    let server = start_accounts_server(web.path(), &state);
    let addr = addr_of(&server);
    let admin_cookie = sign_in(addr, "admin01", "AdminPassword123!");

    let missing_dir = state.join("does-not-exist-pdf-dir");

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let host_port = listener.local_addr().unwrap().port();
    let peer_thread = thread::spawn(move || {
        let mut peer = accept_peer(&listener);
        configured_printer(&mut peer);
        printer_host_record(&mut peer, 1, 0, &[0xC1]);
        let ack1 = read_printer_reply(&mut peer);
        assert_eq!(ack1, POSITIVE_ACK);
        printer_host_record(&mut peer, 1, 0x08, &[]);
        thread::sleep(Duration::from_millis(300));
    });

    put_printer_settings(addr, &admin_cookie, "shared", host_port, "win-prt2");
    let pol = set_printer_policy(
        addr,
        &admin_cookie,
        "win-prt2",
        Some(&missing_dir),
        true,
        Some("rs5250-nonexistent-win-printer-0000"),
    );
    assert_eq!(pol.status, 200);

    let opened = json_request(
        addr,
        "POST",
        "/api/printers",
        Some(&admin_cookie),
        Some(json!({ "session": "win-prt2", "selection": { "scope": "shared" } })),
    );
    assert_eq!(opened.status, 202);
    let handle = opened.json()["handle"].as_str().unwrap().to_owned();

    let snap = poll_printer_until(addr, &admin_cookie, &handle, |body| {
        body["jobs"]
            .as_array()
            .and_then(|jobs| jobs.first())
            .and_then(|j| j["judgment"].as_str())
            == Some("cancelled")
    });
    assert_eq!(snap["jobs"][0]["auto_pdf"]["status"].as_str(), Some("failed"));
    assert_eq!(snap["jobs"][0]["auto_print"]["status"].as_str(), Some("failed"));
    assert_eq!(snap["jobs"][0]["available"].as_bool(), Some(false));

    peer_thread.join().unwrap();
    let del = json_request(
        addr,
        "DELETE",
        &format!("/api/printers/{handle}"),
        Some(&admin_cookie),
        None,
    );
    assert_eq!(del.status, 200);
    drop(server);
}
