//! Synthetic numeric peers share no production request encoder or decoder.
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    thread,
    time::{Duration, Instant},
};
/// Never leave a blocked accept thread behind when a compiled consumer rejects too early.
pub(super) fn accept(listener: &TcpListener) -> TcpStream {
    listener.set_nonblocking(true).unwrap();
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        match listener.accept() {
            Ok((stream, _)) => {
                // The synchronous peer owns blocking reads after the listener's bounded nonblocking accept loop (child05 D7).
                stream.set_nonblocking(false).unwrap();
                return stream;
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                assert!(Instant::now() < end, "synthetic peer accept deadline");
                thread::sleep(Duration::from_millis(3));
            }
            Err(_) => panic!("synthetic accept failure"),
        }
    }
}
/// One explicit native request has known identity/correlation and a bounded complete payload.
pub(super) fn request(stream: &mut TcpStream, id: u16, corr: u32) -> Vec<u8> {
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream
        .set_write_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let mut header = [0; 20];
    stream.read_exact(&mut header).unwrap();
    assert_eq!(u16::from_be_bytes(header[18..20].try_into().unwrap()), id);
    assert_eq!(u32::from_be_bytes(header[12..16].try_into().unwrap()), corr);
    let n = u32::from_be_bytes(header[..4].try_into().unwrap()) as usize;
    assert!((20..=16384).contains(&n));
    let mut frame = header.to_vec();
    frame.resize(n, 0);
    stream.read_exact(&mut frame[20..]).unwrap();
    frame
}
pub(super) fn frame(
    server: u16,
    id: u16,
    corr: u32,
    template: &[u8],
    parameters: &[(u16, Vec<u8>)],
) -> Vec<u8> {
    let mut out = vec![0; 20];
    out[6..8].copy_from_slice(&server.to_be_bytes());
    out[12..16].copy_from_slice(&corr.to_be_bytes());
    out[16..18].copy_from_slice(&(template.len() as u16).to_be_bytes());
    out[18..20].copy_from_slice(&id.to_be_bytes());
    out.extend_from_slice(template);
    for (cp, bytes) in parameters {
        out.extend_from_slice(&((6 + bytes.len()) as u32).to_be_bytes());
        out.extend_from_slice(&cp.to_be_bytes());
        out.extend_from_slice(bytes);
    }
    let n = out.len() as u32;
    out[..4].copy_from_slice(&n.to_be_bytes());
    out
}
pub(super) fn terminal(id: u16, rc: u16, corr: u32, records: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut template = rc.to_be_bytes().to_vec();
    template.extend_from_slice(&(records.len() as u16).to_be_bytes());
    let parameters = records
        .iter()
        .map(|(declared, body)| {
            let mut data = declared.to_be_bytes().to_vec();
            data.extend_from_slice(&12u16.to_be_bytes());
            data.extend_from_slice(body);
            (0x1103, data)
        })
        .collect::<Vec<_>>();
    frame(0xe008, id, corr, &template, &parameters)
}
pub(super) fn closed(stream: &mut TcpStream) {
    let mut byte = [0];
    assert_eq!(stream.read(&mut byte).unwrap(), 0);
}
pub(super) fn close(stream: &mut TcpStream) {
    assert_eq!(request(stream, 0x1004, 0).len(), 20);
    closed(stream);
}
pub(super) fn signon(listener: &TcpListener) {
    let mut auth = accept(listener);
    request(&mut auth, 0x7003, 0);
    auth.write_all(&frame(
        0xe009,
        0xf003,
        0,
        &[0; 4],
        &[
            (0x1101, 0x70501u32.to_be_bytes().to_vec()),
            (0x1102, 18u16.to_be_bytes().to_vec()),
            (0x1119, vec![2]),
            (0x1103, vec![8, 7, 6, 5, 4, 3, 2, 1]),
        ],
    ))
    .unwrap();
    request(&mut auth, 0x7006, 0);
    closed(&mut auth);
}

pub(super) fn authenticated_service(listener: &TcpListener, server: u16) -> TcpStream {
    let mut stream = accept(listener);
    request(&mut stream, 0x7001, 0);
    let mut seed = vec![0; 4];
    seed.extend_from_slice(&[1; 8]);
    stream
        .write_all(&frame(server, 0xf001, 0, &seed, &[]))
        .unwrap();
    request(&mut stream, 0x7002, 0);
    stream
        .write_all(&frame(server, 0xf002, 0, &[0; 4], &[]))
        .unwrap();
    stream
}

