//! The compiled spool scenario uses separate Command and Print sessions and an independent wire fixture.
use super::{
    document,
    lists_peer::{close, command, info, page, response, text},
    peer, process,
};
use serde_json::{Value, json};
use std::{
    io::Write,
    net::{TcpListener, TcpStream},
    thread,
    time::Duration,
};

const HANDLE: &[u8] = b"SPOOL_CANARY";
const USER: &str = "USERCANARY";
const STEPS: [&str; 10] = [
    "command_open",
    "own_list",
    "command_closed",
    "print_open",
    "scs_attributes",
    "no_waiting_message",
    "eof",
    "spool_closed",
    "scs_decoded",
    "print_closed",
];

/// A spool probe must acquire separate authenticated Command and NetPrint conversations.
fn start_spool(
    command: impl FnOnce(TcpStream) + Send + 'static,
    printer: Option<fn(TcpStream)>,
) -> (Value, thread::JoinHandle<()>) {
    let auth = TcpListener::bind("127.0.0.1:0").unwrap();
    let command_service = TcpListener::bind("127.0.0.1:0").unwrap();
    let print_service = TcpListener::bind("127.0.0.1:0").unwrap();
    let cfg = json!({"host":[49,50,55,46,48,46,48,46,49],"security":"plaintext","ca":[],
        "ports":{"signon":auth.local_addr().unwrap().port(),"command":command_service.local_addr().unwrap().port(),
        "print":print_service.local_addr().unwrap().port()},"timeout_ms":2000});
    let task = thread::spawn(move || {
        peer::signon(&auth);
        let mut stream = peer::authenticated_service(&command_service, 0xe008);
        peer::command_attributes(&mut stream);
        command(stream);
        if let Some(printer) = printer {
            peer::signon(&auth);
            printer(peer::authenticated_service(&print_service, 0xe003));
        }
    });
    (cfg, task)
}
fn input(config: Value) -> Vec<u8> {
    let mut request: Value = serde_json::from_slice(&peer::input(config)).unwrap();
    request["scenario"] = json!("spool");
    request["user"] = json!(USER.encode_utf16().collect::<Vec<_>>());
    serde_json::to_vec(&request).unwrap()
}

fn spool_entry(user: &str) -> Vec<u8> {
    let mut row = vec![0; 136];
    for (start, end, value) in [
        (0, 10, "JOBCANARY"),
        (10, 20, user),
        (20, 26, "000417"),
        (26, 36, "QPRINT"),
        (44, 51, "1261101"),
        (51, 57, "123456"),
        (58, 68, "TESTSYS"),
        (68, 78, "PRIVATE"),
        (78, 88, "*STD"),
        (88, 98, "QPRINT"),
        (98, 108, "QGPL"),
    ] {
        row[start..end].copy_from_slice(&text(value, end - start));
    }
    row[36..40].copy_from_slice(&5_i32.to_be_bytes());
    row[40..44].copy_from_slice(&1_i32.to_be_bytes());
    row[128] = 0x40;
    row
}

fn list(stream: &mut TcpStream, user: &str) {
    let args = command(stream, 2, "QGYOLSPL");
    assert_eq!(args[5].2[4..14], text("*CURRENT", 10));
    assert_eq!(args[7].2, text("OSPL0300", 8));
    response(stream, 2, &[info(1, 136, 0), vec![0; 8]]);
    page(stream, 3, 1, 1, spool_entry(user));
    close(stream, 4);
}

