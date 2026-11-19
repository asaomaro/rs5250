//! The compiled IFS scenario uses an independent read-only File fixture.
use super::{document, peer, process};
use serde_json::{Value, json};
use std::{
    io::Write,
    net::{TcpListener, TcpStream},
    thread,
};

const HOME: &str = "/home/TESTUSER";
const MISSING: &str = "/home/TESTUSER/TS5250_AIDEV_ABSENT_X7Q5V1";
const PARENT: &str = "/home/TESTUSER/fixtures";
const FIXTURE: &str = "/home/TESTUSER/fixtures/FILE_CANARY";
const BODY: &[u8] = b"BODY_CANARY";
const HANDLE: [u8; 4] = [1, 2, 3, 4];
const STEPS: [&str; 11] = [
    "file_open",
    "home_directory",
    "directory_pages",
    "absent_stat",
    "absent_open",
    "fixture_scope",
    "body_eof",
    "content_ccsid",
    "text_decoded",
    "handle_closed",
    "file_closed",
];

fn input(config: Value) -> Value {
    let mut value: Value = serde_json::from_slice(&peer::input(config)).unwrap();
    value["scenario"] = json!("ifs");
    value["user"] = json!("TESTUSER".encode_utf16().collect::<Vec<_>>());
    value["ifs_fixture"] = json!(b"fixtures/FILE_CANARY".as_slice());
    value["ifs_ccsid"] = json!(1208);
    value
}

fn start(handler: impl FnOnce(TcpStream) + Send + 'static) -> (Value, thread::JoinHandle<()>) {
    let auth = TcpListener::bind("127.0.0.1:0").unwrap();
    let service = TcpListener::bind("127.0.0.1:0").unwrap();
    let config = json!({"host":[49,50,55,46,48,46,48,46,49],"security":"plaintext","ca":[],
        "ports":{"signon":auth.local_addr().unwrap().port(),"file":service.local_addr().unwrap().port()},"timeout_ms":2000});
    let task = thread::spawn(move || {
        peer::signon(&auth);
        let mut socket = peer::authenticated_service(&service, 0xe002);
        let request = peer::request(&mut socket, 0x0016, 1);
        assert_eq!(&request[22..26], &[0, 16, 0, 6]);
        let mut attrs = [0; 10];
        attrs[2..4].copy_from_slice(&24_u16.to_be_bytes());
        attrs[6..10].copy_from_slice(&65_536_u32.to_be_bytes());
        reply(
            &mut socket,
            0x8009,
            1,
            &attrs,
            &[(10, 1200_u16.to_be_bytes().to_vec())],
        );
        handler(socket);
    });
    (config, task)
}

fn reply(stream: &mut TcpStream, id: u16, corr: u32, template: &[u8], cps: &[(u16, Vec<u8>)]) {
    stream
        .write_all(&peer::frame(0xe002, id, corr, template, cps))
        .unwrap();
}

fn terminal(stream: &mut TcpStream, corr: u32, rc: u8) {
    reply(stream, 0x8001, corr, &[0, 0, 0, rc], &[]);
}

fn utf16(value: &str) -> Vec<u8> {
    value.encode_utf16().flat_map(u16::to_be_bytes).collect()
}

fn selection(wire: &[u8], cp: u16, name: &str) -> usize {
    let name = utf16(name);
    let width = name.len() + 6;
    assert_eq!(wire[..4], (width as u32).to_be_bytes());
    assert_eq!(wire[4..6], cp.to_be_bytes());
    assert_eq!(wire[6..width], name);
    width
}

fn expect_list(
    stream: &mut TcpStream,
    corr: u32,
    path: &str,
    count: u16,
    restart: Option<[u8; 4]>,
) {
    let wire = peer::request(stream, 10, corr);
    assert_eq!(wire[16..18], [0, 20]);
    assert_eq!(wire[34..36], count.to_be_bytes());
    let end = 40 + selection(&wire[40..], 2, path);
    if let Some(restart) = restart {
        assert_eq!(wire[end..][..6], [0, 0, 0, 10, 0, 14]);
        assert_eq!(wire[end + 6..], restart);
    } else {
        assert_eq!(wire.len(), end);
    }
}

fn row(
    stream: &mut TcpStream,
    corr: u32,
    name: &str,
    kind: u16,
    size: usize,
    token: u32,
    link: bool,
) {
    let mut fixed = [0; 93];
    fixed[1] = 1;
    fixed[34..36].copy_from_slice(&kind.to_be_bytes());
    fixed[53..55].copy_from_slice(&1200_u16.to_be_bytes());
    fixed[57..61].copy_from_slice(&token.to_be_bytes());
    fixed[61..69].copy_from_slice(&(size as u64).to_be_bytes());
    fixed[71] = u8::from(link);
    reply(stream, 0x8005, corr, &fixed, &[(2, utf16(name))]);
}

fn expect_open(stream: &mut TcpStream, corr: u32, selected: &str) {
    let wire = peer::request(stream, 2, corr);
    assert_eq!(wire[16..18], [0, 44]);
    assert_eq!(wire[30..38], [0, 1, 255, 255, 0, 0, 0, 8]);
    assert_eq!(wire.len(), 64 + selection(&wire[64..], 2, selected));
}

fn expect_read(stream: &mut TcpStream, corr: u32, offset: usize, count: usize) {
    let wire = peer::request(stream, 3, corr);
    assert_eq!(wire.len(), 58);
    assert_eq!(wire[22..26], HANDLE);
    assert_eq!(wire[34..38], (count as u32).to_be_bytes());
    assert_eq!(wire[50..58], (offset as u64).to_be_bytes());
}

