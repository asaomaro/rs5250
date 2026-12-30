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
        sock.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        // Telnet negotiation
        sock.write_all(&[255, 253, 24, 255, 253, 25, 255, 251, 25, 255, 253, 0, 255, 251, 0])
            .unwrap();
        let mut buf = [0u8; 512];
        let _ = sock.read(&mut buf);
        sock.write_all(&[255, 250, 24, 1, 255, 240]).unwrap();
        let _ = sock.read(&mut buf);

        // Initial screen: Clear Unit + WTD (CC2=0x08 unlock) + SBA(2,1) + SF(attr=0x24 underline, len=10) + Read MDT (CC2=0x08 unlock)
        send_gds(
            &mut sock,
            &[
                4, 0x40, 4, 0x11, 0, 0x08, 0x11, 2, 1, 0x1d, 0x40, 0x00, 0x24, 0x00, 10, 4, 0x52,
                0, 0x08,
            ],
        );

        // Wait for Enter AID record from client
        let n = sock.read(&mut buf).unwrap();
        assert!(n > 0, "host expected Enter AID");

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

    // 4. Connect bidirectional WebSocket and wait for initial open display snapshot
    let mut ws = ws_connect(addr, &format!("/api/terminals/{handle}/ws"));
    let initial_view = loop {
        let msg = ws_read_text(&mut ws);
        if msg["type"] == "snapshot"
            && msg["snapshot"]["state"] == "open"
            && !msg["snapshot"]["view"].is_null()
        {
            break msg["snapshot"]["view"].clone();
        }
    };

    // Verify attribute cell at row 2 col 1 (index 80) has NO underline/style bits!
    assert_eq!(initial_view["cell_kinds"][80], "attribute");
    assert_eq!(
        initial_view["cells"][80][3], 0,
        "attribute marker cell must not carry underline/reverse/blink style bits"
    );
    let initial_ver = initial_view["version"].as_str().unwrap().to_owned();

    // 5. Submit Enter over the SAME WebSocket and verify both input_reply and continuous WINDOW push arrive
    let input_msg = serde_json::to_vec(&json!({
        "type": "input",
        "id": 1,
        "version": initial_ver,
        "action": { "type": "aid", "key": "Enter" }
    }))
    .unwrap();
    ws_send_frame(&mut ws, 0x1, &input_msg);

    let mut saw_reply = false;
    let mut saw_window = false;
    let start = Instant::now();
    while (!saw_reply || !saw_window) && start.elapsed() < Duration::from_secs(3) {
        let msg = ws_read_text(&mut ws);
        if msg["type"] == "input_reply" {
            assert_eq!(msg["id"], 1);
            assert_eq!(msg["ok"], true, "unexpected input_reply: {msg}");
            assert_eq!(msg["reply"]["outcome"], "accepted");
            saw_reply = true;
        } else if msg["type"] == "snapshot" {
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
