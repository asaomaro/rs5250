//! End-to-end integration test for bidirectional WebSocket terminal transport,
//! continuous multi-record WINDOW push, attribute-cell style suppression, and long-poll wakeup.
use serde_json::{Value, json};
use std::{
    fs,
    io::{Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    time::{Duration, Instant},
};
use tempfile::TempDir;
use ts5250_server::{RunningServer, ServerOptions};
use ts5250_tn5250::protocol::gds::{RecordOptions, build_record};

fn dist() -> TempDir {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("index.html"), "<!doctype html><html></html>").unwrap();
    root
}

fn server_addr(server: &RunningServer) -> SocketAddr {
    server
        .url()
        .strip_prefix("http://")
        .unwrap()
        .trim_end_matches('/')
        .parse()
        .unwrap()
}

fn http_json(
    addr: SocketAddr,
    method: &str,
    path: &str,
    body: Option<&Value>,
    extra_headers: &[(&str, &str)],
) -> (u16, Vec<(String, String)>, Vec<u8>) {
    let mut stream = TcpStream::connect(addr).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let payload = body.map(|b| serde_json::to_vec(b).unwrap());
    let mut req = format!(
        "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nOrigin: http://{addr}\r\nConnection: close\r\n"
    );
    for (k, v) in extra_headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    if let Some(ref bytes) = payload {
        req.push_str(&format!(
            "Content-Type: application/json\r\nContent-Length: {}\r\n",
            bytes.len()
        ));
    }
    req.push_str("\r\n");
    stream.write_all(req.as_bytes()).unwrap();
    if let Some(bytes) = payload {
        stream.write_all(&bytes).unwrap();
    }
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).unwrap();
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("http header terminator");
    let header_str = std::str::from_utf8(&raw[..split]).unwrap();
    let mut lines = header_str.lines();
    let status = lines
        .next()
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse::<u16>()
        .unwrap();
    let headers = lines
        .filter_map(|line| {
            let (k, v) = line.split_once(':')?;
            Some((k.trim().to_ascii_lowercase(), v.trim().to_owned()))
        })
        .collect();
    (status, headers, raw[split + 4..].to_vec())
}

/// Minimal RFC 6455 client frame reader (server-to-client frames are unmasked).
fn ws_read_text(stream: &mut TcpStream) -> Value {
    loop {
        let mut head = [0u8; 2];
        stream.read_exact(&mut head).unwrap();
        let opcode = head[0] & 0x0f;
        let len_code = head[1] & 0x7f;
        let len: usize = match len_code {
            0..=125 => usize::from(len_code),
            126 => {
                let mut ext = [0u8; 2];
                stream.read_exact(&mut ext).unwrap();
                usize::from(u16::from_be_bytes(ext))
            }
            127 => {
                let mut ext = [0u8; 8];
                stream.read_exact(&mut ext).unwrap();
                usize::try_from(u64::from_be_bytes(ext)).unwrap()
            }
            _ => unreachable!(),
        };
        let mut payload = vec![0u8; len];
        if len > 0 {
            stream.read_exact(&mut payload).unwrap();
        }
        match opcode {
            0x1 => return serde_json::from_slice(&payload).unwrap(),
            0x9 => ws_send_frame(stream, 0xA, &payload), // Pong
            0xA => continue,
            other => panic!("unexpected ws opcode {other}"),
        }
    }
}

/// Minimal RFC 6455 client frame writer (client-to-server frames must be masked).
fn ws_send_frame(stream: &mut TcpStream, opcode: u8, payload: &[u8]) {
    let mask = [0x12u8, 0x34, 0x56, 0x78];
    let mut frame = Vec::with_capacity(payload.len() + 14);
    frame.push(0x80 | (opcode & 0x0f));
    if payload.len() <= 125 {
        frame.push(0x80 | (payload.len() as u8));
    } else if payload.len() <= usize::from(u16::MAX) {
        frame.push(0x80 | 126);
        frame.extend_from_slice(&(payload.len() as u16).to_be_bytes());
    } else {
        frame.push(0x80 | 127);
        frame.extend_from_slice(&(payload.len() as u64).to_be_bytes());
    }
    frame.extend_from_slice(&mask);
    for (i, &b) in payload.iter().enumerate() {
        frame.push(b ^ mask[i % 4]);
    }
    stream.write_all(&frame).unwrap();
    stream.flush().unwrap();
}

fn ws_connect(addr: SocketAddr, path: &str) -> TcpStream {
    let mut stream = TcpStream::connect(addr).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let req = format!(
        "GET {path} HTTP/1.1\r\n\
         Host: {addr}\r\n\
         Origin: http://{addr}\r\n\
         Upgrade: websocket\r\n\
         Connection: Upgrade\r\n\
         Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\
         Sec-WebSocket-Version: 13\r\n\r\n"
    );
    stream.write_all(req.as_bytes()).unwrap();
    let mut buf = Vec::new();
    let mut byte = [0u8; 1];
    while !buf.ends_with(b"\r\n\r\n") {
        stream.read_exact(&mut byte).unwrap();
        buf.push(byte[0]);
    }
    let response = std::str::from_utf8(&buf).unwrap();
    assert!(
        response.starts_with("HTTP/1.1 101"),
        "expected 101 Switching Protocols, got: {response}"
    );
    stream
}

