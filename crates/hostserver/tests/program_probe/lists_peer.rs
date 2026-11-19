//! Compiled lists scenario, using the independent Program test peer and a Node-free child.
use super::{document, peer, process};
use serde_json::{Value, json};
use std::{io::Write, net::TcpStream};
use ts5250_ebcdic::strict::StrictCodec;

const HANDLE: [u8; 4] = [1, 91, 67, 5];
pub(super) fn text(value: &str, width: usize) -> Vec<u8> {
    let mut bytes = vec![0x40; width];
    StrictCodec::new(37)
        .unwrap()
        .encode_into(value, &mut bytes)
        .unwrap();
    bytes
}

fn input(config: Value) -> Vec<u8> {
    let mut request: Value = serde_json::from_slice(&peer::input(config)).unwrap();
    request["scenario"] = json!("lists");
    request["user"] = json!("USERCANARY".encode_utf16().collect::<Vec<_>>());
    serde_json::to_vec(&request).unwrap()
}

fn object(name: &str) -> Vec<u8> {
    let mut bytes = text(name, 10);
    bytes.extend_from_slice(&text("QSYS", 10));
    bytes.extend_from_slice(&text("*PGM", 10));
    bytes.resize(36, 0);
    bytes
}

fn profile() -> Vec<u8> {
    let mut bytes = text("USERCANARY", 10);
    bytes.extend_from_slice(&[0xf0, 0xf0]);
    bytes.extend_from_slice(&text("PRIVATE DESCRIPTION", 50));
    bytes.resize(228, 0);
    bytes
}

fn identity() -> Vec<u8> {
    let mut bytes = text("JOBCANARY", 10);
    bytes.extend_from_slice(&text("USERCANARY", 10));
    bytes.extend_from_slice(&text("000417", 6));
    bytes
}

fn job() -> Vec<u8> {
    let mut bytes = identity();
    bytes.resize(42, 0xaa);
    bytes.extend_from_slice(&text("*ACTIVE", 10));
    bytes.extend_from_slice(&text("BJ", 2));
    bytes.extend_from_slice(&[0, 0, 0x40, 0, 0, 0]);
    bytes
}

pub(super) fn info(total: i32, width: i32, first: i32) -> Vec<u8> {
    let mut bytes = vec![0; 80];
    let returned: i32 = if first == 0 { 0 } else { 1 };
    bytes[..4].copy_from_slice(&total.to_be_bytes());
    bytes[4..8].copy_from_slice(&returned.to_be_bytes());
    bytes[8..12].copy_from_slice(&HANDLE);
    bytes[12..16].copy_from_slice(&width.to_be_bytes());
    bytes[16] = 0xc3;
    bytes[30] = 0xf2;
    bytes[32..36].copy_from_slice(&(returned * width).to_be_bytes());
    bytes[36..40].copy_from_slice(&first.to_be_bytes());
    bytes
}

pub(super) fn command(
    stream: &mut TcpStream,
    correlation: u32,
    program: &str,
) -> Vec<(u32, u16, Vec<u8>)> {
    let bytes = peer::request(stream, 0x1003, correlation);
    assert_eq!(bytes[20..30], text(program, 10));
    assert_eq!(bytes[30..40], text("QSYS", 10));
    peer::records(&bytes)
}

pub(super) fn response(stream: &mut TcpStream, correlation: u32, outputs: &[Vec<u8>]) {
    let records: Vec<_> = outputs
        .iter()
        .map(|value| {
            let used = value
                .iter()
                .rposition(|&b| b != 0)
                .map_or(0, |last| last + 1);
            (value.len() as u32, value[..used].to_vec())
        })
        .collect();
    stream
        .write_all(&peer::terminal(0x8003, 0, correlation, &records))
        .unwrap();
}

fn begin_object(stream: &mut TcpStream, correlation: u32, name: &str, total: i32) {
    let args = command(stream, correlation, "QGYOLOBJ");
    assert_eq!(args[5].2[..10], text(name, 10));
    assert_eq!(args[5].2[10..], text("QSYS", 10));
    assert_eq!(args[6].2, text("*PGM", 10));
    response(stream, correlation, &[info(total, 36, 0), vec![0; 8]]);
}

