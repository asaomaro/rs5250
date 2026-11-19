//! This peer checks the compiled scenario's service, terminal prefix and absence-only boundary.
use super::{document, peer, process};
use serde_json::{Value, json};
use std::{
    io::Write,
    net::{TcpListener, TcpStream},
    thread,
};

const STEPS: [&str; 4] = [
    "data_queue_open",
    "absent_attributes",
    "absent_peek",
    "data_queue_closed",
];
const OBJECT: &[u8] = b"DQCANARY";
const TARGET: [u8; 20] = [
    0xc4, 0xd8, 0xc3, 0xc1, 0xd5, 0xc1, 0xd9, 0xe8, 0x40, 0x40, 0xd8, 0xe3, 0xc5, 0xd4, 0xd7, 0x40,
    0x40, 0x40, 0x40, 0x40,
];

fn configure(signon: u16, service: u16) -> Value {
    json!({"host":[49,50,55,46,48,46,48,46,49],"security":"plaintext","ca":[],
        "ports":{"signon":signon,"data_queue":service},"timeout_ms":2000})
}

fn input(config: Value) -> Value {
    let mut value: Value = serde_json::from_slice(&peer::input(config)).unwrap();
    value["scenario"] = json!("data_queue");
    value["data_queue_name"] = json!(OBJECT);
    value["data_queue_ccsid"] = json!(273);
    value
}

fn start(handler: impl FnOnce(TcpStream) + Send + 'static) -> (Value, thread::JoinHandle<()>) {
    let auth = TcpListener::bind("127.0.0.1:0").unwrap();
    let service = TcpListener::bind("127.0.0.1:0").unwrap();
    let config = configure(
        auth.local_addr().unwrap().port(),
        service.local_addr().unwrap().port(),
    );
    let task = thread::spawn(move || {
        peer::signon(&auth);
        let mut socket = peer::authenticated_service(&service, 0xe007);
        let wire = peer::request(&mut socket, 0, 1);
        assert_eq!(wire[6..8], [0xe0, 7]);
        assert_eq!(wire[16..18], [0, 6]);
        assert_eq!(wire[20..], [0, 0, 0, 1, 0, 0]);
        let template = [0xf0, 0, 0xe5, 0xf7, 0xd9, 0xf5, 0xd4, 0xf0, 0, 0];
        answer(&mut socket, 0x8000, 1, &template, &[]);
        handler(socket);
    });
    (config, task)
}

fn answer(
    stream: &mut TcpStream,
    id: u16,
    correlation: u32,
    template: &[u8],
    parameters: &[(u16, Vec<u8>)],
) {
    stream
        .write_all(&peer::frame(0xe007, id, correlation, template, parameters))
        .unwrap();
}

fn absence(stream: &mut TcpStream, correlation: u32, authority: bool) {
    let mut diagnostic = vec![
        0xc3,
        0xd7,
        0xc6,
        0xf9,
        0xf8,
        0xf0,
        if authority { 0xf2 } else { 0xf1 },
    ];
    diagnostic.extend_from_slice(b"DIAGNOSTIC_CANARY");
    answer(
        stream,
        0x8002,
        correlation,
        &[0xf0, 1],
        &[(0x5000, diagnostic)],
    );
}

fn scenario(mut stream: TcpStream, case: usize) {
    let wire = peer::request(&mut stream, 1, 2);
    assert_eq!(wire[16..18], [0, 20]);
    assert_eq!(wire[20..], TARGET);
    if case == 1 {
        let mut template = [0x40; 61];
        template[..11].copy_from_slice(&[0xf0, 0, 0, 0, 0, 1, 0xf0, 0xf0, 0, 0, 0xf0]);
        template[11..29].copy_from_slice(b"DESCRIPTION_CANARY");
        answer(&mut stream, 0x8001, 2, &template, &[]);
    } else if case == 2 {
        absence(&mut stream, 2, true);
    } else {
        absence(&mut stream, 2, false);
        let wire = peer::request(&mut stream, 2, 3);
        assert_eq!(wire[16..18], [0, 28]);
        assert_eq!(wire[20..40], TARGET);
        assert_eq!(wire[40..], [0xf0, 0, 0, 0, 0, 0, 0, 0xf1]);
        if case == 3 {
            answer(&mut stream, 0x8002, 3, &[0xf0, 6], &[]);
        } else {
            absence(&mut stream, 3, false);
        }
    }
    peer::closed(&mut stream);
}

#[test]
fn compiled_data_queue_receipt_is_private_and_stops_before_peek_without_proven_absence() {
    for case in 0..4 {
        let (config, host) = start(move |stream| scenario(stream, case));
        let result = process::run_bytes(serde_json::to_vec(&input(config)).unwrap(), &[], false);
        let receipt = document(result, i32::from(case != 0));
        let expected = if case == 0 {
            json!({"version":1,"scenario":"data_queue","ok":true,"steps":STEPS,"failure":null})
        } else {
            let before = if case == 3 { 2 } else { 1 };
            json!({"version":1,"scenario":"data_queue","ok":false,"steps":&STEPS[..before],
                "failure":{"step":STEPS[before],"kind":"absence_unconfirmed"}})
        };
        assert_eq!(receipt, expected);
        host.join().unwrap();
    }
}

#[test]
fn compiled_data_queue_invalid_scope_and_settings_never_connect() {
    let auth = TcpListener::bind("127.0.0.1:0").unwrap();
    auth.set_nonblocking(true).unwrap();
    let port = auth.local_addr().unwrap().port();
    for (field, value) in [
        ("data_queue_name", json!(b"LIB/QUEUE".as_slice())),
        ("data_queue_name", json!(b"lowercase".as_slice())),
        ("data_queue_name", json!(b"A1234567890".as_slice())),
        ("data_queue_name", json!(b"1QUEUE".as_slice())),
        ("data_queue_name", json!([])),
        ("data_queue_name", json!([65, 256])),
        ("data_queue_name", json!("DQCANARY")),
        ("data_queue_ccsid", json!(1208)),
        ("data_queue_ccsid", json!("273")),
        ("data_queue_library", json!("OTHERLIB")),
        ("scenario", json!("read_only")),
    ] {
        let mut payload = input(configure(port, port));
        payload[field] = value;
        let result = process::run_bytes(serde_json::to_vec(&payload).unwrap(), &[], false);
        assert_eq!(
            document(result, 2),
            json!({"version":1,"error":"invalid_request"})
        );
        assert!(
            matches!(auth.accept(), Err(error) if error.kind() == std::io::ErrorKind::WouldBlock)
        );
    }
}