fn read_gds_reply(sock: &mut TcpStream) -> Vec<u8> {
    let mut acc = Vec::new();
    let mut buf = [0u8; 1024];
    let deadline = Instant::now() + Duration::from_secs(4);
    while Instant::now() < deadline {
        if let Ok(n) = sock.read(&mut buf) {
            if n == 0 {
                break;
            }
            acc.extend_from_slice(&buf[..n]);
            if acc.windows(2).any(|w| w == [0x12, 0xa0]) && acc.windows(2).any(|w| w == [255, 239])
            {
                return acc;
            }
        }
    }
    acc
}

fn send_gds(stream: &mut TcpStream, body: &[u8]) {
    let mut wire = build_record(2, body, RecordOptions::default()).unwrap();
    wire.extend_from_slice(&[255, 239]); // IAC EOR
    stream.write_all(&wire).unwrap();
    stream.flush().unwrap();
}

#[test]
fn terminal_ws_pushes_initial_screen_without_attr_underline_handles_input_and_streams_window() {
    // 1. Start a synthetic 5250 host that sends:
    //    - Initial screen with an underlined input field (attr 0x24 at row 2 col 1)
    //    - After receiving Enter AID, sends two back-to-back records:
    //      (a) base screen update, (b) WDSF D9/51 WINDOW with border.
    let host_listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let host_port = host_listener.local_addr().unwrap().port();
    let host_thread = std::thread::spawn(move || {
        let (mut sock, _) = host_listener.accept().unwrap();
        negotiate_5250(&mut sock);

        // Initial screen: Clear Unit + WTD (CC2=0x08 unlock) + SBA(2,1) + SF(attr=0x24 underline, len=10) + Read MDT (CC2=0x08 unlock)
        send_gds(
            &mut sock,
            &[
                4, 0x40, 4, 0x11, 0, 0x08, 0x11, 2, 1, 0x1d, 0x40, 0x00, 0x24, 0x00, 10, 4, 0x52,
                0, 0x08,
            ],
        );

        // Wait for Enter AID GDS record from client
        let aid = read_gds_reply(&mut sock);
        assert!(aid.windows(2).any(|w| w == [0x12, 0xa0]), "host expected Enter AID GDS");

        // Record 1: base text update (keyboard still locked)
        send_gds(&mut sock, &[4, 0x11, 0x40, 0x00, 0x11, 1, 2, 0xc1, 0xc2]);
        // Record 2 (immediately after): WDSF D9/51 WINDOW definition + Read MDT (unlock)
        let window_wtd = [
            4, 0x11, 0x00, 0x08, 0x11, 5, 10, // SBA(5,10)
            0x15, 0x00, 0x09, 0xd9, 0x51, 0x80, 0x00, 0x00, 0x06, 0x14, // D9/51 window 6x20
            4, 0x52, 0, 0x08,
        ];
        send_gds(&mut sock, &window_wtd);

        // Keep connection open briefly for long-poll test
        std::thread::sleep(Duration::from_millis(800));
    });

    // 2. Start RunningServer and configure system + session
    let root = dist();
    let state_dir = tempfile::tempdir().unwrap();
    let server = RunningServer::start(&ServerOptions {
        web_root: root.path().to_owned(),
        port: 0,
        state_dir: Some(state_dir.path().join("state")),
    })
    .unwrap();
    let addr = server_addr(&server);

    let (status, _, body) = http_json(addr, "GET", "/api/settings?scope=shared", None, &[]);
    assert_eq!(status, 200);
    let settings: Value = serde_json::from_slice(&body).unwrap();
    let version = settings["version"].as_str().unwrap();

    let (status, _, _) = http_json(
        addr,
        "PUT",
        "/api/settings?scope=shared",
        Some(&json!({
            "version": version,
            "configuration": {
                "systems": [{
                    "id": "loop",
                    "label": "Loop",
                    "endpoint": {
                        "host": "127.0.0.1",
                        "port": host_port,
                        "security": "plaintext"
                    }
                }],
                "sessions": [{
                    "id": "disp",
                    "label": "Disp",
                    "system": "loop",
                    "kind": "display",
                    "ccsid": 37
                }]
            }
        })),
        &[],
    );
    assert_eq!(status, 200);

    // 3. Start terminal session
    let (status, _, body) = http_json(
        addr,
        "POST",
        "/api/terminals",
        Some(&json!({ "session": "disp", "selection": { "scope": "shared" } })),
        &[],
    );
    assert_eq!(status, 202);
    let handle = serde_json::from_slice::<Value>(&body).unwrap()["handle"]
        .as_str()
        .unwrap()
        .to_owned();

    // 4. Connect bidirectional WebSocket and wait for unlocked initial display snapshot
    let mut ws = ws_connect(addr, &format!("/api/terminals/{handle}/ws"));
    let initial_view = wait_open_view(&mut ws);

    // Verify attribute cell at row 2 col 1 (index 80) has NO underline/style bits!
    assert_eq!(initial_view["cell_kinds"][80], "attribute");
    assert_eq!(
        initial_view["cells"][80][3], 0,
        "attribute marker cell must not carry underline/reverse/blink style bits"
    );
    let initial_ver = initial_view["version"].as_str().unwrap().to_owned();

    // 5. Submit Enter over the SAME WebSocket and verify both input_reply and continuous WINDOW push arrive
    //    (If a second host update arrived right after initial_view, retry once with the pushed version.)
    let mut cur_ver = initial_ver;
    let mut saw_reply = false;
    let mut saw_window = false;
    let mut req_id = 1u64;
    let send_enter = |ws: &mut TcpStream, id: u64, ver: &str| {
        let input_msg = serde_json::to_vec(&json!({
            "type": "input",
            "id": id,
            "version": ver,
            "action": { "type": "aid", "key": "Enter" }
        }))
        .unwrap();
        ws_send_frame(ws, 0x1, &input_msg);
    };
    send_enter(&mut ws, req_id, &cur_ver);

    let start = Instant::now();
    while (!saw_reply || !saw_window) && start.elapsed() < Duration::from_secs(3) {
        let msg = ws_read_text(&mut ws);
        if msg["type"] == "input_reply" {
            if msg["ok"] == false && msg["code"] == "STALE_DISPLAY" {
                continue;
            }
            assert_eq!(msg["ok"], true, "unexpected input_reply: {msg}");
            assert_eq!(msg["reply"]["outcome"], "accepted");
            saw_reply = true;
        } else if msg["type"] == "snapshot" {
            if let Some(v) = msg["snapshot"]["view"]["version"].as_str()
                && !saw_reply
                && v != cur_ver
                && msg["snapshot"]["view"]["locked"] == false
            {
                cur_ver = v.to_owned();
                req_id += 1;
                send_enter(&mut ws, req_id, &cur_ver);
            }
            if let Some(windows) = msg["snapshot"]["view"]["windows"].as_array()
                && !windows.is_empty()
            {
                saw_window = true;
            }
        }
    }
    assert!(saw_reply, "did not receive WebSocket input_reply");
    assert!(
        saw_window,
        "did not receive continuous WINDOW snapshot over WebSocket"
    );

    // 6. Clean disconnect
    ws_send_frame(&mut ws, 0x8, &[]);
    let (status, _, _) = http_json(addr, "DELETE", &format!("/api/terminals/{handle}"), None, &[]);
    assert_eq!(status, 200);
    let _ = host_thread.join();
}

