//! The compiled DDM scenario opens only the dedicated handshake and closes without a file request.
use super::{document, peer, process};
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    thread,
    time::Duration,
};

fn input(signon: u16, ddm: u16) -> Value {
    let config = json!({"host":[49,50,55,46,48,46,48,46,49],"security":"plaintext","ca":[],
        "ports":{"signon":signon,"ddm":ddm},"timeout_ms":2000});
    let mut value: Value = serde_json::from_slice(&peer::input(config)).unwrap();
    value["scenario"] = json!("ddm");
    value["ddm_ccsid"] = json!(273);
    value
}

fn send_request_reply(
    socket: &mut TcpStream,
    length: usize,
    point: u16,
    response: &[u8],
) -> Vec<u8> {
    let mut request = vec![0; length];
    socket.read_exact(&mut request).unwrap();
    assert_eq!(request[..2], (length as u16).to_be_bytes());
    assert_eq!(request[2..6], [0xd0, 1, 0, 0]);
    assert_eq!(request[6..8], ((length - 6) as u16).to_be_bytes());
    assert_eq!(request[8..10], point.to_be_bytes());
    socket.write_all(response).unwrap();
    request
}

#[test]
fn compiled_ddm_can_confirm_only_authentication_and_local_close() {
    for allow in [true, false] {
        let signon = TcpListener::bind("127.0.0.1:0").unwrap();
        let ddm = TcpListener::bind("127.0.0.1:0").unwrap();
        let request = input(
            signon.local_addr().unwrap().port(),
            ddm.local_addr().unwrap().port(),
        );
        let host = thread::spawn(move || {
            peer::signon(&signon);
            let mut socket = peer::accept(&ddm);
            socket
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            socket
                .set_write_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            send_request_reply(
                &mut socket,
                126,
                0x1041,
                &[
                    0, 18, 0xd0, 3, 0, 0, 0, 12, 0x14, 0x43, 0, 8, 0x14, 4, 0x14, 3, 0, 3,
                ],
            );
            let parameters = send_request_reply(
                &mut socket,
                28,
                0x106d,
                &[
                    0, 28, 0xd0, 3, 0, 0, 0, 22, 0x14, 0xac, 0, 6, 0x11, 0xa2, 0, 8, 0, 12, 0x11,
                    0xdc, 1, 2, 3, 4, 5, 6, 7, 8,
                ],
            );
            assert_eq!(
                parameters[10..20],
                [0, 6, 0x11, 0xa2, 0, 8, 0, 12, 0x11, 0xdc]
            );
            let status = if allow { 0 } else { 8 };
            let credentials = send_request_reply(
                &mut socket,
                54,
                0x106e,
                &[
                    0, 21, 0xd0, 2, 0, 0, 0, 15, 0x12, 0x19, 0, 6, 0x11, 0x49, 0, status, 0, 5,
                    0x11, 0xa4, status,
                ],
            );
            assert_eq!(
                credentials[10..20],
                [0, 6, 0x11, 0xa2, 0, 8, 0, 14, 0x11, 0xa0]
            );
            peer::closed(&mut socket);
        });
        let result = process::run_bytes(serde_json::to_vec(&request).unwrap(), &[], false);
        let receipt = document(result, i32::from(!allow));
        let expected = if allow {
            json!({"version":1,"scenario":"ddm","ok":true,"steps":["ddm_authenticated","ddm_closed"],"failure":null})
        } else {
            json!({"version":1,"scenario":"ddm","ok":false,"steps":[],
                "failure":{"step":"ddm_authenticated","kind":"unavailable"}})
        };
        assert_eq!(receipt, expected);
        host.join().unwrap();
    }
}

#[test]
fn compiled_ddm_rejects_file_scope_and_invalid_options_before_dialing() {
    let signon = TcpListener::bind("127.0.0.1:0").unwrap();
    let ddm = TcpListener::bind("127.0.0.1:0").unwrap();
    for listener in [&signon, &ddm] {
        listener.set_nonblocking(true).unwrap();
    }
    let original = input(
        signon.local_addr().unwrap().port(),
        ddm.local_addr().unwrap().port(),
    );
    let mut absent_ccsid = original.clone();
    absent_ccsid.as_object_mut().unwrap().remove("ddm_ccsid");
    let mut malformed = vec![absent_ccsid];
    for (field, value) in [
        ("ddm_ccsid", json!(1208)),
        ("ddm_ccsid", json!("273")),
        ("ddm_member", json!("CANARY")),
        ("ddm_write", json!([])),
        ("scenario", json!("read_only")),
    ] {
        let mut request = original.clone();
        request[field] = value;
        malformed.push(request);
    }
    let mut zero_port = original;
    zero_port["config"]["ports"]["ddm"] = json!(0);
    malformed.push(zero_port);
    for request in malformed {
        let result = process::run_bytes(serde_json::to_vec(&request).unwrap(), &[], false);
        assert_eq!(
            document(result, 2),
            json!({"version":1,"error":"invalid_request"})
        );
        for listener in [&signon, &ddm] {
            assert_eq!(
                listener.accept().unwrap_err().kind(),
                std::io::ErrorKind::WouldBlock
            );
        }
    }
}