fn raw_text(value: &str) -> Vec<u8> {
    let mut bytes = text(value, value.len());
    bytes.push(0);
    bytes
}
fn attributes(fields: &[(u16, u16, Vec<u8>)]) -> Vec<u8> {
    let mut output = vec![0; 4 + 12 * fields.len()];
    output[..2].copy_from_slice(&(fields.len() as u16).to_be_bytes());
    output[2..4].copy_from_slice(&12_u16.to_be_bytes());
    for (i, (id, kind, value)) in fields.iter().enumerate() {
        let disp = (output.len() + 6) as u32;
        let record = &mut output[4 + i * 12..16 + i * 12];
        record[..2].copy_from_slice(&id.to_be_bytes());
        record[2..4].copy_from_slice(&kind.to_be_bytes());
        record[4..8].copy_from_slice(&(value.len() as u32).to_be_bytes());
        record[8..12].copy_from_slice(&disp.to_be_bytes());
        output.extend_from_slice(value);
    }
    output
}
fn integer(id: u16, n: i32) -> (u16, u16, Vec<u8>) {
    (id, 3, n.to_be_bytes().to_vec())
}
fn string(id: u16, value: &str) -> (u16, u16, Vec<u8>) {
    (id, 5, raw_text(value))
}
fn id() -> Vec<u8> {
    attributes(&[
        string(104, "QPRINT"),
        integer(105, 5),
        string(59, "JOBCANARY"),
        string(62, USER),
        string(60, "000417"),
        string(251, "TESTSYS"),
        string(34, "1261101"),
        string(110, "123456"),
    ])
}
fn print_message(stream: &mut TcpStream, seq: u32, role: u16, action: u16) -> Vec<(u16, Vec<u8>)> {
    let request = peer::request(stream, role, seq);
    assert_eq!(&request[6..8], &0xe003_u16.to_be_bytes());
    assert_eq!(&request[16..18], &12_u16.to_be_bytes());
    assert_eq!(&request[20..22], &action.to_be_bytes());
    assert_eq!(&request[22..32], &[0; 10]);
    let mut tail = &request[32..];
    let mut cps = Vec::new();
    while !tail.is_empty() {
        let len = u32::from_be_bytes(tail[0..4].try_into().unwrap()) as usize;
        let cp = u16::from_be_bytes(tail[4..6].try_into().unwrap());
        cps.push((cp, tail[6..len].to_vec()));
        tail = &tail[len..];
    }
    cps
}
fn send(stream: &mut TcpStream, seq: u32, role: u16, action: u16, rc: u16, cps: &[(u16, Vec<u8>)]) {
    let mut template = [0; 12];
    template[..2].copy_from_slice(&action.to_be_bytes());
    if role == 1 && action == 3 {
        template[2..6].copy_from_slice(&0x4000_0000_u32.to_be_bytes());
    }
    template[6..8].copy_from_slice(&rc.to_be_bytes());
    stream
        .write_all(&peer::frame(0xe003, role | 0x8000, seq, &template, cps))
        .unwrap();
}
fn spool_send(stream: &mut TcpStream, seq: u32, action: u16, rc: u16, cps: &[(u16, Vec<u8>)]) {
    send(stream, seq, 1, action, rc, cps);
}
fn bootstrap(stream: &mut TcpStream) {
    print_message(stream, 1, 8, 15);
    send(stream, 1, 8, 15, 0, &[(8, attributes(&[integer(138, 37)]))]);
    print_message(stream, 2, 8, 14);
    send(
        stream,
        2,
        8,
        14,
        0,
        &[(8, attributes(&[string(180, "2924")]))],
    );
    print_message(stream, 3, 8, 15);
    let details = attributes(&[
        string(59, "PRTCANARY"),
        string(60, "009917"),
        string(62, USER),
        string(141, "V7R5M1"),
    ]);
    send(stream, 3, 8, 15, 0, &[(8, details)]);
}
fn metadata(stream: &mut TcpStream, seq: u32) {
    let request = print_message(stream, seq, 1, 15);
    assert_eq!(request[0], (1, id()));
    let attrs = attributes(&[string(90, "*SCS"), integer(125, 999), integer(334, 37)]);
    spool_send(stream, seq, 15, 0, &[(8, attrs)]);
}
fn before_read(stream: &mut TcpStream) {
    bootstrap(stream);
    metadata(stream, 4);
    assert_eq!(print_message(stream, 5, 1, 17)[0], (1, id()));
    spool_send(stream, 5, 17, 14, &[]);
    assert_eq!(print_message(stream, 6, 1, 2)[0], (1, id()));
    spool_send(stream, 6, 2, 0, &[(12, HANDLE.to_vec())]);
    metadata(stream, 7);
}
fn data_request(stream: &mut TcpStream, seq: u32) {
    assert_eq!(
        print_message(stream, seq, 1, 3),
        [
            (8, attributes(&[integer(125, 4096)])),
            (12, HANDLE.to_vec())
        ],
    );
}
fn spool_close(stream: &mut TcpStream, seq: u32) {
    assert_eq!(print_message(stream, seq, 1, 5), [(12, HANDLE.to_vec())]);
    spool_send(stream, seq, 5, 0, &[]);
    peer::closed(stream);
}

