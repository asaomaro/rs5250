//! End-to-end integration tests for Linux OS printer auto-print via `lp` (`T13.auto-print-linux`).
#![cfg(target_os = "linux")]

use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    io::{Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    sync::{Mutex, atomic::AtomicBool},
    thread,
    time::{Duration, Instant},
};
use tempfile::TempDir;
use ts5250_server::{
    RunningServer, ServerOptions,
    settings::{Authentication, Identifier, initialize_accounts},
};
use ts5250_tn5250::printer::core::PrinterReply;

static ENV_LOCK: Mutex<()> = Mutex::new(());

struct EnvGuard {
    prev_path: Option<std::ffi::OsString>,
    prev_timeout: Option<std::ffi::OsString>,
}

impl EnvGuard {
    fn set(path: Option<&Path>, timeout_ms: Option<&str>) -> Self {
        let prev_path = std::env::var_os("PATH");
        let prev_timeout = std::env::var_os("TS5250_AUTO_PRINT_TIMEOUT_MS");
        unsafe {
            match path {
                Some(dir) => std::env::set_var("PATH", dir),
                None => std::env::set_var("PATH", ""),
            }
            match timeout_ms {
                Some(ms) => std::env::set_var("TS5250_AUTO_PRINT_TIMEOUT_MS", ms),
                None => std::env::remove_var("TS5250_AUTO_PRINT_TIMEOUT_MS"),
            }
        }
        Self {
            prev_path,
            prev_timeout,
        }
    }
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        unsafe {
            match &self.prev_path {
                Some(v) => std::env::set_var("PATH", v),
                None => std::env::remove_var("PATH"),
            }
            match &self.prev_timeout {
                Some(v) => std::env::set_var("TS5250_AUTO_PRINT_TIMEOUT_MS", v),
                None => std::env::remove_var("TS5250_AUTO_PRINT_TIMEOUT_MS"),
            }
        }
    }
}