pub(super) fn command_attributes(stream: &mut TcpStream) {
    request(stream, 0x1001, 1);
    let mut attributes = vec![0; 16];
    attributes[2..6].copy_from_slice(&37u32.to_be_bytes());
    attributes[14..].copy_from_slice(&11u16.to_be_bytes());
    stream
        .write_all(&frame(0xe008, 0x8001, 1, &attributes, &[]))
        .unwrap();
}

/// A shared fixture uses the real public bootstrap and Command capabilities on a bounded loopback peer.
pub(super) fn start(
    handler: impl FnOnce(TcpStream) + Send + 'static,
) -> (Value, thread::JoinHandle<()>) {
    let auth = TcpListener::bind("127.0.0.1:0").unwrap();
    let service = TcpListener::bind("127.0.0.1:0").unwrap();
    let cfg = json!({"host":[49,50,55,46,48,46,48,46,49],"security":"plaintext","ca":[],"ports":{"signon":auth.local_addr().unwrap().port(),"command":service.local_addr().unwrap().port()},"timeout_ms":2000});
    let task = thread::spawn(move || {
        signon(&auth);
        let mut stream = authenticated_service(&service, 0xe008);
        command_attributes(&mut stream);
        handler(stream);
    });
    (cfg, task)
}

pub(super) fn input(config: Value) -> Vec<u8> {
    serde_json::to_vec(&json!({"version":1,"scenario":"read_only","config":config,"user":[85],"password":[65],"operation_timeout_ms":2000})).unwrap()
}
/// JOBI0100 header and identity are intentionally synthetic, with no real job or user identifier.
pub(super) fn job(corr: u32) -> Vec<u8> {
    let mut data = vec![0; 128];
    data[..4].copy_from_slice(&128u32.to_be_bytes());
    data[4..8].copy_from_slice(&128u32.to_be_bytes());
    data[8..50].fill(0xa5);
    terminal(
        0x8003,
        0,
        corr,
        &[(128, data), (8, vec![0, 0, 0, 8, 0, 0, 0, 0])],
    )
}
/// The terminal carries a valid zero getter and nonzero errno as independent facts.
pub(super) fn getter(corr: u32, value: i32) -> Vec<u8> {
    let mut result = value.to_be_bytes().to_vec();
    result.extend_from_slice(&9i32.to_be_bytes());
    terminal(0x8003, 0, corr, &[(8, vec![0; 8]), (8, result)])
}
/// Inspect ordinary program record dimensions independently from a parameter builder.
pub(super) fn records(raw: &[u8]) -> Vec<(u32, u16, Vec<u8>)> {
    let count = u16::from_be_bytes(raw[41..43].try_into().unwrap()) as usize;
    let mut offset = 43;
    let mut result = Vec::new();
    for _ in 0..count {
        let n = u32::from_be_bytes(raw[offset..offset + 4].try_into().unwrap()) as usize;
        assert!(n >= 12 && offset + n <= raw.len());
        let size = u32::from_be_bytes(raw[offset + 6..offset + 10].try_into().unwrap());
        let usage = u16::from_be_bytes(raw[offset + 10..offset + 12].try_into().unwrap());
        result.push((size, usage, raw[offset + 12..offset + n].to_vec()));
        offset += n;
    }
    assert_eq!(offset, raw.len());
    result
}
/// Minimal independently written metadata isolates the no-argument RTVJOBA control from vendor XML and unrelated validation.
pub(super) fn xml() -> Vec<u8> {
    b"<QcdCLCmd DTDVersion='1.0'><Cmd CmdName='RTVJOBA' CmdLib='QSYS'/></QcdCLCmd>".to_vec()
}
/// The definition query must target QSYS/RTVJOBA in its 20-byte job37 parameter, not the unchanged CHKOBJ command.
pub(super) fn definition_target(raw: &[u8]) {
    assert_eq!(
        raw[20..30],
        [0xd8, 0xc3, 0xc4, 0xd9, 0xc3, 0xd4, 0xc4, 0xc4, 0x40, 0x40]
    );
    assert_eq!(
        records(raw)[0].2,
        [
            0xd9, 0xe3, 0xe5, 0xd1, 0xd6, 0xc2, 0xc1, 0x40, 0x40, 0x40, 0xd8, 0xe2, 0xe8, 0xe2,
            0x40, 0x40, 0x40, 0x40, 0x40, 0x40
        ]
    );
}
/// Inspect actual typed CL bytes and the empty argument spelling rather than trusting only its request code.
pub(super) fn defined_command(raw: &[u8]) {
    assert_eq!(raw[20], 5);
    assert_eq!(raw[25..27], [0x11, 0x04]);
    assert_eq!(raw[27..31], 1200u32.to_be_bytes());
    let (pairs, tail) = raw[31..].as_chunks::<2>();
    assert!(tail.is_empty());
    let units = pairs
        .iter()
        .map(|pair| u16::from_be_bytes(*pair))
        .collect::<Vec<_>>();
    assert_eq!(String::from_utf16(&units).unwrap(), "QSYS/RTVJOBA");
}
/// Synthetic diagnostics vary envelope/ID/RC independently; text CCSID1208 is deliberately unrelated to job37 identifier bytes.
pub(super) fn defined_reply(
    corr: u32,
    cp: u16,
    rc: u16,
    correct: bool,
    tail: bool,
    include: bool,
    extra_unknown: bool,
) -> Vec<u8> {
    if !include {
        return terminal(0x8002, rc, corr, &[]);
    }
    let id = if correct {
        [0xc3, 0xd7, 0xc4, 0xf0, 0xf0, 0xf3, 0xf1]
    } else {
        [0xc3, 0xd7, 0xc4, 0xf0, 0xf0, 0xf3, 0xf2]
    };
    let mut data = match cp {
        0x1102 => {
            let mut data = vec![0x40; 35];
            data[..7].copy_from_slice(&id);
            data[7..9].copy_from_slice(&[0xf1, 0xf5]);
            data[9..11].copy_from_slice(&40u16.to_be_bytes());
            data[31..35].fill(0);
            data
        }
        0x1107 => {
            let mut data = Vec::new();
            for field in 0..26 {
                let bytes = match field {
                    0 => 40u32.to_be_bytes().to_vec(),
                    1 => id.to_vec(),
                    2 => vec![0xf1, 0xf5],
                    18 | 19 => vec![0; 4],
                    21 => 1208u32.to_be_bytes().to_vec(),
                    22 => 65535u32.to_be_bytes().to_vec(),
                    _ => vec![],
                };
                data.extend_from_slice(&(bytes.len() as u32).to_be_bytes());
                data.extend_from_slice(&bytes);
            }
            data
        }
        _ => {
            let mut data = 1208u32.to_be_bytes().to_vec();
            data.extend_from_slice(&65535u32.to_be_bytes());
            data.extend_from_slice(&40u16.to_be_bytes());
            for field in [&[0xf1, 0xf5][..], &id, &[], &[], &[], &[], &[]] {
                data.extend_from_slice(&(field.len() as u32).to_be_bytes());
                data.extend_from_slice(field);
            }
            data
        }
    };
    if tail {
        data.extend_from_slice(&[99, 88]);
    }
    let mut parameters = vec![(cp, data)];
    if extra_unknown {
        parameters.push((0x1199, vec![99, 88]));
    }
    let count = (parameters.len() as u16).to_be_bytes();
    frame(
        0xe008,
        0x8002,
        corr,
        &[rc.to_be_bytes()[0], rc.to_be_bytes()[1], count[0], count[1]],
        &parameters,
    )
}
/// Normal readonly peers use the explicitly expected refusal, not a fabricated successful business execution.
pub(super) fn expected_definition_refusal(corr: u32) -> Vec<u8> {
    defined_reply(corr, 0x1106, 1024, true, false, true, false)
}
pub(super) fn retrieval(stream: &mut TcpStream, corr: u32) {
    let xml = xml();
    let available = (xml.len() + 8) as u32;
    let raw = request(stream, 0x1003, corr);
    definition_target(&raw);
    let first = records(&raw);
    assert_eq!(first[3].0, 8);
    let mut header = vec![0; 4];
    header.extend_from_slice(&available.to_be_bytes());
    stream
        .write_all(&terminal(0x8003, 0, corr, &[(8, header)]))
        .unwrap();
    let raw = request(stream, 0x1003, corr + 1);
    definition_target(&raw);
    let second = records(&raw);
    assert_eq!(second[3].0, available + 8);
    let mut body = (xml.len() as u32).to_be_bytes().to_vec();
    body.extend_from_slice(&available.to_be_bytes());
    body.extend_from_slice(&xml);
    stream
        .write_all(&terminal(0x8003, 0, corr + 1, &[(available + 8, body)]))
        .unwrap();
}