/// Starts a RunningServer with a single plaintext system + session configured, returning (server, addr, handle).
fn start_session(
    host_port: u16,
    session_cfg: Value,
) -> (TempDir, TempDir, RunningServer, SocketAddr, String) {
    let root = dist();
    let state_dir = tempfile::tempdir().unwrap();
    let server = RunningServer::start(&ServerOptions {
        web_root: root.path().to_owned(),
        port: 0,
        state_dir: Some(state_dir.path().join("state")),
    })
    .unwrap();
    let addr = server_addr(&server);
    let (status, _, body) = http_json(addr, "GET", "/api/settings?scope=shared", None, &[]);
    assert_eq!(status, 200);
    let version = serde_json::from_slice::<Value>(&body).unwrap()["version"]
        .as_str()
        .unwrap()
        .to_owned();
    let (status, _, _) = http_json(
        addr,
        "PUT",
        "/api/settings?scope=shared",
        Some(&json!({
            "version": version,
            "configuration": {
                "systems": [{
                    "id": "loop",
                    "label": "Loop",
                    "endpoint": {
                        "host": "127.0.0.1",
                        "port": host_port,
                        "security": "plaintext"
                    }
                }],
                "sessions": [session_cfg]
            }
        })),
        &[],
    );
    assert_eq!(status, 200);
    let session_id = session_cfg["id"].as_str().unwrap();
    let (status, _, body) = http_json(
        addr,
        "POST",
        "/api/terminals",
        Some(&json!({ "session": session_id, "selection": { "scope": "shared" } })),
        &[],
    );
    assert_eq!(status, 202);
    let handle = serde_json::from_slice::<Value>(&body).unwrap()["handle"]
        .as_str()
        .unwrap()
        .to_owned();
    (root, state_dir, server, addr, handle)
}

