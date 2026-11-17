//! Queue fixtures borrow the existing synthetic authentication/job peer; no production request emitter is called.
use super::peer;
use serde_json::Value;
use std::{io::Write, net::TcpStream, thread, time::Duration};
#[derive(Clone, Copy)]
pub(super) enum Mode {
    Success,
    CreateUnknown,
    SendApiRefusal,
    PostJobMismatch,
    PreCleanupMismatch,
    WaitTimeout,
}
/// Select only the new explicit native queue scenario, preserving shared credential/config admission.
pub(super) fn input(config: Value, timeout: u32) -> Vec<u8> {
    let mut value: Value = serde_json::from_slice(&peer::input(config)).unwrap();
    value["scenario"] = "queue".into();
    value["operation_timeout_ms"] = timeout.into();
    serde_json::to_vec(&value).unwrap()
}
/// CP1106 uses UTF8 metadata deliberately; its CPF9801 ID is encoded under the command job converter37.
pub(super) fn absence(corr: u32) -> Vec<u8> {
    let mut data = 1208u32.to_be_bytes().to_vec();
    data.extend_from_slice(&1208u32.to_be_bytes());
    data.extend_from_slice(&40u16.to_be_bytes());
    for field in [
        &[0xf1, 0xf5][..],
        &[0xc3, 0xd7, 0xc6, 0xf9, 0xf8, 0xf0, 0xf1],
        &[],
        &[],
        &[],
        &[],
        &[],
    ] {
        data.extend_from_slice(&(field.len() as u32).to_be_bytes());
        data.extend_from_slice(field);
    }
    peer::frame(0xe008, 0x8002, corr, &[4, 0, 0, 1], &[(0x1106, data)])
}
/// Reconstruct only literal request zeros; no test depends on the producer's trailing-zero representation.
fn logical(record: &(u32, u16, Vec<u8>)) -> Vec<u8> {
    let mut bytes = record.2.clone();
    bytes.resize(record.0 as usize, 0);
    bytes
}
/// Standard program record facts independently establish QMHSNDM's ten argument widths and fixed37 tokens.
fn check_send(raw: &[u8], n: usize) {
    assert_eq!(
        raw[20..30],
        [0xd8, 0xd4, 0xc8, 0xe2, 0xd5, 0xc4, 0xd4, 0x40, 0x40, 0x40]
    );
    assert_eq!(
        raw[30..40],
        [0xd8, 0xe2, 0xe8, 0xe2, 0x40, 0x40, 0x40, 0x40, 0x40, 0x40]
    );
    let records = peer::records(raw);
    assert_eq!(records.len(), 10);
    assert_eq!(records[0].2, [0x40; 7]);
    assert_eq!(records[1].2, [0x40; 20]);
    assert_eq!(records[2].2, vec![0xc1; n]);
    assert_eq!(logical(&records[3]), (n as i32).to_be_bytes());
    assert_eq!(
        records[4].2,
        [0x5c, 0xc9, 0xd5, 0xc6, 0xd6, 0x40, 0x40, 0x40, 0x40, 0x40]
    );
    assert_eq!(
        records[5].2,
        [
            0xe5, 0xc5, 0xd9, 0xc9, 0xc6, 0xe8, 0xd8, 0x40, 0x40, 0x40, 0xd8, 0xe3, 0xc5, 0xd4,
            0xd7, 0x40, 0x40, 0x40, 0x40, 0x40
        ]
    );
    assert_eq!(logical(&records[6]), [0, 0, 0, 1]);
    assert_eq!(records[7].2, [0x40; 20]);
    assert_eq!(records[8].0, 4);
    assert_eq!(records[8].1, 22);
    assert_eq!(records[9].0, 8);
    assert_eq!(records[9].1, 33);
    assert_eq!(logical(&records[9]), [0; 8]);
}
/// Receiver10th CCSID is explicit and action/key/wait are independent typed dimensions.
fn check_receive(raw: &[u8], action: usize, first: bool, key: Option<[u8; 4]>, wait: i32) {
    assert_eq!(
        raw[20..30],
        [0xd8, 0xd4, 0xc8, 0xd9, 0xc3, 0xe5, 0xd4, 0x40, 0x40, 0x40]
    );
    assert_eq!(
        raw[30..40],
        [0xd8, 0xe2, 0xe8, 0xe2, 0x40, 0x40, 0x40, 0x40, 0x40, 0x40]
    );
    let records = peer::records(raw);
    assert_eq!(records.len(), 10);
    assert_eq!(records[0].0, 512);
    assert_eq!(logical(&records[1]), 512i32.to_be_bytes());
    let selector = if first {
        [0x5c, 0xc6, 0xc9, 0xd9, 0xe2, 0xe3, 0x40, 0x40, 0x40, 0x40]
    } else {
        [0x5c, 0xc1, 0xd5, 0xe8, 0x40, 0x40, 0x40, 0x40, 0x40, 0x40]
    };
    assert_eq!(records[4].2, selector);
    assert_eq!(logical(&records[5]), key.unwrap_or([0x40; 4]));
    assert_eq!(logical(&records[6]), wait.to_be_bytes());
    let action = match action {
        0 => [0x5c, 0xe2, 0xc1, 0xd4, 0xc5, 0x40, 0x40, 0x40, 0x40, 0x40],
        1 => [0x5c, 0xd6, 0xd3, 0xc4, 0x40, 0x40, 0x40, 0x40, 0x40, 0x40],
        _ => [0x5c, 0xd9, 0xc5, 0xd4, 0xd6, 0xe5, 0xc5, 0x40, 0x40, 0x40],
    };
    assert_eq!(records[7].2, action);
    assert_eq!(logical(&records[8]), [0; 8]);
    assert_eq!(logical(&records[9]), [0, 0, 255, 255]);
}
/// Empty receiver is only8/0; message Data is separate from absent Text and deliberately binary.
fn received(corr: u32, body: Option<&[u8]>, key: [u8; 4]) -> Vec<u8> {
    let mut receiver = if let Some(body) = body {
        let mut bytes = vec![0; 176];
        let n = (176 + body.len()) as u32;
        bytes[..4].copy_from_slice(&n.to_be_bytes());
        bytes[4..8].copy_from_slice(&n.to_be_bytes());
        bytes[21..25].copy_from_slice(&key);
        bytes[144..148].copy_from_slice(&65535u32.to_be_bytes());
        bytes[148..152].copy_from_slice(&65535u32.to_be_bytes());
        bytes[152..156].copy_from_slice(&(body.len() as u32).to_be_bytes());
        bytes[156..160].copy_from_slice(&(body.len() as u32).to_be_bytes());
        bytes.extend_from_slice(body);
        bytes
    } else {
        vec![0, 0, 0, 8, 0, 0, 0, 0]
    };
    // Terminal12 logical zero completion is legal; receiver dimensions, not capacity, identify the message.
    while receiver.last() == Some(&0) {
        receiver.pop();
    }
    peer::terminal(0x8003, 0, corr, &[(512, receiver), (8, vec![0; 8])])
}
/// One normal cycle consumes eight calls, and Remove sees an actual receive key rather than the unrelated send key.
fn cycle(stream: &mut TcpStream, cycle: usize, first: u32) {
    let n = [3, 10, 40][cycle];
    let data = vec![0xc1; n];
    let key = [0, 0x88, (cycle + 1) as u8, 0];
    check_send(&peer::request(stream, 0x1003, first), n);
    stream
        .write_all(&peer::terminal(
            0x8003,
            0,
            first,
            &[(4, vec![9; 4]), (8, vec![0; 8])],
        ))
        .unwrap();
    for offset in 1..=7 {
        let corr = first + offset;
        let raw = peer::request(stream, 0x1003, corr);
        let action = if offset == 3 {
            1
        } else if offset == 6 {
            2
        } else {
            0
        };
        check_receive(
            &raw,
            action,
            offset == 5,
            if offset == 6 { Some(key) } else { None },
            0,
        );
        let body = if offset == 4 || offset == 7 {
            None
        } else {
            Some(data.as_slice())
        };
        stream
            .write_all(&received(
                corr,
                body,
                if offset == 6 { [7; 4] } else { key },
            ))
            .unwrap();
    }
}
/// Every queue command is checked as its complete UTF16 request, including its fixed QTEMP target.
fn command(stream: &mut TcpStream, correlation: u32, expected: &str) {
    let raw = peer::request(stream, 0x1002, correlation);
    let (pairs, remainder) = raw[31..].as_chunks::<2>();
    assert!(remainder.is_empty());
    let units = pairs
        .iter()
        .map(|pair| u16::from_be_bytes(*pair))
        .collect::<Vec<_>>();
    assert_eq!(String::from_utf16(&units).unwrap(), expected);
}
/// Start under the existing authenticated Command peer, with deterministic failure only at the named ownership boundary.
pub(super) fn start(mode: Mode) -> (Value, thread::JoinHandle<()>) {
    peer::start(move |mut stream| {
        peer::request(&mut stream, 0x1003, 2);
        stream.write_all(&peer::job(2)).unwrap();
        command(
            &mut stream,
            3,
            "QSYS/CHKOBJ OBJ(QTEMP/VERIFYQ) OBJTYPE(*MSGQ)",
        );
        stream.write_all(&absence(3)).unwrap();
        command(&mut stream, 4, "QSYS/CRTMSGQ MSGQ(QTEMP/VERIFYQ)");
        if matches!(mode, Mode::CreateUnknown) {
            stream
                .write_all(&peer::terminal(0x8002, 0, 4, &[])[..9])
                .unwrap();
            stream.shutdown(std::net::Shutdown::Write).unwrap();
            peer::closed(&mut stream);
            return;
        }
        stream
            .write_all(&peer::terminal(0x8002, 0, 4, &[]))
            .unwrap();
        peer::request(&mut stream, 0x1003, 5);
        let mut job = peer::job(5);
        if matches!(mode, Mode::PostJobMismatch) {
            job[44] ^= 1;
        }
        stream.write_all(&job).unwrap();
        if matches!(mode, Mode::PostJobMismatch) {
            peer::close(&mut stream);
            return;
        }
        if matches!(mode, Mode::SendApiRefusal) {
            check_send(&peer::request(&mut stream, 0x1003, 6), 3);
            stream
                .write_all(&peer::terminal(
                    0x8003,
                    0,
                    6,
                    &[(4, vec![9; 4]), (8, vec![0, 0, 0, 0, 0, 0, 0, 24])],
                ))
                .unwrap();
            peer::request(&mut stream, 0x1003, 7);
            stream.write_all(&peer::job(7)).unwrap();
            command(&mut stream, 8, "QSYS/DLTMSGQ MSGQ(QTEMP/VERIFYQ)");
            stream
                .write_all(&peer::terminal(0x8002, 0, 8, &[]))
                .unwrap();
            command(
                &mut stream,
                9,
                "QSYS/CHKOBJ OBJ(QTEMP/VERIFYQ) OBJTYPE(*MSGQ)",
            );
            stream.write_all(&absence(9)).unwrap();
            peer::close(&mut stream);
            return;
        }
        for cycle_index in 0..3 {
            cycle(&mut stream, cycle_index, 6 + cycle_index as u32 * 8);
        }
        check_receive(&peer::request(&mut stream, 0x1003, 30), 0, false, None, 1);
        if matches!(mode, Mode::WaitTimeout) {
            peer::closed(&mut stream);
            return;
        }
        thread::sleep(Duration::from_millis(1000));
        stream.write_all(&received(30, None, [0; 4])).unwrap();
        peer::request(&mut stream, 0x1003, 31);
        let mut job = peer::job(31);
        if matches!(mode, Mode::PreCleanupMismatch) {
            job[44] ^= 1;
        }
        stream.write_all(&job).unwrap();
        if matches!(mode, Mode::PreCleanupMismatch) {
            peer::close(&mut stream);
            return;
        }
        command(&mut stream, 32, "QSYS/DLTMSGQ MSGQ(QTEMP/VERIFYQ)");
        stream
            .write_all(&peer::terminal(0x8002, 0, 32, &[]))
            .unwrap();
        command(
            &mut stream,
            33,
            "QSYS/CHKOBJ OBJ(QTEMP/VERIFYQ) OBJTYPE(*MSGQ)",
        );
        stream.write_all(&absence(33)).unwrap();
        peer::close(&mut stream);
    })
}