fn scenario(mut stream: TcpStream, fixture_is_link: bool) {
    expect_list(&mut stream, 2, HOME, 2, None);
    row(&mut stream, 2, "TESTUSER", 2, 0, 1, false);
    terminal(&mut stream, 2, 18);
    let pattern = format!("{HOME}/*");
    expect_list(&mut stream, 3, &pattern, 1, None);
    row(&mut stream, 3, "FIRST_CANARY", 2, 0, 7, false);
    terminal(&mut stream, 3, 0);
    expect_list(&mut stream, 4, &pattern, 1, Some(7_u32.to_be_bytes()));
    row(&mut stream, 4, "SECOND_CANARY", 1, 1, 8, false);
    terminal(&mut stream, 4, 0);
    expect_list(&mut stream, 5, MISSING, 2, None);
    terminal(&mut stream, 5, 2);
    expect_open(&mut stream, 6, MISSING);
    terminal(&mut stream, 6, 2);
    expect_list(&mut stream, 7, PARENT, 2, None);
    row(&mut stream, 7, "fixtures", 2, 0, 1, false);
    terminal(&mut stream, 7, 18);
    expect_list(&mut stream, 8, FIXTURE, 2, None);
    row(
        &mut stream,
        8,
        "FILE_CANARY",
        1,
        BODY.len(),
        1,
        fixture_is_link,
    );
    terminal(&mut stream, 8, 18);
    if fixture_is_link {
        peer::closed(&mut stream);
        return;
    }
    expect_open(&mut stream, 9, FIXTURE);
    let mut opened = [0; 77];
    opened[2..6].copy_from_slice(&HANDLE);
    opened[69..77].copy_from_slice(&(BODY.len() as u64).to_be_bytes());
    reply(&mut stream, 0x8002, 9, &opened, &[]);
    let wire = peer::request(&mut stream, 10, 10);
    assert_eq!(wire.len(), 40);
    assert_eq!(wire[22..26], HANDLE);
    assert_eq!(wire[36..38], [0, 68]);
    let mut tag = vec![0; 160];
    tag[134..136].copy_from_slice(&850_u16.to_be_bytes());
    reply(&mut stream, 0x8005, 10, &[0; 8], &[(15, tag)]);
    expect_read(&mut stream, 11, 0, 4096);
    reply(&mut stream, 0x8003, 11, &[0; 4], &[(5, BODY.to_vec())]);
    expect_read(&mut stream, 12, BODY.len(), 4097 - BODY.len());
    reply(&mut stream, 0x8003, 12, &[0; 4], &[(5, vec![])]);
    let wire = peer::request(&mut stream, 9, 13);
    assert_eq!(wire.len(), 41);
    assert_eq!(wire[22..26], HANDLE);
    reply(&mut stream, 0x8004, 13, &[0; 8], &[]);
    peer::closed(&mut stream);
}

#[test]
fn compiled_ifs_scenario_has_one_file_session_and_a_fixed_private_receipt() {
    for fixture_is_link in [false, true] {
        let (conf, host) = start(move |stream| scenario(stream, fixture_is_link));
        let result = process::run_bytes(serde_json::to_vec(&input(conf)).unwrap(), &[], false);
        let outcome = document(result, i32::from(fixture_is_link));
        if fixture_is_link {
            assert_eq!(
                outcome,
                json!({"version":1,"scenario":"ifs","ok":false,
                "steps":&STEPS[..5],"failure":{"step":"fixture_scope","kind":"scope_unavailable"}})
            );
        } else {
            assert_eq!(
                outcome,
                json!({"version":1,"scenario":"ifs","ok":true,"steps":STEPS,"failure":null})
            );
        }
        let printed = outcome.to_string();
        for marker in [
            "TESTUSER",
            "FIRST_CANARY",
            "SECOND_CANARY",
            "FILE_CANARY",
            "BODY_CANARY",
        ] {
            assert!(!printed.contains(marker));
        }
        host.join().unwrap();
    }
}

#[test]
fn malformed_or_misplaced_fixture_is_rejected_without_network() {
    let auth = TcpListener::bind("127.0.0.1:0").unwrap();
    auth.set_nonblocking(true).unwrap();
    let port = auth.local_addr().unwrap().port();
    let config = json!({"host":[49,50,55,46,48,46,48,46,49],"security":"plaintext","ca":[],
        "ports":{"signon":port,"file":port,"command":port},"timeout_ms":1000});
    for (field, value) in [
        ("ifs_fixture", json!(b"../secret".as_slice())),
        ("ifs_fixture", json!(b"fixtures/../secret".as_slice())),
        ("ifs_fixture", json!("fixtures/FILE_CANARY")),
        ("ifs_fixture", Value::Null),
        ("ifs_ccsid", json!(65535)),
        ("ifs_ccsid", json!("1208")),
        ("scenario", json!("read_only")),
    ] {
        let mut invalid = input(config.clone());
        invalid[field] = value;
        let raw = serde_json::to_vec(&invalid).unwrap();
        assert_eq!(
            document(process::run_bytes(raw, &[], false), 2),
            json!({"version":1,"error":"invalid_request"})
        );
        assert!(matches!(auth.accept(), Err(e) if e.kind() == std::io::ErrorKind::WouldBlock));
    }
}