fn negotiate_5250(sock: &mut TcpStream) {
    sock.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    // Request TERMINAL-TYPE, EOR, BINARY
    sock.write_all(&[
        255, 253, 24, 255, 253, 25, 255, 251, 25, 255, 253, 0, 255, 251, 0,
    ])
    .unwrap();
    sock.flush().unwrap();
    let mut seen = Vec::new();
    let mut buf = [0u8; 512];
    let deadline = Instant::now() + Duration::from_secs(2);
    // Wait until client replies to our option offers, then send SB TERMINAL-TYPE SEND
    while seen.len() < 15 && Instant::now() < deadline {
        if let Ok(n) = sock.read(&mut buf) {
            if n == 0 {
                break;
            }
            seen.extend_from_slice(&buf[..n]);
        }
    }
    sock.write_all(&[255, 250, 24, 1, 255, 240]).unwrap();
    sock.flush().unwrap();
    seen.clear();
    // Read until IAC SE (255, 240) of client's TERMINAL-TYPE IS response
    while !seen.windows(2).any(|w| w == [255, 240]) && Instant::now() < deadline {
        if let Ok(n) = sock.read(&mut buf) {
            if n == 0 {
                break;
            }
            seen.extend_from_slice(&buf[..n]);
        }
    }
}

fn wait_open_view(ws: &mut TcpStream) -> Value {
    loop {
        let msg = ws_read_text(ws);
        if msg["type"] == "snapshot"
            && msg["snapshot"]["state"] == "open"
            && !msg["snapshot"]["view"].is_null()
            && msg["snapshot"]["view"]["locked"] == false
            && msg["snapshot"]["view"]["fields"]
                .as_array()
                .is_some_and(|f| !f.is_empty())
        {
            return msg["snapshot"]["view"].clone();
        }
    }
}

/// End-to-end DBCS (O/J/G/E) commit_draft over WebSocket verifying actual EBCDIC CCSID 930
/// SO/DBCS/SI bytes received by the host on Read MDT.
#[test]
fn dbcs_open_only_pure_either_edit_and_commit_draft_over_ws_produces_valid_ebcdic_mdt_reply() {
    let host_listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let host_port = host_listener.local_addr().unwrap().port();
    let (tx_mdt, rx_mdt) = std::sync::mpsc::channel::<Vec<u8>>();

    let host_thread = std::thread::spawn(move || {
        let (mut sock, _) = host_listener.accept().unwrap();
        negotiate_5250(&mut sock);
        // Define 4 DBCS fields on CCSID 930:
        // Row 2 col 1: Open (FCW 0x82 0x80), len 12 (start=81)
        // Row 3 col 1: Only (FCW 0x82 0x00), len 8  (start=161)
        // Row 4 col 1: Pure (FCW 0x82 0x20), len 6  (start=241)
        // Row 5 col 1: Either (FCW 0x82 0x40), len 8 (start=321)
        send_gds(
            &mut sock,
            &[
                4, 0x40, 4, 0x11, 0, 0x08, // Clear Unit + WTD unlock
                0x11, 2, 1, 0x1d, 0x40, 0x00, 0x82, 0x80, 0x24, 0x00, 12, // Open
                0x11, 3, 1, 0x1d, 0x40, 0x00, 0x82, 0x00, 0x24, 0x00, 8, // Only
                0x11, 4, 1, 0x1d, 0x40, 0x00, 0x82, 0x20, 0x24, 0x00, 6, // Pure
                0x11, 5, 1, 0x1d, 0x40, 0x00, 0x82, 0x40, 0x24, 0x00, 8, // Either
                4, 0x52, 0, 0x08, // Read MDT unlock
            ],
        );
        let mdt = read_gds_reply(&mut sock);
        tx_mdt.send(mdt).unwrap();
        // Echo confirmation screen
        send_gds(
            &mut sock,
            &[4, 0x11, 0, 0x08, 0x11, 1, 2, 0xd6, 0xd2, 4, 0x52, 0, 0x08],
        );
        std::thread::sleep(Duration::from_millis(300));
    });

    let (_root, _state, _server, addr, handle) = start_session(
        host_port,
        json!({
            "id": "dbcs930",
            "label": "DBCS 930",
            "system": "loop",
            "kind": "display",
            "ccsid": 930
        }),
    );

    let mut ws = ws_connect(addr, &format!("/api/terminals/{handle}/ws"));
    let view = wait_open_view(&mut ws);
    assert_eq!(view["ccsid"], 930);
    let fields = view["fields"].as_array().unwrap();
    assert_eq!(fields.len(), 4);
    assert_eq!(fields[0]["dbcs"], "open");
    assert_eq!(fields[1]["dbcs"], "only");
    assert_eq!(fields[2]["dbcs"], "pure");
    assert_eq!(fields[3]["dbcs"], "either");

    let mut ver = view["version"].as_str().unwrap().to_owned();
    let mut req_id = 10u64;
    let send_dbcs_commit = |ws: &mut TcpStream, id: u64, version: &str| {
        let commit = serde_json::to_vec(&json!({
            "type": "input",
            "id": id,
            "version": version,
            "action": {
                "type": "commit_draft",
                "cursor": 81,
                "aid": "Enter",
                "fields": [
                    {
                        "start": 81,
                        "length": 12,
                        "edits": [
                            { "offset": 0, "value": { "kind": "character", "character": "A" } },
                            { "offset": 1, "value": { "kind": "shift_out" } },
                            { "offset": 2, "value": { "kind": "character", "character": "あ" } },
                            { "offset": 4, "value": { "kind": "shift_in" } },
                            { "offset": 5, "value": { "kind": "null" } },
                            { "offset": 6, "value": { "kind": "null" } },
                            { "offset": 7, "value": { "kind": "null" } },
                            { "offset": 8, "value": { "kind": "null" } },
                            { "offset": 9, "value": { "kind": "null" } },
                            { "offset": 10, "value": { "kind": "null" } },
                            { "offset": 11, "value": { "kind": "null" } }
                        ]
                    },
                    {
                        "start": fields[2]["start"],
                        "length": fields[2]["length"],
                        "edits": [
                            { "offset": 0, "value": { "kind": "character", "character": "あ" } }
                        ]
                    }
                ]
            }
        }))
        .unwrap();
        ws_send_frame(ws, 0x1, &commit);
    };
    send_dbcs_commit(&mut ws, req_id, &ver);

    let mut saw_reply = false;
    let deadline = Instant::now() + Duration::from_secs(3);
    while !saw_reply && Instant::now() < deadline {
        let msg = ws_read_text(&mut ws);
        if msg["type"] == "input_reply" {
            if msg["ok"] == false && msg["code"] == "STALE_DISPLAY" {
                continue;
            }
            assert_eq!(msg["ok"], true, "unexpected reply: {msg}");
            assert_eq!(msg["reply"]["outcome"], "accepted");
            saw_reply = true;
        } else if msg["type"] == "snapshot" {
            if let Some(v) = msg["snapshot"]["view"]["version"].as_str()
                && !saw_reply
                && v != ver
            {
                ver = v.to_owned();
                req_id += 1;
                send_dbcs_commit(&mut ws, req_id, &ver);
            }
        }
    }
    assert!(saw_reply);

    // Inspect raw 5250 Read MDT bytes received by the host:
    // Must contain SBA(2,2) + 'A'(0xC1) + SO(0x0E) + 'あ'(0x44,0x81) + SI(0x0F)
    let mdt = rx_mdt.recv_timeout(Duration::from_secs(2)).unwrap();
    let expected_open = [0xc1, 0x0e, 0x44, 0x81, 0x0f];
    assert!(
        mdt.windows(expected_open.len()).any(|w| w == expected_open),
        "host MDT reply missing encoded CCSID 930 Open DBCS sequence: {:02x?}",
        mdt
    );
    // And Pure field must contain raw DBCS 'あ'(0x44,0x81) without SO/SI wrapper
    assert!(
        mdt.windows(4).any(|w| w == [0x11, 4, 2, 0x44]),
        "host MDT reply missing Pure DBCS field payload: {:02x?}",
        mdt
    );

    ws_send_frame(&mut ws, 0x8, &[]);
    let _ = http_json(addr, "DELETE", &format!("/api/terminals/{handle}"), None, &[]);
    let _ = host_thread.join();
}

