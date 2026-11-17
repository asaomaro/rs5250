//! Independent command-diagnostic gates prove that queue ownership cannot be inferred from message prose.
use super::{document, peer, process};
use serde_json::{Value, json};
use std::io::Write;
const ABSENCE_ID: [u8; 7] = [0xc3, 0xd7, 0xc6, 0xf9, 0xf8, 0xf0, 0xf1];

/// The command converter is 37 while diagnostic text is deliberately 1208; ID bytes belong to the former.
fn diagnostic(cp: u16, id: &[u8], text: &[u8], tail: bool, rc: u16) -> Vec<u8> {
    let mut body = Vec::new();
    if cp == 0x1102 {
        body.resize(35, 0);
        assert_eq!(id.len(), 7);
        body[..7].copy_from_slice(id);
        body[33..35].copy_from_slice(&(text.len() as u16).to_be_bytes());
        body.extend_from_slice(text);
    } else {
        let mut fields = if cp == 0x1107 {
            let mut fields = vec![Vec::new(); 26];
            for (index, width) in [(0, 4), (2, 2), (18, 4), (19, 4), (21, 4), (22, 4)] {
                fields[index] = vec![0; width];
            }
            fields[21] = 1208u32.to_be_bytes().to_vec();
            fields[22] = 37u32.to_be_bytes().to_vec();
            fields[24] = text.to_vec();
            fields
        } else {
            body.extend_from_slice(&1208u32.to_be_bytes());
            body.extend_from_slice(&37u32.to_be_bytes());
            body.extend_from_slice(&20u16.to_be_bytes());
            let mut fields = vec![Vec::new(); 7];
            fields[0] = vec![0xf0, 0xf2];
            fields[4] = text.to_vec();
            fields
        };
        fields[1] = id.to_vec();
        for field in fields {
            body.extend_from_slice(&(field.len() as u32).to_be_bytes());
            body.extend_from_slice(&field);
        }
    }
    if tail {
        body.push(0x7f);
    }
    let mut template = rc.to_be_bytes().to_vec();
    template.extend_from_slice(&1u16.to_be_bytes());
    peer::frame(0xe008, 0x8002, 3, &template, &[(cp, body)])
}

/// The peer permits a creation only when the test independently authorizes it, and never permits deletion.
fn probe(reply: Vec<u8>, create: bool, ready: bool) -> Value {
    let (config, worker) = peer::start(move |mut stream| {
        peer::request(&mut stream, 0x1003, 2);
        stream.write_all(&peer::job(2)).unwrap();
        peer::request(&mut stream, 0x1002, 3);
        stream.write_all(&reply).unwrap();
        if create {
            let command = peer::request(&mut stream, 0x1002, 4);
            let (pairs, remainder) = command[31..].as_chunks::<2>();
            assert!(remainder.is_empty());
            let units = pairs
                .iter()
                .map(|pair| u16::from_be_bytes(*pair))
                .collect::<Vec<_>>();
            assert_eq!(
                String::from_utf16(&units).unwrap(),
                "QSYS/CRTMSGQ MSGQ(QTEMP/VERIFYQ)"
            );
            // A complete refusal does not establish successful creation or authorize deleting an object.
            stream
                .write_all(&peer::terminal(0x8002, 1024, 4, &[]))
                .unwrap();
        }
        if ready {
            peer::close(&mut stream);
        } else {
            peer::closed(&mut stream);
        }
    });
    let mut input: Value = serde_json::from_slice(&peer::input(config)).unwrap();
    input["scenario"] = json!("queue");
    let result = document(
        process::run_bytes(serde_json::to_vec(&input).unwrap(), &[], false),
        1,
    );
    worker.join().unwrap();
    assert_eq!(result["scenario"], "queue");
    assert_eq!(result["ok"], false);
    assert_eq!(
        result["close"],
        json!({"attempted":ready,"ok":ready,"failure":null})
    );
    assert_eq!(result["cleanup"]["attempted"], false);
    assert_eq!(result["cleanup"]["deleted"], false);
    assert_eq!(result["cleanup"]["absence_confirmed"], false);
    assert_eq!(
        result["ownership"]["creation"],
        if create { "unconfirmed" } else { "not_created" }
    );
    assert_eq!(result["ownership"]["remote_unknown"], create);
    assert_eq!(
        result["steps"].as_array().unwrap().len(),
        if create { 3 } else { 2 }
    );
    result
}

#[test]
fn queue_creation_requires_exact_command_codec_absence_in_each_supported_diagnostic_format() {
    for cp in [0x1102, 0x1106, 0x1107] {
        let result = probe(
            diagnostic(cp, &ABSENCE_ID, b"UNRELATED_TEXT", false, 1024),
            true,
            true,
        );
        assert_eq!(result["steps"][1]["typed"], "absent_confirmed");
        assert_eq!(result["cleanup"]["reason"], "create_unconfirmed");
    }
}

#[test]
fn prose_unknown_format_or_tail_padding_wrong_id_and_success_do_not_authorize_queue_creation() {
    let mut padded = ABSENCE_ID.to_vec();
    padded.push(0x40);
    for (reply, ready) in [
        (diagnostic(0x1106, &ABSENCE_ID, b"CPF9801", false, 0), true),
        (
            diagnostic(
                0x1106,
                &[0xc3, 0xd7, 0xc6, 0xf0, 0xf0, 0xf0, 0xf0],
                b"CPF9801",
                false,
                1024,
            ),
            true,
        ),
        (
            diagnostic(0x7ffe, &ABSENCE_ID, b"CPF9801", false, 1024),
            false,
        ),
        (
            diagnostic(0x1106, &ABSENCE_ID, b"CPF9801", true, 1024),
            false,
        ),
        (diagnostic(0x1106, &padded, b"CPF9801", false, 1024), true),
        (
            diagnostic(0x1106, b"CPF9801", b"CPF9801", false, 1024),
            true,
        ),
    ] {
        let result = probe(reply, false, ready);
        assert_ne!(result["steps"][1]["typed"], "absent_confirmed");
    }
}