fn write_fake_lp(dir: &Path, body: &str) {
    let lp = dir.join("lp");
    fs::write(&lp, body).unwrap();
    fs::set_permissions(&lp, fs::Permissions::from_mode(0o755)).unwrap();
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

fn canonical_temp_dir() -> (TempDir, PathBuf) {
    let root = tempfile::tempdir().unwrap();
    let dir = fs::canonicalize(root.path()).unwrap();
    (root, dir)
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
    assert_eq!(reply.status, 201);
    reply.cookie().expect("missing cookie")
}

fn create_user(addr: SocketAddr, admin_cookie: &str, id: &str, password: &str) {
    let reply = http_request(
        addr,
        "POST",
        "/api/accounts",
        Some(admin_cookie),
        Some(&json!({ "id": id, "role": "user", "password": password })),
    );
    assert_eq!(reply.status, 200);
}

fn printer_host_record(peer: &mut impl Write, opcode: u8, flags: u8, body: &[u8]) {
    use ts5250_tn5250::protocol::gds::{RecordOptions, build_record};
    let mut record = build_record(opcode, body, RecordOptions::default()).unwrap();
    record[7] = flags;
    if opcode == 0 {
        record[4] = 0x90;
    }
    let mut escaped = Vec::new();
    for byte in record {
        escaped.push(byte);
        if byte == 255 {
            escaped.push(255);
        }
    }
    escaped.extend([255, 239]);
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
    panic!("printer peer did not connect");
}

fn poll_printer(
    addr: SocketAddr,
    cookie: Option<&str>,
    handle: &str,
    predicate: impl Fn(&Value) -> bool,
) -> Value {
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut last = Value::Null;
    while Instant::now() < deadline {
        let rep = http_request(
            addr,
            "GET",
            &format!("/api/printers/{handle}"),
            cookie,
            None,
        );
        if rep.status == 200 {
            last = rep.json();
            if predicate(&last) {
                return last;
            }
        }
        thread::sleep(Duration::from_millis(25));
    }
    panic!("printer {handle} did not satisfy predicate; last={last}");
}

fn put_printer_settings(
    addr: SocketAddr,
    cookie: Option<&str>,
    scope: &str,
    port: u16,
    session_id: &str,
    printer_options: Value,
) {
    let cur = http_request(
        addr,
        "GET",
        &format!("/api/settings?scope={scope}"),
        cookie,
        None,
    );
    assert_eq!(cur.status, 200);
    let ver = cur.json()["version"].as_str().unwrap().to_string();
    let put = http_request(
        addr,
        "PUT",
        &format!("/api/settings?scope={scope}"),
        cookie,
        Some(&json!({
            "version": ver,
            "configuration": {
                "systems": [{
                    "id": "sys1",
                    "label": "Sys1",
                    "endpoint": { "host": "127.0.0.1", "port": port, "security": "plaintext" }
                }],
                "sessions": [{
                    "id": session_id,
                    "label": "Prt1",
                    "system": "sys1",
                    "kind": "printer",
                    "ccsid": 37,
                    "device": null,
                    "printer_options": printer_options
                }]
            }
        })),
    );
    assert_eq!(
        put.status,
        200,
        "PUT /api/settings failed: {}",
        String::from_utf8_lossy(&put.body)
    );
}

fn set_printer_policy(
    addr: SocketAddr,
    cookie: Option<&str>,
    session_id: &str,
    auto_pdf_dir: Option<&Path>,
    auto_print: bool,
    auto_print_printer: Option<&str>,
) -> Reply {
    http_request(
        addr,
        "PUT",
        &format!("/api/settings/printer-policy/{session_id}"),
        cookie,
        Some(&json!({
            "auto_pdf_directory": auto_pdf_dir.map(|p| p.to_str().unwrap()),
            "auto_print": auto_print,
            "auto_print_printer": auto_print_printer
        })),
    )
}

fn start_printer(addr: SocketAddr, cookie: Option<&str>, session_id: &str, scope: &str) -> String {
    let started = http_request(
        addr,
        "POST",
        "/api/printers",
        cookie,
        Some(&json!({ "session": session_id, "selection": { "scope": scope } })),
    );
    assert_eq!(
        started.status,
        202,
        "POST /api/printers failed: {}",
        String::from_utf8_lossy(&started.body)
    );
    started.json()["handle"].as_str().unwrap().to_string()
}

fn count_leftover_lp_temps() -> usize {
    let prefix = format!("rs5250-lp-{}-", std::process::id());
    fs::read_dir(std::env::temp_dir())
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().starts_with(&prefix))
        .count()
}

// ---------------------------------------------------------------------------
// Test 1 (AC1): Permission boundary, printer name validation, personal scope isolation
// ---------------------------------------------------------------------------