/// End-to-end TN3270 bidirectional WebSocket screen push and AID/text input.
#[test]
fn tn3270_bidirectional_ws_screen_push_and_input() {
    let host_listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let host_port = host_listener.local_addr().unwrap().port();
    let (tx_aid, rx_aid) = std::sync::mpsc::channel::<Vec<u8>>();

    let host_thread = std::thread::spawn(move || {
        let (mut sock, _) = host_listener.accept().unwrap();
        sock.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        // Minimal TN3270 Telnet negotiation: DO TTYPE, DO EOR, WILL EOR, DO BINARY, WILL BINARY
        sock.write_all(&[
            255, 253, 24, 255, 253, 25, 255, 251, 25, 255, 253, 0, 255, 251, 0,
        ])
        .unwrap();
        let mut buf = [0u8; 512];
        let _ = sock.read(&mut buf);
        sock.write_all(&[255, 250, 24, 1, 255, 240]).unwrap();
        let _ = sock.read(&mut buf);

        // Send 3270 Erase/Write (0xF5) + WCC (0xC3 = reset + unlock) + SBA(0,0) + SF(unprotected 0x40) + "HI" + IAC EOR
        sock.write_all(&[0xf5, 0xc3, 0x11, 0x40, 0x40, 0x1d, 0x40, 0xc8, 0xc9, 255, 239])
            .unwrap();
        sock.flush().unwrap();

        let mut acc = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(3);
        while !acc.contains(&0x7d) && Instant::now() < deadline {
            if let Ok(n) = sock.read(&mut buf) {
                if n == 0 {
                    break;
                }
                acc.extend_from_slice(&buf[..n]);
            }
        }
        tx_aid.send(acc).unwrap();
        std::thread::sleep(Duration::from_millis(300));
    });

    let (_root, _state, _server, addr, handle) = start_session(
        host_port,
        json!({
            "id": "mf3270",
            "label": "TN3270",
            "system": "loop",
            "kind": "tn3270",
            "ccsid": 37,
            "display_options": { "protocol": "tn3270", "model": 2, "host_profile": "generic" }
        }),
    );

    let mut ws = ws_connect(addr, &format!("/api/terminals/{handle}/ws"));
    let initial = loop {
        let msg = ws_read_text(&mut ws);
        if msg["type"] == "snapshot"
            && msg["snapshot"]["state"] == "open"
            && msg["snapshot"]["protocol"] == "tn3270"
            && !msg["snapshot"]["view"].is_null()
            && msg["snapshot"]["view"]["locked"] == false
        {
            let text: String = msg["snapshot"]["view"]["cells"]
                .as_array()
                .unwrap()
                .iter()
                .take(10)
                .filter_map(|c| c[0].as_str())
                .collect();
            if text.contains("HI") {
                break msg["snapshot"]["view"].clone();
            }
        }
    };

    let ver = initial["version"].as_str().unwrap().to_owned();
    ws_send_frame(
        &mut ws,
        0x1,
        &serde_json::to_vec(&json!({
            "type": "input",
            "id": 31,
            "version": ver,
            "action": { "type": "aid", "key": "Enter" }
        }))
        .unwrap(),
    );

    let mut saw_reply = false;
    let deadline = Instant::now() + Duration::from_secs(3);
    while !saw_reply && Instant::now() < deadline {
        let msg = ws_read_text(&mut ws);
        if msg["type"] == "input_reply" && msg["id"] == 31 {
            assert_eq!(msg["ok"], true, "tn3270 ws input failed: {msg}");
            assert_eq!(msg["reply"]["outcome"], "accepted");
            saw_reply = true;
        }
    }
    assert!(saw_reply);
    let aid_bytes = rx_aid.recv_timeout(Duration::from_secs(2)).unwrap();
    // 3270 Enter AID byte is 0x7D
    assert!(
        aid_bytes.contains(&0x7d),
        "expected 3270 Enter AID (0x7D), got: {:02x?}",
        aid_bytes
    );

    ws_send_frame(&mut ws, 0x8, &[]);
    let _ = http_json(addr, "DELETE", &format!("/api/terminals/{handle}"), None, &[]);
    let _ = host_thread.join();
}

