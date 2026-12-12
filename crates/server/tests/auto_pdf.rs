//! End-to-end integration tests for trusted auto-PDF export (`T13.auto-pdf-linux`).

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
use ts5250_tn5250::printer::core::PrinterReply;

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
    // Strip trailing IAC EOR and unescape doubled 0xFF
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
                // On Windows, accepted sockets inherit non-blocking mode from a non-blocking listener.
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
    panic!("printer poll timed out; last={last}");
}

fn save_printer_config(
    addr: SocketAddr,
    cookie: Option<&str>,
    scope_query: &str,
    port: u16,
    printer_options: Value,
) {
    let cur = http_request(
        addr,
        "GET",
        &format!("/api/settings{scope_query}"),
        cookie,
        None,
    );
    assert_eq!(cur.status, 200);
    let version = cur.json()["version"].as_str().unwrap().to_string();
    let put = http_request(
        addr,
        "PUT",
        &format!("/api/settings{scope_query}"),
        cookie,
        Some(&json!({
            "version": version,
            "configuration": {
                "systems": [{
                    "id": "sys1",
                    "label": "Sys1",
                    "endpoint": { "host": "127.0.0.1", "port": port, "security": "plaintext" }
                }],
                "sessions": [{
                    "id": "prt1",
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
        "PUT /api/settings failed: {:?}",
        String::from_utf8_lossy(&put.body)
    );
}

fn set_auto_pdf_policy(addr: SocketAddr, cookie: Option<&str>, dir: &Path) -> Reply {
    http_request(
        addr,
        "PUT",
        "/api/settings/printer-policy/prt1",
        cookie,
        Some(&json!({
            "auto_pdf_directory": dir.to_str().unwrap(),
            "auto_print": false
        })),
    )
}

// ---------------------------------------------------------------------------
// Test 1: Policy authorization (admin 200, user 403) + personal scope isolation
// ---------------------------------------------------------------------------

#[test]
fn auto_pdf_enforces_admin_policy_authority_and_personal_scope_isolation() {
    let assets = dist();
    let (_root, state) = state_dir();
    let (_pdf_tmp, pdf_dir) = canonical_temp_dir();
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
    let admin_cookie = sign_in(addr, "admin", "AdminPassword123!");
    create_user(addr, &admin_cookie, "alice", "AlicePassword123!");
    let alice_cookie = sign_in(addr, "alice", "AlicePassword123!");

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();

    // Admin saves shared printer and sets trusted auto_pdf_directory
    save_printer_config(
        addr,
        Some(&admin_cookie),
        "?scope=shared",
        port,
        json!({ "output_mode": "capture" }),
    );
    // Regular user cannot set shared printer policy (403)
    let forbidden = set_auto_pdf_policy(addr, Some(&alice_cookie), &pdf_dir);
    assert_eq!(forbidden.status, 403);
    // Admin can set shared printer policy (200)
    let ok = set_auto_pdf_policy(addr, Some(&admin_cookie), &pdf_dir);
    assert_eq!(ok.status, 200);

    // Alice saves her own PERSONAL printer with the same session id "prt1"
    save_printer_config(
        addr,
        Some(&alice_cookie),
        "",
        port,
        json!({ "output_mode": "capture" }),
    );
    let started = http_request(
        addr,
        "POST",
        "/api/printers",
        Some(&alice_cookie),
        Some(&json!({ "session": "prt1", "selection": { "scope": "personal" } })),
    );
    assert_eq!(started.status, 202);
    let handle = started.json()["handle"].as_str().unwrap().to_string();

    let mut host = accept_peer(&listener);
    configured_printer(&mut host);
    poll_printer(addr, Some(&alice_cookie), &handle, |v| {
        v["state"] == "ready"
    });

    // Send "HELLO" + EOJ on personal printer -> must NOT inherit shared auto_pdf_directory
    printer_host_record(&mut host, 1, 0, &[0xc8, 0xc5, 0xd3, 0xd3, 0xd6]);
    assert_eq!(
        read_printer_reply(&mut host),
        PrinterReply::NoError.record()
    );
    printer_host_record(&mut host, 1, 8, &[]);
    assert_eq!(
        read_printer_reply(&mut host),
        PrinterReply::NoError.record()
    );

    let snap = poll_printer(addr, Some(&alice_cookie), &handle, |v| {
        v["jobs"].as_array().is_some_and(|j| j.len() == 1)
    });
    assert!(
        snap["jobs"][0].get("auto_pdf").is_none(),
        "personal scope must not inherit shared auto_pdf_directory: {snap}"
    );
    assert_eq!(fs::read_dir(&pdf_dir).unwrap().count(), 0);

    let _ = http_request(
        addr,
        "DELETE",
        &format!("/api/printers/{handle}"),
        Some(&alice_cookie),
        None,
    );
}

// ---------------------------------------------------------------------------
// Test 2: Confirm auto-PDF writes valid PDF 1.4, non-clobbering, positive EOJ, no path leak
// ---------------------------------------------------------------------------

#[test]
fn auto_pdf_writes_valid_pdf_non_clobbering_and_confirms_eoj() {
    let assets = dist();
    let (_root, state) = state_dir();
    let (_pdf_tmp, pdf_dir) = canonical_temp_dir();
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

    save_printer_config(
        addr,
        None,
        "?scope=shared",
        port,
        json!({ "output_mode": "confirm" }),
    );
    assert_eq!(set_auto_pdf_policy(addr, None, &pdf_dir).status, 200);

    // Pre-place a sentinel file at prt1-job-2.pdf to verify non-clobbering suffix on job 2
    let sentinel_path = pdf_dir.join("prt1-job-2.pdf");
    fs::write(&sentinel_path, b"KEEP-SENTINEL-BYTES").unwrap();

    let started = http_request(
        addr,
        "POST",
        "/api/printers",
        None,
        Some(&json!({ "session": "prt1", "selection": { "scope": "shared" } })),
    );
    assert_eq!(started.status, 202);
    let handle = started.json()["handle"].as_str().unwrap().to_string();

    let mut host = accept_peer(&listener);
    configured_printer(&mut host);
    poll_printer(addr, None, &handle, |v| v["state"] == "ready");

    // Job 1: "HELLO" + EOJ -> auto PDF written + positive EOJ ack
    printer_host_record(&mut host, 1, 0, &[0xc8, 0xc5, 0xd3, 0xd3, 0xd6]);
    assert_eq!(
        read_printer_reply(&mut host),
        PrinterReply::NoError.record()
    );
    printer_host_record(&mut host, 1, 8, &[]);
    assert_eq!(
        read_printer_reply(&mut host),
        PrinterReply::NoError.record()
    );

    let snap1 = poll_printer(addr, None, &handle, |v| {
        v["jobs"]
            .as_array()
            .and_then(|j| j.first())
            .is_some_and(|job| job["judgment"] == "written")
    });
    let snap1_str = snap1.to_string();
    assert!(
        !snap1_str.contains(pdf_dir.to_str().unwrap()),
        "full server directory path leaked in printer summary: {snap1_str}"
    );
    assert_eq!(snap1["last_decision"]["decision"], "written");
    assert_eq!(snap1["jobs"][0]["auto_pdf"]["status"], "written");
    assert_eq!(snap1["jobs"][0]["auto_pdf"]["filename"], "prt1-job-1.pdf");

    let pdf1 = fs::read(pdf_dir.join("prt1-job-1.pdf")).unwrap();
    let pdf1_text = String::from_utf8_lossy(&pdf1);
    assert!(pdf1_text.starts_with("%PDF-1.4\n"));
    assert!(pdf1_text.contains("(HELLO) Tj"));
    assert!(pdf1_text.ends_with("%%EOF\n"));

    // Job 2: "WORLD" + EOJ -> must NOT overwrite prt1-job-2.pdf, publishes prt1-job-2-1.pdf
    printer_host_record(&mut host, 1, 0, &[0xe6, 0xd6, 0xd9, 0xd3, 0xc4]);
    assert_eq!(
        read_printer_reply(&mut host),
        PrinterReply::NoError.record()
    );
    printer_host_record(&mut host, 1, 8, &[]);
    assert_eq!(
        read_printer_reply(&mut host),
        PrinterReply::NoError.record()
    );

    let snap2 = poll_printer(addr, None, &handle, |v| {
        v["jobs"]
            .as_array()
            .and_then(|j| j.get(1))
            .is_some_and(|job| job["judgment"] == "written")
    });
    assert_eq!(snap2["jobs"][1]["auto_pdf"]["status"], "written");
    assert_eq!(snap2["jobs"][1]["auto_pdf"]["filename"], "prt1-job-2-1.pdf");
    assert_eq!(fs::read(&sentinel_path).unwrap(), b"KEEP-SENTINEL-BYTES");
    let pdf2_bytes = fs::read(pdf_dir.join("prt1-job-2-1.pdf")).unwrap();
    let pdf2_text = String::from_utf8_lossy(&pdf2_bytes);
    assert!(pdf2_text.contains("(WORLD) Tj"));

    // Clean disconnect leaves no .part temp files
    let del = http_request(
        addr,
        "DELETE",
        &format!("/api/printers/{handle}"),
        None,
        None,
    );
    assert_eq!(del.status, 200);
    let leftovers: Vec<_> = fs::read_dir(&pdf_dir)
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().ends_with(".part"))
        .collect();
    assert!(leftovers.is_empty());
}

// ---------------------------------------------------------------------------
// Test 3: Fail-closed on read-only / symlink / missing dirs + HostTransformed skip
// ---------------------------------------------------------------------------

#[cfg(unix)]
#[test]
fn auto_pdf_fails_closed_on_readonly_symlink_missing_and_skips_host_transformed() {
    use std::os::unix::fs::{PermissionsExt, symlink};

    let assets = dist();
    let (_root, state) = state_dir();
    let (_base_tmp, base_dir) = canonical_temp_dir();

    let ro_dir = base_dir.join("readonly");
    fs::create_dir(&ro_dir).unwrap();
    fs::set_permissions(&ro_dir, fs::Permissions::from_mode(0o555)).unwrap();

    let real_target = base_dir.join("real_target");
    fs::create_dir(&real_target).unwrap();
    let link_dir = base_dir.join("symlink_dir");
    symlink(&real_target, &link_dir).unwrap();

    let missing_dir = base_dir.join("missing_dir");

    let server = RunningServer::start(&ServerOptions {
        web_root: assets.path().to_path_buf(),
        port: 0,
        state_dir: Some(state),
    })
    .unwrap();
    let addr = addr_of(&server);

    for bad_dir in [&ro_dir, &link_dir, &missing_dir] {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let port = listener.local_addr().unwrap().port();

        save_printer_config(
            addr,
            None,
            "?scope=shared",
            port,
            json!({ "output_mode": "confirm" }),
        );
        assert_eq!(set_auto_pdf_policy(addr, None, bad_dir).status, 200);

        let started = http_request(
            addr,
            "POST",
            "/api/printers",
            None,
            Some(&json!({ "session": "prt1", "selection": { "scope": "shared" } })),
        );
        assert_eq!(started.status, 202);
        let handle = started.json()["handle"].as_str().unwrap().to_string();

        let mut host = accept_peer(&listener);
        configured_printer(&mut host);
        poll_printer(addr, None, &handle, |v| v["state"] == "ready");

        printer_host_record(&mut host, 1, 0, &[0xc8, 0xc5, 0xd3, 0xd3, 0xd6]);
        assert_eq!(
            read_printer_reply(&mut host),
            PrinterReply::NoError.record()
        );
        printer_host_record(&mut host, 1, 8, &[]);
        // In TN5250 printer protocol, Choice::Cancel unblocks the EOJ wire reply while
        // recording decision="cancel", judgment="cancelled", available=false, and auto_pdf.status="failed".
        let eoj_reply = read_printer_reply(&mut host);
        assert_eq!(eoj_reply, PrinterReply::NoError.record());

        let snap = poll_printer(addr, None, &handle, |v| {
            v["jobs"]
                .as_array()
                .and_then(|j| j.first())
                .is_some_and(|job| job["judgment"] == "cancelled")
        });
        assert_eq!(snap["last_decision"]["decision"], "cancel");
        assert_eq!(snap["jobs"][0]["available"], false);
        assert_eq!(snap["jobs"][0]["auto_pdf"]["status"], "failed");
        assert!(snap["jobs"][0]["auto_pdf"].get("filename").is_none());
        assert!(
            !snap.to_string().contains(bad_dir.to_str().unwrap()),
            "real path leaked on failure"
        );

        let _ = http_request(
            addr,
            "DELETE",
            &format!("/api/printers/{handle}"),
            None,
            None,
        );
    }

    assert_eq!(fs::read_dir(&ro_dir).unwrap().count(), 0);
    assert_eq!(fs::read_dir(&real_target).unwrap().count(), 0);

    // Subcase D: HostTransformed job must skip auto-PDF
    {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let port = listener.local_addr().unwrap().port();
        save_printer_config(
            addr,
            None,
            "?scope=shared",
            port,
            json!({ "output_mode": "capture", "transform_to": "*HP4" }),
        );
        assert_eq!(set_auto_pdf_policy(addr, None, &real_target).status, 200);

        let started = http_request(
            addr,
            "POST",
            "/api/printers",
            None,
            Some(&json!({ "session": "prt1", "selection": { "scope": "shared" } })),
        );
        assert_eq!(started.status, 202);
        let handle = started.json()["handle"].as_str().unwrap().to_string();

        let mut host = accept_peer(&listener);
        configured_printer(&mut host);
        poll_printer(addr, None, &handle, |v| v["state"] == "ready");

        printer_host_record(&mut host, 1, 0, b"OPAQUE-PCL-BYTES");
        assert_eq!(
            read_printer_reply(&mut host),
            PrinterReply::NoError.record()
        );
        printer_host_record(&mut host, 1, 8, &[]);
        assert_eq!(
            read_printer_reply(&mut host),
            PrinterReply::NoError.record()
        );

        let snap = poll_printer(addr, None, &handle, |v| {
            v["jobs"].as_array().is_some_and(|j| j.len() == 1)
        });
        assert_eq!(snap["jobs"][0]["format"], "host_transformed");
        assert!(snap["jobs"][0].get("auto_pdf").is_none());
        assert_eq!(fs::read_dir(&real_target).unwrap().count(), 0);

        let _ = http_request(
            addr,
            "DELETE",
            &format!("/api/printers/{handle}"),
            None,
            None,
        );
    }

    let _ = fs::set_permissions(&ro_dir, fs::Permissions::from_mode(0o755));
}