#[test]
fn auto_print_permission_boundary_validation_and_personal_scope_isolation() {
    let _lock = ENV_LOCK.lock().unwrap();
    let assets = dist();
    let (_root, state) = state_dir();
    initialize_accounts(
        &state,
        Identifier::new("admin").unwrap(),
        &b"AdminPassword123!"[..],
    )
    .unwrap();
    let cancel = AtomicBool::new(false);
    let server = RunningServer::start_with_access(
        &ServerOptions {
            web_root: assets.path().to_path_buf(),
            port: 0,
            state_dir: Some(state),
        },
        Authentication::Authenticated,
        None,
        &cancel,
    )
    .unwrap();
    let addr = addr_of(&server);
    let admin = sign_in(addr, "admin", "AdminPassword123!");
    create_user(addr, &admin, "alice", "AlicePassword123!");
    let alice = sign_in(addr, "alice", "AlicePassword123!");

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    put_printer_settings(
        addr,
        Some(&admin),
        "shared",
        port,
        "prt1",
        json!({ "output_mode": "confirm" }),
    );
    put_printer_settings(
        addr,
        Some(&alice),
        "personal",
        port,
        "prt1",
        json!({ "output_mode": "confirm" }),
    );

    // Regular user cannot update shared printer policy -> 403
    let forbidden = set_printer_policy(addr, Some(&alice), "prt1", None, true, Some("lab-prt1"));
    assert_eq!(forbidden.status, 403);

    // Invalid printer names rejected with 400
    let long_name = "a".repeat(129);
    for bad in ["", "-p", "bad name", "a/b", "prt\x07", long_name.as_str()] {
        let rep = set_printer_policy(addr, Some(&admin), "prt1", None, true, Some(bad));
        assert_eq!(rep.status, 400, "expected 400 for bad printer name {bad:?}");
    }

    // Admin sets valid shared auto_print_printer -> 200
    let ok = set_printer_policy(addr, Some(&admin), "prt1", None, true, Some("lab-prt1"));
    assert_eq!(ok.status, 200);

    // Personal-scope session with same id "prt1" must NOT inherit shared auto_print_printer
    let fake_bin = tempfile::tempdir().unwrap();
    let marker = fake_bin.path().join("invoked.txt");
    write_fake_lp(
        fake_bin.path(),
        &format!("#!/bin/sh\necho CALLED > \"{}\"\n", marker.display()),
    );
    let _env = EnvGuard::set(Some(fake_bin.path()), None);

    let handle = start_printer(addr, Some(&alice), "prt1", "personal");
    let mut peer = accept_peer(&listener);
    configured_printer(&mut peer);
    poll_printer(addr, Some(&alice), &handle, |v| v["state"] == "ready");
    printer_host_record(&mut peer, 1, 0, &[0xC1, 0xC2, 0x0C]);
    assert_eq!(
        read_printer_reply(&mut peer),
        PrinterReply::NoError.record()
    );
    printer_host_record(&mut peer, 1, 8, &[]);

    let snap = poll_printer(addr, Some(&alice), &handle, |v| {
        v["jobs"].as_array().is_some_and(|r| r.len() == 1)
    });
    assert_eq!(snap["jobs"][0]["judgment"], "awaiting");
    assert!(snap["jobs"][0].get("auto_print").is_none());
    assert!(!marker.exists(), "personal scope must not invoke lp");

    let _ = http_request(
        addr,
        "DELETE",
        &format!("/api/printers/{handle}"),
        Some(&alice),
        None,
    );
}

// ---------------------------------------------------------------------------
// Test 2 (AC2): SCS PDF auto-print, HostTransformed raw auto-print, Cleared skip
// ---------------------------------------------------------------------------