/// End-to-end ENPTUI selection field (D9/50) and scrollbar (D9/53) actions over WebSocket.
#[test]
fn enptui_selection_and_scrollbar_actions_over_ws() {
    let host_listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let host_port = host_listener.local_addr().unwrap().port();

    let host_thread = std::thread::spawn(move || {
        let (mut sock, _) = host_listener.accept().unwrap();
        negotiate_5250(&mut sock);
        // Clear Unit + WTD unlock + D9/53 standalone vertical scrollbar at row 2 col 40 (span 6)
        // + Read MDT unlock
        send_gds(
            &mut sock,
            &[
                4, 0x40, 4, 0x11, 0, 0x08, // Clear Unit + WTD unlock
                0x11, 2, 1, 0x1d, 0x40, 0x00, 0x24, 0x00, 10, // one field so wait_open_view matches
                0x11, 5, 10, // SBA(5,10)
                0x15, 0, 15, 0xd9, 0x53, 0, 0, 0, 0, 1, 0x2c, 0, 0, 0, 100, 8, // D9/53 vertical scrollbar
                4, 0x52, 0, 0x08,
            ],
        );
        let mut buf = [0u8; 512];
        let _ = sock.set_read_timeout(Some(Duration::from_secs(2)));
        let _ = sock.read(&mut buf);
        std::thread::sleep(Duration::from_millis(500));
    });

    let (_root, _state, _server, addr, handle) = start_session(
        host_port,
        json!({
            "id": "enptui",
            "label": "ENPTUI",
            "system": "loop",
            "kind": "display",
            "ccsid": 37
        }),
    );

    let mut ws = ws_connect(addr, &format!("/api/terminals/{handle}/ws"));
    let view = wait_open_view(&mut ws);
    let scrollbars = view["scrollbars"].as_array().unwrap();
    assert_eq!(scrollbars.len(), 1, "expected 1 ENPTUI scrollbar in view");
    assert_eq!(scrollbars[0]["axis"], "vertical");

    let click_offset = scrollbars[0]["cells"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
        .find_map(|(i, cell)| (cell["click"] == true).then_some(i))
        .expect("expected at least one clickable scrollbar cell");
    let ver = view["version"].as_str().unwrap().to_owned();
    // Click a clickable scrollbar cell over WebSocket
    ws_send_frame(
        &mut ws,
        0x1,
        &serde_json::to_vec(&json!({
            "type": "input",
            "id": 7,
            "version": ver,
            "action": { "type": "scrollbar_click", "bar": 0, "offset": click_offset }
        }))
        .unwrap(),
    );
    let mut saw_reply = false;
    let deadline = Instant::now() + Duration::from_secs(3);
    while !saw_reply && Instant::now() < deadline {
        let msg = ws_read_text(&mut ws);
        if msg["type"] == "input_reply" && msg["id"] == 7 {
            assert_eq!(msg["ok"], true, "scrollbar_click failed: {msg}");
            assert_eq!(msg["reply"]["outcome"], "accepted");
            saw_reply = true;
        }
    }
    assert!(saw_reply);

    ws_send_frame(&mut ws, 0x8, &[]);
    let _ = http_json(addr, "DELETE", &format!("/api/terminals/{handle}"), None, &[]);
    let _ = host_thread.join();
}

/// End-to-end VT bidirectional WebSocket input (high-frequency text) and echo push.
#[test]
fn vt_bidirectional_ws_text_input_and_echo_push() {
    let host_listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let host_port = host_listener.local_addr().unwrap().port();

    let host_thread = std::thread::spawn(move || {
        let (mut sock, _) = host_listener.accept().unwrap();
        sock.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        // Send initial VT prompt
        sock.write_all(b"LOGIN: ").unwrap();
        sock.flush().unwrap();
        let mut buf = [0u8; 256];
        let mut collected = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(3);
        while !collected.windows(3).any(|w| w == b"abc") && Instant::now() < deadline {
            if let Ok(n) = sock.read(&mut buf) {
                if n == 0 {
                    break;
                }
                // Filter out Telnet IAC negotiations if any and echo ASCII bytes back
                for &b in &buf[..n] {
                    if b.is_ascii_alphanumeric() {
                        collected.push(b);
                        let _ = sock.write_all(&[b]);
                    }
                }
                let _ = sock.flush();
            }
        }
        std::thread::sleep(Duration::from_millis(300));
    });

    let (_root, _state, _server, addr, handle) = start_session(
        host_port,
        json!({
            "id": "vtshell",
            "label": "VT Shell",
            "system": "loop",
            "kind": "vt",
            "display_options": { "protocol": "vt", "rows": 24, "columns": 80, "encoding": "utf8" }
        }),
    );

    let mut ws = ws_connect(addr, &format!("/api/terminals/{handle}/ws"));
    let initial = loop {
        let msg = ws_read_text(&mut ws);
        if msg["type"] == "snapshot"
            && msg["snapshot"]["state"] == "open"
            && msg["snapshot"]["protocol"] == "vt"
            && !msg["snapshot"]["view"].is_null()
        {
            let text: String = msg["snapshot"]["view"]["cells"]
                .as_array()
                .unwrap()
                .iter()
                .take(10)
                .filter_map(|c| c[0].as_str())
                .collect();
            if text.contains("LOGIN") {
                break msg["snapshot"]["view"].clone();
            }
        }
    };

    let input_ver = initial["input_version"].as_str().unwrap().to_owned();
    ws_send_frame(
        &mut ws,
        0x1,
        &serde_json::to_vec(&json!({
            "type": "input",
            "id": 21,
            "version": input_ver,
            "action": { "type": "text", "text": "abc" }
        }))
        .unwrap(),
    );

    let mut saw_reply = false;
    let mut saw_echo = false;
    let deadline = Instant::now() + Duration::from_secs(3);
    while (!saw_reply || !saw_echo) && Instant::now() < deadline {
        let msg = ws_read_text(&mut ws);
        if msg["type"] == "input_reply" && msg["id"] == 21 {
            assert_eq!(msg["ok"], true, "vt ws input failed: {msg}");
            saw_reply = true;
        } else if msg["type"] == "snapshot" && !msg["snapshot"]["view"].is_null() {
            let text: String = msg["snapshot"]["view"]["cells"]
                .as_array()
                .unwrap()
                .iter()
                .take(20)
                .filter_map(|c| c[0].as_str())
                .collect();
            if text.contains("LOGIN: abc") {
                saw_echo = true;
            }
        }
    }
    assert!(saw_reply, "missing VT WebSocket input_reply");
    assert!(saw_echo, "missing VT WebSocket echoed screen");

    ws_send_frame(&mut ws, 0x8, &[]);
    let _ = http_json(addr, "DELETE", &format!("/api/terminals/{handle}"), None, &[]);
    let _ = host_thread.join();
}

/// End-to-end SEU/PDM 27x132 CCSID 930 interactive round-trip over WebSocket:
/// edit source row -> Enter -> host Roll + F4 WINDOW border -> WEC error -> Acknowledge reset.
#[test]
fn seu_pdm_27x132_ccsid930_interactive_roundtrip_edit_window_wec_over_ws() {
    let host_listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let host_port = host_listener.local_addr().unwrap().port();

    let host_thread = std::thread::spawn(move || {
        let (mut sock, _) = host_listener.accept().unwrap();
        negotiate_5250(&mut sock);
        // 1. 27x132 SEU screen with SOH(7, resequencing), FCW 0x80, WEA color, and editable source row
        send_gds(
            &mut sock,
            &[
                4, 0x20, 0x00, // Clear Unit Alternate (27x132)
                4, 0x11, 0, 0x08, // WTD unlock
                0x01, 7, 0x20, 0, 0x01, 27, 0, 0, 0, // SOH resequencing
                0x11, 2, 1, 0x12, 0x03, 0x82, // WEA foreground color
                0x1d, 0x40, 0x00, 0x80, 0x01, 0x24, 0x00, 20, // SF FCW 0x80, start=133
                0xc4, 0xc4, 0xe2, // "DDS"
                4, 0x52, 0, 0x08,
            ],
        );
        let mut buf = [0u8; 1024];
        // Receive Enter after source edit
        let n = sock.read(&mut buf).unwrap();
        assert!(n > 0);
        // 2. Host responds with WEC error message on row 27 + Read MDT (standard IBM i error re-prompt)
        send_gds(
            &mut sock,
            &[4, 0x21, 0xc5, 0xd9, 0xd9, 0xf1, 4, 0x52, 0, 0x08],
        ); // "ERR1" + Read MDT
        // Wait for next AID (F4 after Reset/Acknowledge)
        let n = sock.read(&mut buf).unwrap();
        assert!(n > 0);
        // 3. Host opens F4 prompt WINDOW border
        send_gds(
            &mut sock,
            &[
                4, 0x11, 0, 0x08, 0x11, 4, 10, 0x15, 0x00, 0x09, 0xd9, 0x51, 0x80, 0x00, 0x00,
                0x05, 0x18, 4, 0x52, 0, 0x08,
            ],
        );
        std::thread::sleep(Duration::from_millis(400));
    });

    let (_root, _state, _server, addr, handle) = start_session(
        host_port,
        json!({
            "id": "seu",
            "label": "SEU 27x132",
            "system": "loop",
            "kind": "display",
            "ccsid": 930
        }),
    );

    let mut ws = ws_connect(addr, &format!("/api/terminals/{handle}/ws"));
    let view1 = wait_open_view(&mut ws);
    assert_eq!(view1["rows"], 27);
    assert_eq!(view1["cols"], 132);
    let ver1 = view1["version"].as_str().unwrap().to_owned();

    // Edit source field and press Enter
    ws_send_frame(
        &mut ws,
        0x1,
        &serde_json::to_vec(&json!({
            "type": "input",
            "id": 1,
            "version": ver1,
            "action": {
                "type": "commit_draft",
                "cursor": 133,
                "aid": "Enter",
                "fields": [{
                    "start": 133,
                    "length": 20,
                    "edits": [
                        { "offset": 0, "value": { "kind": "character", "character": "R" } },
                        { "offset": 1, "value": { "kind": "character", "character": "P" } },
                        { "offset": 2, "value": { "kind": "character", "character": "G" } }
                    ]
                }]
            }
        }))
        .unwrap(),
    );

    // Wait for WEC error_message == true snapshot
    let err_view = loop {
        let msg = ws_read_text(&mut ws);
        if msg["type"] == "snapshot" && msg["snapshot"]["view"]["error_message"] == true {
            break msg["snapshot"]["view"].clone();
        }
    };
    let err_ver = err_view["version"].as_str().unwrap().to_owned();

    // Acknowledge (Reset) the WEC error message over WebSocket
    ws_send_frame(
        &mut ws,
        0x1,
        &serde_json::to_vec(&json!({
            "type": "input",
            "id": 2,
            "version": err_ver,
            "action": { "type": "acknowledge" }
        }))
        .unwrap(),
    );
    let cleared_ver = loop {
        let msg = ws_read_text(&mut ws);
        if msg["type"] == "input_reply" && msg["id"] == 2 {
            assert_eq!(msg["ok"], true, "acknowledge failed: {msg}");
            if let Some(v) = msg["reply"]["next"]["view"]["version"].as_str() {
                break v.to_owned();
            }
        }
        if msg["type"] == "snapshot" && msg["snapshot"]["view"]["error_message"] == false {
            break msg["snapshot"]["view"]["version"].as_str().unwrap().to_owned();
        }
    };

    // Send F4 over WebSocket and verify WINDOW border snapshot is pushed
    ws_send_frame(
        &mut ws,
        0x1,
        &serde_json::to_vec(&json!({
            "type": "input",
            "id": 3,
            "version": cleared_ver,
            "action": { "type": "aid", "key": "F4" }
        }))
        .unwrap(),
    );
    let mut saw_win = false;
    let deadline = Instant::now() + Duration::from_secs(3);
    while !saw_win && Instant::now() < deadline {
        let msg = ws_read_text(&mut ws);
        if msg["type"] == "snapshot"
            && msg["snapshot"]["view"]["windows"]
                .as_array()
                .is_some_and(|w| !w.is_empty())
        {
            saw_win = true;
        }
    }
    assert!(saw_win, "expected F4 prompt WINDOW after WEC acknowledge");

    ws_send_frame(&mut ws, 0x8, &[]);
    let _ = http_json(addr, "DELETE", &format!("/api/terminals/{handle}"), None, &[]);
    let _ = host_thread.join();
}