fn confirmed_list(mut stream: TcpStream) {
    list(&mut stream, USER);
    peer::close(&mut stream);
}

#[test]
fn compiled_spool_verifies_one_own_scs_from_qgy_to_print_without_leaking_content() {
    let (config, task) = start_spool(
        confirmed_list,
        Some(|mut stream| {
            before_read(&mut stream);
            data_request(&mut stream, 8);
            spool_send(&mut stream, 8, 3, 0, &[(9, text("BODY CANARY", 11))]);
            data_request(&mut stream, 9);
            spool_send(&mut stream, 9, 3, 19, &[]);
            spool_close(&mut stream, 10);
        }),
    );
    let receipt = document(process::run_bytes(input(config), &[], false), 0);
    assert_eq!(
        receipt,
        json!({"version":1,"scenario":"spool","ok":true,
        "steps":STEPS,"body_size":"up_to_4_kib","failure":null})
    );
    let rendered = receipt.to_string();
    for private in [
        USER, "009917", "000417", "CANARY", "QPRINT", "TESTSYS", "V7R5M1",
    ] {
        assert!(!rendered.contains(private));
    }
    task.join().unwrap();
}

#[test]
fn compiled_spool_stops_if_the_qualified_entry_is_not_owned_by_the_signon_user() {
    let (config, task) = start_spool(
        |mut stream| {
            list(&mut stream, "OTHERUSER");
            stream
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            peer::closed(&mut stream);
        },
        None,
    );
    let receipt = document(process::run_bytes(input(config), &[], false), 1);
    assert_eq!(
        receipt,
        json!({"version":1,"scenario":"spool","ok":false,
        "steps":[STEPS[0]],"body_size":null,"failure":{"step":"own_list","kind":"scope_unavailable",
        "delivery":null,"return_code":null}})
    );
    task.join().unwrap();
}

#[test]
fn compiled_spool_rejects_over_32_kib_in_a_read_frame_and_reports_no_body_or_false_eof() {
    let (config, task) = start_spool(
        confirmed_list,
        Some(|mut stream| {
            before_read(&mut stream);
            data_request(&mut stream, 8);
            spool_send(&mut stream, 8, 3, 0, &[(9, vec![0xc1; 32769])]);
            spool_close(&mut stream, 9);
        }),
    );
    let receipt = document(process::run_bytes(input(config), &[], false), 1);
    assert_eq!(
        receipt,
        json!({"version":1,"scenario":"spool","ok":false,
        "steps":&STEPS[..6],"body_size":null,"failure":{"step":"eof","kind":"invalid_response",
        "delivery":"reply_received","return_code":null}})
    );
    task.join().unwrap();
}

#[test]
fn compiled_spool_stops_at_a_waiting_message_without_reading_or_answering() {
    let (config, task) = start_spool(
        confirmed_list,
        Some(|mut stream| {
            bootstrap(&mut stream);
            metadata(&mut stream, 4);
            assert_eq!(print_message(&mut stream, 5, 1, 17)[0], (1, id()));
            let message = attributes(&[
                string(128, "MSG CANARY"),
                string(142, "05"),
                string(147, "CPF0001"),
                integer(159, 40),
            ]);
            spool_send(
                &mut stream,
                5,
                17,
                0,
                &[(8, message), (13, HANDLE.to_vec())],
            );
            peer::closed(&mut stream);
        }),
    );
    let receipt = document(process::run_bytes(input(config), &[], false), 1);
    assert_eq!(
        receipt,
        json!({"version":1,"scenario":"spool","ok":false,
            "steps":&STEPS[..5],"body_size":null,"failure":{"step":"no_waiting_message","kind":"waiting_message",
            "delivery":null,"return_code":null}})
    );
    task.join().unwrap();
}