pub(super) fn page(
    stream: &mut TcpStream,
    correlation: u32,
    total: i32,
    first: i32,
    record: Vec<u8>,
) {
    let args = command(stream, correlation, "QGYGTLE");
    assert_eq!(args[0].0 as usize, record.len());
    assert_eq!(args[2].2, HANDLE);
    assert_eq!(args[4].2, 1_i32.to_be_bytes());
    assert_eq!(args[5].2, first.to_be_bytes());
    let meta = info(total, record.len() as i32, first);
    response(stream, correlation, &[record, meta, vec![0; 8]]);
}

pub(super) fn close(stream: &mut TcpStream, correlation: u32) {
    let args = command(stream, correlation, "QGYCLST");
    assert_eq!(args[0].2, HANDLE);
    response(stream, correlation, &[vec![0; 8]]);
}

#[test]
fn compiled_lists_probe_keeps_all_closes_on_the_same_socket_and_keeps_rows_private() {
    let (config, host) = peer::start(|mut stream| {
        begin_object(&mut stream, 2, "QGYCLST", 1);
        page(&mut stream, 3, 1, 1, object("QGYCLST"));
        close(&mut stream, 4);
        begin_object(&mut stream, 5, "QGY*", 3);
        page(&mut stream, 6, 3, 1, object("QGYA"));
        page(&mut stream, 7, 3, 2, object("QGYB"));
        close(&mut stream, 8);
        let args = command(&mut stream, 9, "QGYOLAUS");
        assert_eq!(args[8].2, text("USERCANARY", 10));
        response(&mut stream, 9, &[info(1, 228, 0), vec![0; 8]]);
        page(&mut stream, 10, 1, 1, profile());
        close(&mut stream, 11);
        let args = command(&mut stream, 12, "QUSRJOBI");
        assert_eq!(args[3].2, text("*", 26));
        let mut anchor = vec![0; 128];
        anchor[..4].copy_from_slice(&86_i32.to_be_bytes());
        anchor[4..8].copy_from_slice(&86_i32.to_be_bytes());
        anchor[8..34].copy_from_slice(&identity());
        response(&mut stream, 12, &[anchor, vec![0; 8]]);
        let args = command(&mut stream, 13, "QGYOLJOB");
        assert_eq!(args[8].2[..26], identity());
        response(&mut stream, 13, &[vec![0; 4], info(1, 60, 0), vec![0; 8]]);
        page(&mut stream, 14, 1, 1, job());
        close(&mut stream, 15);
        begin_object(&mut stream, 16, "ZZQGYZTEST", 0);
        close(&mut stream, 17);
        peer::close(&mut stream);
    });
    let receipt = document(process::run_bytes(input(config), &[], false), 0);
    assert_eq!(receipt["scenario"], "lists");
    assert_eq!(receipt["ok"], true);
    assert_eq!(receipt["close"], true);
    let rows = receipt["steps"].as_array().unwrap();
    assert_eq!(rows.len(), 5);
    for ((name, count, completion), row) in [
        ("object", 1, "complete"),
        ("pages", 2, "max_entries"),
        ("profile", 1, "complete"),
        ("current_job", 1, "complete"),
        ("empty", 0, "complete"),
    ]
    .into_iter()
    .zip(rows)
    {
        assert_eq!(
            *row,
            json!({
                "step": name, "entries": count, "completion": completion, "ok": true,
                "ready": true, "cleanup": "acknowledged", "failure": null,
            })
        );
    }
    let wire = receipt.to_string();
    for forbidden in [
        "USERCANARY",
        "JOBCANARY",
        "000417",
        "PRIVATE",
        "QGYCLST",
        "QSYS",
    ] {
        assert!(!wire.contains(forbidden));
    }
    host.join().unwrap();
}

#[test]
fn compiled_lists_probe_keeps_api_refusal_separate_from_an_unconfirmed_close() {
    let (config, host) = peer::start(|mut stream| {
        command(&mut stream, 2, "QGYOLOBJ");
        response(
            &mut stream,
            2,
            &[info(1, 36, 0), vec![0, 0, 0, 0, 0, 0, 0, 8]],
        );
        peer::closed(&mut stream);
    });
    let receipt = document(process::run_bytes(input(config), &[], false), 1);
    assert_eq!(receipt["ok"], false);
    assert!(receipt["close"].is_null());
    assert_eq!(
        receipt["steps"],
        json!([{
            "step":"object","ok":false,"entries":0,"completion":"failed",
            "cleanup":"unknown","ready":false,
            "failure":{"kind":"api_refused","delivery":"reply_received","wire_return_code":0}
        }])
    );
    host.join().unwrap();
}
