//! Closed synthetic failure scripts drive the actual compiled main; they share no production encoder/decoder.
use super::peer;
use serde_json::Value;
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    thread,
    time::{Duration, Instant},
};
/// A finite accept loop cannot leave a failed test waiting indefinitely for a never-created client.
fn accept(listener: &TcpListener) -> TcpStream {
    listener.set_nonblocking(true).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        match listener.accept() {
            Ok((stream, _)) => {
                stream.set_nonblocking(false).unwrap();
                return stream;
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                assert!(Instant::now() < deadline, "fault peer accept deadline");
                thread::sleep(Duration::from_millis(3));
            }
            Err(_) => panic!("fault peer accept error"),
        }
    }
}
/// Dropping a socket with unread stale bytes can produce reset rather than EOF; timeout or any application byte is not closure.
fn closed(stream: &mut TcpStream) {
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let mut byte = [0];
    match stream.read(&mut byte) {
        Ok(0) => (),
        Err(e)
            if matches!(
                e.kind(),
                std::io::ErrorKind::ConnectionReset
                    | std::io::ErrorKind::ConnectionAborted
                    | std::io::ErrorKind::BrokenPipe
            ) => {}
        _ => panic!("fault socket remained live or emitted another request"),
    }
}
/// Observe queued and late second connections explicitly on both bootstrap and service listeners.
fn no_second_accept(listener: &TcpListener) {
    listener.set_nonblocking(true).unwrap();
    let deadline = Instant::now() + Duration::from_millis(150);
    while Instant::now() < deadline {
        match listener.accept() {
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => (),
            Ok(_) => panic!("unexpected automatic reconnect"),
            Err(_) => panic!("listener observation failure"),
        };
        thread::sleep(Duration::from_millis(3));
    }
}
/// Split header bytes across scheduler-visible writes; success cannot depend on read_exact receiving an entire header at once.
fn publish(stream: &mut TcpStream, bytes: &[u8], fragmented: bool) {
    if !fragmented {
        stream.write_all(bytes).unwrap();
        return;
    }
    let header = bytes.len().min(20);
    for byte in &bytes[..header] {
        stream.write_all(&[*byte]).unwrap();
        thread::sleep(Duration::from_millis(1));
    }
    for chunk in bytes[header..].chunks(19) {
        stream.write_all(chunk).unwrap();
        thread::sleep(Duration::from_millis(1));
    }
}
/// Retain listeners until after the sole conversation closes, proving no second authentication or service accept in the observation window.
fn start(
    fragmented: bool,
    handler: impl FnOnce(TcpStream) + Send + 'static,
) -> (Value, thread::JoinHandle<()>) {
    let signon = TcpListener::bind("127.0.0.1:0").unwrap();
    let service = TcpListener::bind("127.0.0.1:0").unwrap();
    let config = serde_json::json!({"host":[49,50,55,46,48,46,48,46,49],"security":"plaintext","ca":[],"ports":{"signon":signon.local_addr().unwrap().port(),"command":service.local_addr().unwrap().port()},"timeout_ms":2500});
    let task = thread::spawn(move || {
        let mut auth = accept(&signon);
        peer::request(&mut auth, 0x7003, 0);
        publish(
            &mut auth,
            &peer::frame(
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
            ),
            fragmented,
        );
        peer::request(&mut auth, 0x7006, 0);
        closed(&mut auth);
        let mut stream = accept(&service);
        peer::request(&mut stream, 0x7001, 0);
        let mut seed = vec![0; 4];
        seed.extend_from_slice(&[1; 8]);
        publish(
            &mut stream,
            &peer::frame(0xe008, 0xf001, 0, &seed, &[]),
            fragmented,
        );
        peer::request(&mut stream, 0x7002, 0);
        publish(
            &mut stream,
            &peer::frame(0xe008, 0xf002, 0, &[0; 4], &[]),
            fragmented,
        );
        peer::request(&mut stream, 0x1001, 1);
        let mut attrs = vec![0; 16];
        attrs[2..6].copy_from_slice(&37u32.to_be_bytes());
        attrs[14..].copy_from_slice(&11u16.to_be_bytes());
        publish(
            &mut stream,
            &peer::frame(0xe008, 0x8001, 1, &attrs, &[]),
            fragmented,
        );
        handler(stream);
        no_second_accept(&signon);
        no_second_accept(&service);
    });
    (config, task)
}
#[derive(Clone, Copy, Debug)]
pub(super) enum ReadFault {
    PcmlIdentity,
    ProgramCut,
    DefinitionWire,
    DefinitionText,
    Stale,
    Extra,
    Fragmented,
}
/// A complete reply is generated from independent numeric mappings; the definition's full capacity stays separate from returned XML bytes.
fn read_reply(corr: u32) -> Vec<u8> {
    match corr {
        2 | 4 | 5 | 13 => peer::job(corr),
        3 => peer::terminal(0x8002, 0, corr, &[]),
        12 => peer::expected_definition_refusal(corr),
        6..=9 => peer::getter(corr, if corr.is_multiple_of(2) { 0 } else { 37 }),
        10 => {
            let xml = peer::xml();
            let mut header = vec![0; 4];
            header.extend_from_slice(&((xml.len() + 8) as u32).to_be_bytes());
            peer::terminal(0x8003, 0, corr, &[(8, header)])
        }
        11 => {
            let xml = peer::xml();
            let mut body = (xml.len() as u32).to_be_bytes().to_vec();
            body.extend_from_slice(&((xml.len() + 8) as u32).to_be_bytes());
            body.extend_from_slice(&xml);
            peer::terminal(0x8003, 0, corr, &[((xml.len() + 16) as u32, body)])
        }
        _ => unreachable!(),
    }
}
/// Each fault is isolated after preceding operations have returned valid values, including unchanged ordinary job replies before PCML-only mismatch.
pub(super) fn readonly(fault: ReadFault) -> (Value, thread::JoinHandle<()>) {
    start(matches!(fault, ReadFault::Fragmented), move |mut stream| {
        for corr in 2..=13 {
            let request = peer::request(
                &mut stream,
                if corr == 3 || corr == 12 {
                    0x1002
                } else {
                    0x1003
                },
                corr,
            );
            if corr == 10 || corr == 11 {
                peer::definition_target(&request);
            }
            if corr == 12 {
                peer::defined_command(&request);
            }
            let mut reply = read_reply(corr);
            match (fault, corr) {
                (ReadFault::PcmlIdentity, 5) => {
                    reply[44] ^= 1;
                    publish(&mut stream, &reply, false);
                    peer::close(&mut stream);
                    return;
                }
                (ReadFault::ProgramCut, 4) => {
                    publish(&mut stream, &reply[..25], false);
                    stream.shutdown(std::net::Shutdown::Write).unwrap();
                    closed(&mut stream);
                    return;
                }
                (ReadFault::DefinitionWire, 10) => {
                    reply[24..28].copy_from_slice(&5u32.to_be_bytes());
                    publish(&mut stream, &reply, false);
                    closed(&mut stream);
                    return;
                }
                (ReadFault::DefinitionText, 11) => {
                    let mut body = 1u32.to_be_bytes().to_vec();
                    body.extend_from_slice(&9u32.to_be_bytes());
                    body.push(0xff);
                    publish(
                        &mut stream,
                        &peer::terminal(0x8003, 0, 11, &[((peer::xml().len() + 16) as u32, body)]),
                        false,
                    );
                    peer::close(&mut stream);
                    return;
                }
                (ReadFault::Stale, 2) => {
                    publish(&mut stream, &peer::job(1), false);
                    closed(&mut stream);
                    return;
                }
                (ReadFault::Extra, 2) => {
                    let mut extra = reply.clone();
                    extra.extend_from_slice(&reply);
                    publish(&mut stream, &extra, false);
                    // The next explicit request can already have side effects when its read finds a stale extra terminal.
                    peer::request(&mut stream, 0x1002, 3);
                    closed(&mut stream);
                    return;
                }
                _ => publish(&mut stream, &reply, matches!(fault, ReadFault::Fragmented)),
            }
        }
        peer::close(&mut stream);
    })
}
#[derive(Clone, Copy, Debug)]
pub(super) enum QueueFault {
    DataZero,
    TextOnly,
    Partial,
    KeyMismatch,
    Nonempty,
    MalformedReceiver,
    CleanupJobApi,
    CleanupJobHost,
    DeleteHost,
    DeleteCut,
    AbsenceExisting,
    AbsenceWrongId,
    ReadStale,
    ReadCut,
    ReadDeadline,
    ReadFatal,
    EarlyWait,
}
/// Expected missing-object diagnostics use command37 ID bytes even though the independent metadata advertises UTF8.
fn absent(corr: u32, wrong: bool) -> Vec<u8> {
    let mut data = 1208u32.to_be_bytes().to_vec();
    data.extend_from_slice(&1208u32.to_be_bytes());
    data.extend_from_slice(&40u16.to_be_bytes());
    let id = if wrong {
        [0xc3, 0xd7, 0xc6, 0xf9, 0xf8, 0xf0, 0xf2]
    } else {
        [0xc3, 0xd7, 0xc6, 0xf9, 0xf8, 0xf0, 0xf1]
    };
    for field in [&[0xf1, 0xf5][..], &id, &[], &[], &[], &[], &[]] {
        data.extend_from_slice(&(field.len() as u32).to_be_bytes());
        data.extend_from_slice(field);
    }
    peer::frame(0xe008, 0x8002, corr, &[4, 0, 0, 1], &[(0x1106, data)])
}
/// Use known logical-zero semantics for a missing stored suffix, while Data and Text retain separate validated ranges.
fn received(corr: u32, data: Option<&[u8]>, text: &[u8], key: [u8; 4], partial: bool) -> Vec<u8> {
    let mut image = if let Some(data) = data {
        let n = 176 + data.len() + text.len();
        let mut image = vec![0; 176];
        image[..4].copy_from_slice(&(n as u32).to_be_bytes());
        image[4..8].copy_from_slice(&((n + usize::from(partial)) as u32).to_be_bytes());
        image[21..25].copy_from_slice(&key);
        image[144..148].copy_from_slice(&65535u32.to_be_bytes());
        image[148..152].copy_from_slice(&65535u32.to_be_bytes());
        for (at, len) in [
            (152, data.len()),
            (156, data.len()),
            (160, text.len()),
            (164, text.len()),
        ] {
            image[at..at + 4].copy_from_slice(&(len as u32).to_be_bytes());
        }
        image.extend_from_slice(data);
        image.extend_from_slice(text);
        image
    } else {
        vec![0, 0, 0, 8, 0, 0, 0, 0]
    };
    while image.last() == Some(&0) {
        image.pop();
    }
    peer::terminal(0x8003, 0, corr, &[(512, image), (8, vec![0; 8])])
}
/// Successful finally cleanup is observed as three explicit next-counter requests, never a retry or another socket.
fn safe_cleanup(stream: &mut TcpStream, next: u32) {
    peer::request(stream, 0x1003, next);
    stream.write_all(&peer::job(next)).unwrap();
    peer::request(stream, 0x1002, next + 1);
    stream
        .write_all(&peer::terminal(0x8002, 0, next + 1, &[]))
        .unwrap();
    peer::request(stream, 0x1002, next + 2);
    stream.write_all(&absent(next + 2, false)).unwrap();
    peer::close(stream);
}
/// Queue faults occur only after absence, confirmed creation and a matching post-create job.
pub(super) fn queue(fault: QueueFault) -> (Value, thread::JoinHandle<()>) {
    start(false, move |mut stream| {
        peer::request(&mut stream, 0x1003, 2);
        stream.write_all(&peer::job(2)).unwrap();
        peer::request(&mut stream, 0x1002, 3);
        stream.write_all(&absent(3, false)).unwrap();
        peer::request(&mut stream, 0x1002, 4);
        stream
            .write_all(&peer::terminal(0x8002, 0, 4, &[]))
            .unwrap();
        peer::request(&mut stream, 0x1003, 5);
        stream.write_all(&peer::job(5)).unwrap();
        for corr in 6..=29 {
            peer::request(&mut stream, 0x1003, corr);
            let cycle = (corr - 6) / 8;
            let index = (corr - 6) % 8;
            let n = [3, 10, 40][cycle as usize];
            let data = vec![0xc1; n];
            let key = [0, 0x88, (cycle + 1) as u8, 0];
            if index == 0 {
                stream
                    .write_all(&peer::terminal(
                        0x8003,
                        0,
                        corr,
                        &[(4, vec![9; 4]), (8, vec![0; 8])],
                    ))
                    .unwrap();
                continue;
            }
            if corr == 7 {
                let reply = received(corr, Some(&data), &[], key, false);
                match fault {
                    QueueFault::ReadStale => {
                        stream
                            .write_all(&received(6, Some(&data), &[], key, false))
                            .unwrap();
                        closed(&mut stream);
                        return;
                    }
                    QueueFault::ReadCut => {
                        stream.write_all(&reply[..40]).unwrap();
                        stream.shutdown(std::net::Shutdown::Write).unwrap();
                        closed(&mut stream);
                        return;
                    }
                    QueueFault::ReadDeadline => {
                        stream.write_all(&reply[..9]).unwrap();
                        closed(&mut stream);
                        return;
                    }
                    QueueFault::ReadFatal => {
                        stream
                            .write_all(&peer::terminal(0x9003, 257, 7, &[]))
                            .unwrap();
                        closed(&mut stream);
                        return;
                    }
                    QueueFault::DataZero => {
                        let mut wrong = data.clone();
                        wrong[n - 1] = 0;
                        stream
                            .write_all(&received(corr, Some(&wrong), &[], key, false))
                            .unwrap();
                        safe_cleanup(&mut stream, corr + 1);
                        return;
                    }
                    QueueFault::TextOnly => {
                        stream
                            .write_all(&received(corr, Some(&vec![0xc2; n]), &data, key, false))
                            .unwrap();
                        safe_cleanup(&mut stream, corr + 1);
                        return;
                    }
                    QueueFault::Partial => {
                        stream
                            .write_all(&received(corr, Some(&data), &[], key, true))
                            .unwrap();
                        safe_cleanup(&mut stream, corr + 1);
                        return;
                    }
                    QueueFault::MalformedReceiver => {
                        stream
                            .write_all(&peer::terminal(
                                0x8003,
                                0,
                                corr,
                                &[(512, vec![0, 0, 0, 175, 0, 0, 0, 175]), (8, vec![0; 8])],
                            ))
                            .unwrap();
                        safe_cleanup(&mut stream, corr + 1);
                        return;
                    }
                    _ => (),
                }
            }
            if corr == 8 && matches!(fault, QueueFault::KeyMismatch) {
                stream
                    .write_all(&received(corr, Some(&data), &[], [0, 0x88, 99, 0], false))
                    .unwrap();
                safe_cleanup(&mut stream, corr + 1);
                return;
            }
            if corr == 10 && matches!(fault, QueueFault::Nonempty) {
                stream
                    .write_all(&received(corr, Some(&data), &[], key, false))
                    .unwrap();
                safe_cleanup(&mut stream, corr + 1);
                return;
            }
            stream
                .write_all(&received(
                    corr,
                    if index == 4 || index == 7 {
                        None
                    } else {
                        Some(&data)
                    },
                    &[],
                    if index == 6 { [7; 4] } else { key },
                    false,
                ))
                .unwrap();
        }
        peer::request(&mut stream, 0x1003, 30);
        if !matches!(fault, QueueFault::EarlyWait) {
            thread::sleep(Duration::from_millis(1000));
        }
        stream
            .write_all(&received(30, None, &[], [0; 4], false))
            .unwrap();
        peer::request(&mut stream, 0x1003, 31);
        if matches!(fault, QueueFault::CleanupJobApi) {
            let mut image = vec![0; 128];
            image[..4].copy_from_slice(&128u32.to_be_bytes());
            stream
                .write_all(&peer::terminal(
                    0x8003,
                    0,
                    31,
                    &[(128, image), (8, vec![0, 0, 0, 0, 0, 0, 0, 24])],
                ))
                .unwrap();
            peer::close(&mut stream);
            return;
        }
        if matches!(fault, QueueFault::CleanupJobHost) {
            stream
                .write_all(&peer::terminal(0x9003, 1024, 31, &[]))
                .unwrap();
            peer::close(&mut stream);
            return;
        }
        stream.write_all(&peer::job(31)).unwrap();
        peer::request(&mut stream, 0x1002, 32);
        if matches!(fault, QueueFault::DeleteHost) {
            stream
                .write_all(&peer::terminal(0x8002, 1024, 32, &[]))
                .unwrap();
            peer::close(&mut stream);
            return;
        }
        if matches!(fault, QueueFault::DeleteCut) {
            stream
                .write_all(&peer::terminal(0x8002, 0, 32, &[])[..9])
                .unwrap();
            stream.shutdown(std::net::Shutdown::Write).unwrap();
            closed(&mut stream);
            return;
        }
        stream
            .write_all(&peer::terminal(0x8002, 0, 32, &[]))
            .unwrap();
        peer::request(&mut stream, 0x1002, 33);
        let response = if matches!(fault, QueueFault::AbsenceExisting) {
            peer::terminal(0x8002, 0, 33, &[])
        } else {
            absent(33, matches!(fault, QueueFault::AbsenceWrongId))
        };
        stream.write_all(&response).unwrap();
        peer::close(&mut stream);
    })
}
/// The timeout remains caller-controlled, even when a scripted peer intentionally never completes a header.
pub(super) fn input(config: Value, queue: bool, timeout: u32) -> Vec<u8> {
    let mut value: Value = serde_json::from_slice(&peer::input(config)).unwrap();
    value["operation_timeout_ms"] = timeout.into();
    if queue {
        value["scenario"] = "queue".into();
    }
    serde_json::to_vec(&value).unwrap()
}
