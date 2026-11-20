#![cfg(feature = "client")]
//! The real compiled main runs in an empty cwd with no Node/Java or inherited caller configuration.
#[path = "program_probe/peer.rs"]
mod peer;
#[path = "program_probe/process.rs"]
mod process;
use serde_json::{Value, json};
use std::io::Write;
/// Both the process status and a complete single JSON document are required, never substring matching.
fn document(result: process::Output, code: i32) -> Value {
    assert_eq!(result.code, code);
    assert!(result.stderr.is_empty());
    let value: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert!(result.stdout.len() <= 65536);
    value
}
/// All six call parameters must preserve the numeric/AS400Text contract, including the blank internal identifier.
fn check_job(raw: &[u8]) {
    let records = peer::records(raw);
    assert_eq!(records.len(), 6);
    assert_eq!(records[0].0, 128);
    assert_eq!(records[0].1, 22);
    assert!(records[1].2 == 128i32.to_be_bytes());
    assert!(records[2].2 == [0xd1, 0xd6, 0xc2, 0xc9, 0xf0, 0xf1, 0xf0, 0xf0]);
    assert_eq!(records[3].2.len(), 26);
    assert_eq!(records[3].2[0], 0x5c);
    assert!(records[3].2[1..].iter().all(|&b| b == 0x40));
    assert!(records[4].2 == [0x40; 16]);
    assert_eq!(records[5].0, 8);
    assert!(records[5].2 == [0, 0, 0, 8]);
}
fn check_command(raw: &[u8]) {
    assert!(raw.len() >= 31);
    let (pairs, remainder) = raw[31..].as_chunks::<2>();
    assert!(remainder.is_empty());
    let units = pairs
        .iter()
        .map(|b| u16::from_be_bytes([b[0], b[1]]))
        .collect::<Vec<_>>();
    assert_eq!(
        String::from_utf16(&units).unwrap(),
        "QSYS/CHKOBJ OBJ(QSYS/QUSRJOBI) OBJTYPE(*PGM)"
    );
}
#[test]
fn compiled_read_only_suite_compares_all_consumers_on_one_socket_and_reports_no_job_or_getter_data()
{
    let (config, task) = peer::start(|mut stream| {
        check_job(&peer::request(&mut stream, 0x1003, 2));
        stream.write_all(&peer::job(2)).unwrap();
        check_command(&peer::request(&mut stream, 0x1002, 3));
        stream
            .write_all(&peer::terminal(0x8002, 0, 3, &[]))
            .unwrap();
        for corr in [4, 5] {
            check_job(&peer::request(&mut stream, 0x1003, corr));
            for chunk in peer::job(corr).chunks(7) {
                stream.write_all(chunk).unwrap();
            }
        }
        for corr in 6..=9 {
            let raw = peer::request(&mut stream, 0x1003, corr);
            assert_eq!(peer::records(&raw).len(), 7);
            stream
                .write_all(&peer::getter(corr, if corr % 2 == 0 { 0 } else { 37 }))
                .unwrap();
        }
        peer::retrieval(&mut stream, 10);
        peer::defined_command(&peer::request(&mut stream, 0x1002, 12));
        stream
            .write_all(&peer::expected_definition_refusal(12))
            .unwrap();
        check_job(&peer::request(&mut stream, 0x1003, 13));
        stream.write_all(&peer::job(13)).unwrap();
        peer::close(&mut stream);
    });
    let value = document(process::run_bytes(peer::input(config), &[], false), 0);
    assert_eq!(value["version"], 1);
    assert_eq!(value["scenario"], "read_only");
    assert_eq!(value["ok"], true);
    assert_eq!(value["steps"].as_array().unwrap().len(), 11);
    assert_eq!(
        value["comparisons"],
        json!({"job_equal":true,"getters_equal":true})
    );
    assert_eq!(
        value["close"],
        json!({"attempted":true,"ok":true,"failure":null})
    );
    for step in value["steps"].as_array().unwrap() {
        assert_eq!(step["ok"], true);
        assert_eq!(step["disposition"], "ready");
        assert_eq!(step["delivery"], "reply_received");
    }
    assert_eq!(value["steps"][9]["cached"], true);
    assert_eq!(value["steps"][9]["typed"], "expected_host_refusal");
    assert_eq!(value["steps"][9]["wire_return_code"], 1024);
    for index in 4..8 {
        assert_eq!(value["steps"][index]["errno"], 9);
    }
    let serialized = serde_json::to_string(&value).unwrap();
    for forbidden in [
        "QUSRJOBI",
        "QP2USER",
        "CHKOBJ",
        "RTVJOBA",
        "CPD0031",
        "QSYS",
        "user",
        "password",
        "server_seed",
        "raw",
        "getter_value",
        "peer_ip",
    ] {
        assert!(!serialized.contains(forbidden));
    }
    task.join().unwrap();
}
#[test]
fn first_host_api_typed_and_conversation_failures_stop_the_suite_and_keep_close_distinct() {
    for mode in 0..4 {
        let (config, task) = peer::start(move |mut stream| {
            peer::request(&mut stream, 0x1003, 2);
            match mode {
                0 => stream
                    .write_all(&peer::terminal(0x9003, 1024, 2, &[]))
                    .unwrap(),
                1 => {
                    let mut data = vec![0; 128];
                    data[..4].copy_from_slice(&128u32.to_be_bytes());
                    stream
                        .write_all(&peer::terminal(
                            0x8003,
                            0,
                            2,
                            &[(128, data), (8, vec![0, 0, 0, 0, 0, 0, 0, 24])],
                        ))
                        .unwrap();
                }
                2 => {
                    let mut data = vec![0; 128];
                    data[..4].copy_from_slice(&85u32.to_be_bytes());
                    stream
                        .write_all(&peer::terminal(
                            0x8003,
                            0,
                            2,
                            &[(128, data), (8, vec![0; 8])],
                        ))
                        .unwrap();
                }
                _ => {
                    stream.write_all(&peer::job(2)[..9]).unwrap();
                    stream.shutdown(std::net::Shutdown::Write).unwrap();
                }
            }
            if mode == 3 {
                peer::closed(&mut stream);
            } else {
                peer::close(&mut stream);
            }
        });
        let value = document(process::run_bytes(peer::input(config), &[], false), 1);
        assert_eq!(value["ok"], false);
        assert_eq!(value["steps"].as_array().unwrap().len(), 1);
        assert_eq!(
            value["steps"][0]["typed"],
            [
                "host_refusal",
                "api_refusal",
                "interpretation_rejected",
                "conversation_failed"
            ][mode]
        );
        assert_eq!(value["close"]["attempted"], mode != 3);
        assert_eq!(value["close"]["ok"], mode != 3);
        assert_eq!(
            value["steps"][0]["delivery"],
            if mode == 3 {
                "possibly_sent"
            } else {
                "reply_received"
            }
        );
        if mode == 1 {
            assert_eq!(value["steps"][0]["api_available"], 24);
        }
        task.join().unwrap();
    }
}

#[path = "program_probe/queue_oracles.rs"]
mod queue_oracles;
#[path = "program_probe/queue_tests.rs"]
mod queue_tests;

#[path = "program_probe/definition_control.rs"]
mod definition_control;

#[path = "program_probe/admission_oracles.rs"]
mod admission_oracles;
#[path = "program_probe/fault_tests.rs"]
mod fault_tests;

#[path = "program_probe/lists_peer.rs"]
mod lists_peer;

#[path = "program_probe/spool_peer.rs"]
mod spool_peer;

#[path = "program_probe/ifs_peer.rs"]
mod ifs_peer;

#[path = "program_probe/data_queue_peer.rs"]
mod data_queue_peer;

#[path = "program_probe/ddm_peer.rs"]
mod ddm_peer;