#[test]
fn auto_print_scs_pdf_hpt_raw_and_cleared_skip() {
    let _lock = ENV_LOCK.lock().unwrap();
    let assets = dist();
    let (_root, state) = state_dir();
    let server = RunningServer::start(&ServerOptions {
        web_root: assets.path().to_path_buf(),
        port: 0,
        state_dir: Some(state),
    })
    .unwrap();
    let addr = addr_of(&server);

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    put_printer_settings(
        addr,
        None,
        "shared",
        port,
        "prt1",
        json!({ "output_mode": "confirm" }),
    );
    assert_eq!(
        set_printer_policy(addr, None, "prt1", None, true, Some("lab-prt1")).status,
        200
    );

    let fake_bin = tempfile::tempdir().unwrap();
    let args_file = fake_bin.path().join("args.txt");
    let payload_file = fake_bin.path().join("payload.bin");
    let count_file = fake_bin.path().join("count.txt");
    write_fake_lp(
        fake_bin.path(),
        &format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"{}\"\nfor last; do true; done\n/bin/cp \"$last\" \"{}\"\necho 1 >> \"{}\"\n",
            args_file.display(),
            payload_file.display(),
            count_file.display()
        ),
    );
    let _env = EnvGuard::set(Some(fake_bin.path()), None);

    // 1. SCS Confirm job -> PDF via `lp -d lab-prt1 -- <tmp>.pdf`
    let handle = start_printer(addr, None, "prt1", "shared");
    let mut peer = accept_peer(&listener);
    configured_printer(&mut peer);
    poll_printer(addr, None, &handle, |v| v["state"] == "ready");
    printer_host_record(&mut peer, 1, 0, &[0xC8, 0xC5, 0xD3, 0xD3, 0xD6, 0x0C]);
    assert_eq!(
        read_printer_reply(&mut peer),
        PrinterReply::NoError.record()
    );
    printer_host_record(&mut peer, 1, 8, &[]);

    let reply_bytes = read_printer_reply(&mut peer);
    assert_eq!(reply_bytes, PrinterReply::NoError.record());

    let snap = poll_printer(addr, None, &handle, |v| {
        v["jobs"]
            .as_array()
            .is_some_and(|r| r.len() == 1 && r[0]["judgment"] == "written")
    });
    assert_eq!(snap["jobs"][0]["auto_print"]["status"], "printed");
    assert!(
        !snap.to_string().contains("rs5250-lp-"),
        "temp path leaked in HTTP response"
    );

    let args: Vec<String> = fs::read_to_string(&args_file)
        .unwrap()
        .lines()
        .map(String::from)
        .collect();
    assert_eq!(args.len(), 4);
    assert_eq!(&args[..3], ["-d", "lab-prt1", "--"]);
    assert!(args[3].ends_with(".pdf"));
    assert!(!Path::new(&args[3]).exists(), "temp pdf must be removed");
    let pdf = fs::read(&payload_file).unwrap();
    assert!(pdf.starts_with(b"%PDF-1.4"));
    assert!(pdf.ends_with(b"%%EOF\n"));
    assert!(String::from_utf8_lossy(&pdf).contains("HELLO"));

    // 2. Cleared job (opcode 2) -> lp must NOT be invoked again
    let count_before = fs::read_to_string(&count_file).unwrap().lines().count();
    printer_host_record(&mut peer, 1, 0, &[0xC1, 0xC2]);
    assert_eq!(
        read_printer_reply(&mut peer),
        PrinterReply::NoError.record()
    );
    printer_host_record(&mut peer, 2, 0, &[]);
    assert_eq!(
        read_printer_reply(&mut peer),
        PrinterReply::ClearProcessed.record()
    );
    let snap2 = poll_printer(addr, None, &handle, |v| {
        v["jobs"].as_array().is_some_and(|r| r.len() == 2)
    });
    assert_eq!(snap2["jobs"][1]["boundary"], "clear");
    assert!(snap2["jobs"][1].get("auto_print").is_none());
    let count_after = fs::read_to_string(&count_file).unwrap().lines().count();
    assert_eq!(count_before, count_after, "Cleared job must not invoke lp");

    // 3. HostTransformed (HPT) job -> raw bytes via `lp -d lab-prt1 -o raw -- <tmp>.prn`
    let raw_hpt: &[u8] = b"\x1bE\x1b&l0OHPT-RAW-DATA\x0c";
    let _ = http_request(
        addr,
        "DELETE",
        &format!("/api/printers/{handle}"),
        None,
        None,
    );
    drop(peer);

    put_printer_settings(
        addr,
        None,
        "shared",
        port,
        "prt1",
        json!({ "output_mode": "confirm", "transform_to": "*HP4" }),
    );
    assert_eq!(
        set_printer_policy(addr, None, "prt1", None, true, Some("lab-prt1")).status,
        200
    );

    let handle_hpt = start_printer(addr, None, "prt1", "shared");
    let mut peer_hpt = accept_peer(&listener);
    configured_printer(&mut peer_hpt);
    poll_printer(addr, None, &handle_hpt, |v| v["state"] == "ready");
    printer_host_record(&mut peer_hpt, 1, 0, raw_hpt);
    assert_eq!(
        read_printer_reply(&mut peer_hpt),
        PrinterReply::NoError.record()
    );
    printer_host_record(&mut peer_hpt, 1, 8, &[]);

    let reply_hpt = read_printer_reply(&mut peer_hpt);
    assert_eq!(reply_hpt, PrinterReply::NoError.record());

    let snap_hpt = poll_printer(addr, None, &handle_hpt, |v| {
        v["jobs"]
            .as_array()
            .is_some_and(|r| r.len() == 1 && r[0]["judgment"] == "written")
    });
    assert_eq!(snap_hpt["jobs"][0]["format"], "host_transformed");
    assert_eq!(snap_hpt["jobs"][0]["auto_print"]["status"], "printed");
    assert!(snap_hpt["jobs"][0].get("auto_pdf").is_none());

    let raw_args: Vec<String> = fs::read_to_string(&args_file)
        .unwrap()
        .lines()
        .map(String::from)
        .collect();
    assert_eq!(raw_args.len(), 6);
    assert_eq!(&raw_args[..5], ["-d", "lab-prt1", "-o", "raw", "--"]);
    assert!(raw_args[5].ends_with(".prn"));
    assert!(
        !Path::new(&raw_args[5]).exists(),
        "temp prn must be removed"
    );
    assert_eq!(fs::read(&payload_file).unwrap(), raw_hpt);
    assert_eq!(count_leftover_lp_temps(), 0);

    let _ = http_request(
        addr,
        "DELETE",
        &format!("/api/printers/{handle_hpt}"),
        None,
        None,
    );
}

