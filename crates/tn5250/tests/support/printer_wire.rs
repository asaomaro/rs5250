use std::time::Duration;
use tokio::{
    io::{AsyncRead, AsyncReadExt},
    time,
};
use ts5250_tn5250::protocol::gds::{RecordOptions, build_record};

pub const BINARY: [u8; 6] = [255, 253, 0, 255, 251, 0];
pub const BINARY_REPLY: [u8; 6] = [255, 251, 0, 255, 253, 0];
pub const I902: [u8; 4] = [0xc9, 0xf9, 0xf0, 0xf2];
pub const TEST_TIMEOUT: Duration = Duration::from_secs(4);

pub fn framed(record: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for &byte in record {
        bytes.push(byte);
        if byte == 255 {
            bytes.push(255);
        }
    }
    bytes.extend_from_slice(&[255, 239]);
    bytes
}

pub fn startup(code: [u8; 4]) -> Vec<u8> {
    let mut record = build_record(0, &[0x40; 62], RecordOptions::default()).unwrap();
    record[4] = 0x90;
    record[16..20].copy_from_slice(&code);
    framed(&record)
}

pub fn printer_record(opcode: u8, flags: u8, bytes: &[u8]) -> Vec<u8> {
    let mut record = build_record(opcode, bytes, RecordOptions::default()).unwrap();
    record[7] = flags;
    framed(&record)
}

pub async fn exact(peer: &mut (impl AsyncRead + Unpin), expected: &[u8]) {
    let mut actual = vec![0; expected.len()];
    time::timeout(TEST_TIMEOUT, peer.read_exact(&mut actual))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(actual, expected);
}