// ---------------------------------------------------------------------------
// Test 3 (AC3): Non-zero exit, timeout, cancel, missing lp, combined auto_pdf
// ---------------------------------------------------------------------------

#[test]
fn auto_print_failures_timeout_cancel_missing_lp_and_combined_auto_pdf() {
    let _lock = ENV_LOCK.lock().unwrap();
    let assets = dist();
    let (_root, state) = state_dir();
    let server = RunningServer::start(&ServerOptions {
        web_root: assets.path().to_path_buf(),
        port: 0,
        state_dir: Some(state),
    })
    .unwrap();
    let addr = addr_of(&server);

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    put_printer_settings(
        addr,
        None,
        "shared",
        port,
        "prt1",
        json!({ "output_mode": "confirm" }),
    );
    assert_eq!(
        set_printer_policy(addr, None, "prt1", None, true, Some("lab-prt1")).status,
        200
    );

    // 3a. Non-zero exit -> cancel, available=false, stderr not leaked, zero temp files
    {
        let fake_bin = tempfile::tempdir().unwrap();
        write_fake_lp(
            fake_bin.path(),
            "#!/bin/sh\necho SECRET_LP_STDERR >&2\nexit 1\n",
        );
        let _env = EnvGuard::set(Some(fake_bin.path()), None);
        let handle = start_printer(addr, None, "prt1", "shared");
        let mut peer = accept_peer(&listener);
        configured_printer(&mut peer);
        poll_printer(addr, None, &handle, |v| v["state"] == "ready");
        printer_host_record(&mut peer, 1, 0, &[0xC1, 0x0C]);
        assert_eq!(
            read_printer_reply(&mut peer),
            PrinterReply::NoError.record()
        );
        printer_host_record(&mut peer, 1, 8, &[]);
        let _ = read_printer_reply(&mut peer);
        let snap = poll_printer(addr, None, &handle, |v| {
            v["jobs"]
                .as_array()
                .is_some_and(|r| r.len() == 1 && r[0]["judgment"] == "cancelled")
        });
        assert_eq!(snap["jobs"][0]["auto_print"]["status"], "failed");
        assert_eq!(snap["jobs"][0]["available"], false);
        assert!(!snap.to_string().contains("SECRET_LP_STDERR"));
        assert_eq!(count_leftover_lp_temps(), 0);
        let _ = http_request(
            addr,
            "DELETE",
            &format!("/api/printers/{handle}"),
            None,
            None,
        );
    }

    // 3b. Timeout -> child killed & reaped, cancel, available=false, zero temp files
    {
        let fake_bin = tempfile::tempdir().unwrap();
        let pid_file = fake_bin.path().join("lp.pid");
        write_fake_lp(
            fake_bin.path(),
            &format!(
                "#!/bin/sh\necho $$ > \"{}\"\nexec /bin/sleep 30\n",
                pid_file.display()
            ),
        );
        let _env = EnvGuard::set(Some(fake_bin.path()), Some("250"));
        let handle = start_printer(addr, None, "prt1", "shared");
        let mut peer = accept_peer(&listener);
        configured_printer(&mut peer);
        poll_printer(addr, None, &handle, |v| v["state"] == "ready");
        printer_host_record(&mut peer, 1, 0, &[0xC1, 0x0C]);
        assert_eq!(
            read_printer_reply(&mut peer),
            PrinterReply::NoError.record()
        );
        printer_host_record(&mut peer, 1, 8, &[]);
        let _ = read_printer_reply(&mut peer);
        let snap = poll_printer(addr, None, &handle, |v| {
            v["jobs"]
                .as_array()
                .is_some_and(|r| r.len() == 1 && r[0]["judgment"] == "cancelled")
        });
        assert_eq!(snap["jobs"][0]["auto_print"]["status"], "failed");
        assert_eq!(snap["jobs"][0]["available"], false);
        let pid: u32 = fs::read_to_string(&pid_file)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        assert!(
            !Path::new(&format!("/proc/{pid}")).exists(),
            "timed-out lp child pid {pid} must be killed and reaped"
        );
        assert_eq!(count_leftover_lp_temps(), 0);
        let _ = http_request(
            addr,
            "DELETE",
            &format!("/api/printers/{handle}"),
            None,
            None,
        );
    }

    // 3c. Cancel via disconnect while lp is running -> child killed & reaped, zero temp files
    {
        let fake_bin = tempfile::tempdir().unwrap();
        let pid_file = fake_bin.path().join("lp-cancel.pid");
        write_fake_lp(
            fake_bin.path(),
            &format!(
                "#!/bin/sh\necho $$ > \"{}\"\nexec /bin/sleep 30\n",
                pid_file.display()
            ),
        );
        let _env = EnvGuard::set(Some(fake_bin.path()), Some("10000"));
        let handle = start_printer(addr, None, "prt1", "shared");
        let mut peer = accept_peer(&listener);
        configured_printer(&mut peer);
        poll_printer(addr, None, &handle, |v| v["state"] == "ready");
        printer_host_record(&mut peer, 1, 0, &[0xC1, 0x0C]);
        assert_eq!(
            read_printer_reply(&mut peer),
            PrinterReply::NoError.record()
        );
        printer_host_record(&mut peer, 1, 8, &[]);
        let deadline = Instant::now() + Duration::from_secs(3);
        while !pid_file.exists() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(20));
        }
        let pid: u32 = fs::read_to_string(&pid_file)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        let del = http_request(
            addr,
            "DELETE",
            &format!("/api/printers/{handle}"),
            None,
            None,
        );
        assert_eq!(del.status, 200);
        let kill_deadline = Instant::now() + Duration::from_secs(3);
        while Path::new(&format!("/proc/{pid}")).exists() && Instant::now() < kill_deadline {
            thread::sleep(Duration::from_millis(20));
        }
        assert!(
            !Path::new(&format!("/proc/{pid}")).exists(),
            "cancelled lp child pid {pid} must be killed and reaped"
        );
        let clean_deadline = Instant::now() + Duration::from_secs(2);
        while count_leftover_lp_temps() > 0 && Instant::now() < clean_deadline {
            thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(count_leftover_lp_temps(), 0);
    }

    // 3d. Missing lp (empty PATH) -> fail-closed cancel + available=false
    {
        let _env = EnvGuard::set(None, None);
        let handle = start_printer(addr, None, "prt1", "shared");
        let mut peer = accept_peer(&listener);
        configured_printer(&mut peer);
        poll_printer(addr, None, &handle, |v| v["state"] == "ready");
        printer_host_record(&mut peer, 1, 0, &[0xC1, 0x0C]);
        assert_eq!(
            read_printer_reply(&mut peer),
            PrinterReply::NoError.record()
        );
        printer_host_record(&mut peer, 1, 8, &[]);
        let _ = read_printer_reply(&mut peer);
        let snap = poll_printer(addr, None, &handle, |v| {
            v["jobs"]
                .as_array()
                .is_some_and(|r| r.len() == 1 && r[0]["judgment"] == "cancelled")
        });
        assert_eq!(snap["jobs"][0]["auto_print"]["status"], "failed");
        assert_eq!(snap["jobs"][0]["available"], false);
        assert_eq!(count_leftover_lp_temps(), 0);
        let _ = http_request(
            addr,
            "DELETE",
            &format!("/api/printers/{handle}"),
            None,
            None,
        );
    }

    // 3e. Combined auto_pdf_directory + auto_print_printer:
    //     both succeed -> written; auto_pdf fails (0555) -> lp NOT invoked + cancel; lp fails -> cancel
    {
        let (_pdf_root, pdf_dir) = canonical_temp_dir();
        assert_eq!(
            set_printer_policy(addr, None, "prt1", Some(&pdf_dir), true, Some("lab-prt1")).status,
            200
        );

        let fake_bin = tempfile::tempdir().unwrap();
        let called_flag = fake_bin.path().join("called.txt");
        write_fake_lp(
            fake_bin.path(),
            &format!("#!/bin/sh\necho OK > \"{}\"\n", called_flag.display()),
        );
        let _env = EnvGuard::set(Some(fake_bin.path()), None);

        // Both succeed
        let handle = start_printer(addr, None, "prt1", "shared");
        let mut peer = accept_peer(&listener);
        configured_printer(&mut peer);
        poll_printer(addr, None, &handle, |v| v["state"] == "ready");
        printer_host_record(&mut peer, 1, 0, &[0xC1, 0x0C]);
        assert_eq!(
            read_printer_reply(&mut peer),
            PrinterReply::NoError.record()
        );
        printer_host_record(&mut peer, 1, 8, &[]);
        let _ = read_printer_reply(&mut peer);
        let snap = poll_printer(addr, None, &handle, |v| {
            v["jobs"]
                .as_array()
                .is_some_and(|r| r.len() == 1 && r[0]["judgment"] == "written")
        });
        assert_eq!(snap["jobs"][0]["auto_pdf"]["status"], "written");
        assert_eq!(snap["jobs"][0]["auto_print"]["status"], "printed");
        assert!(called_flag.exists());

        // auto_pdf fails (0555) -> lp must be short-circuited (NOT invoked) + cancel
        fs::remove_file(&called_flag).unwrap();
        fs::set_permissions(&pdf_dir, fs::Permissions::from_mode(0o555)).unwrap();
        printer_host_record(&mut peer, 1, 0, &[0xC2, 0x0C]);
        assert_eq!(
            read_printer_reply(&mut peer),
            PrinterReply::NoError.record()
        );
        printer_host_record(&mut peer, 1, 8, &[]);
        let _ = read_printer_reply(&mut peer);
        let snap2 = poll_printer(addr, None, &handle, |v| {
            v["jobs"]
                .as_array()
                .is_some_and(|r| r.len() == 2 && r[1]["judgment"] == "cancelled")
        });
        fs::set_permissions(&pdf_dir, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(snap2["jobs"][1]["auto_pdf"]["status"], "failed");
        assert_eq!(snap2["jobs"][1]["auto_print"]["status"], "failed");
        assert_eq!(snap2["jobs"][1]["available"], false);
        assert!(
            !called_flag.exists(),
            "lp must be short-circuited when auto_pdf fails"
        );

        // lp fails while auto_pdf succeeds -> cancel + available=false
        write_fake_lp(fake_bin.path(), "#!/bin/sh\nexit 1\n");
        printer_host_record(&mut peer, 1, 0, &[0xC3, 0x0C]);
        assert_eq!(
            read_printer_reply(&mut peer),
            PrinterReply::NoError.record()
        );
        printer_host_record(&mut peer, 1, 8, &[]);
        let _ = read_printer_reply(&mut peer);
        let snap3 = poll_printer(addr, None, &handle, |v| {
            v["jobs"]
                .as_array()
                .is_some_and(|r| r.len() == 3 && r[2]["judgment"] == "cancelled")
        });
        assert_eq!(snap3["jobs"][2]["auto_pdf"]["status"], "written");
        assert_eq!(snap3["jobs"][2]["auto_print"]["status"], "failed");
        assert_eq!(snap3["jobs"][2]["available"], false);
        assert_eq!(count_leftover_lp_temps(), 0);

        let _ = http_request(
            addr,
            "DELETE",
            &format!("/api/printers/{handle}"),
            None,
            None,
        );
    }
}
