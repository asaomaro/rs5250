//! A known diagnostic is an explicit negative control, not business success or permission to accept arbitrary host failure.
use super::{peer, process};
use serde_json::Value;
use std::io::Write;
/// Pass all unrelated program/service checks before injecting only the definition execution terminal.
fn start(
    reply: (u16, u16, bool, bool, bool, bool),
    accepted: bool,
    closed: bool,
) -> (Value, std::thread::JoinHandle<()>) {
    let (cp, rc, correct, tail, include, extra_unknown) = reply;
    peer::start(move |mut stream| {
        for corr in 2..=9 {
            peer::request(&mut stream, if corr == 3 { 0x1002 } else { 0x1003 }, corr);
            let reply = match corr {
                2 | 4 | 5 => peer::job(corr),
                3 => peer::terminal(0x8002, 0, corr, &[]),
                _ => peer::getter(corr, if corr.is_multiple_of(2) { 0 } else { 37 }),
            };
            stream.write_all(&reply).unwrap();
        }
        peer::retrieval(&mut stream, 10);
        peer::defined_command(&peer::request(&mut stream, 0x1002, 12));
        stream
            .write_all(&peer::defined_reply(
                12,
                cp,
                rc,
                correct,
                tail,
                include,
                extra_unknown,
            ))
            .unwrap();
        if accepted {
            peer::request(&mut stream, 0x1003, 13);
            stream.write_all(&peer::job(13)).unwrap();
        }
        if closed {
            peer::closed(&mut stream);
        } else {
            peer::close(&mut stream);
        }
    })
}
/// Complete JSON and exitcode are checked together; raw diagnostic ID and fixed target names stay private.
fn document(output: process::Output, code: i32) -> Value {
    assert_eq!(output.code, code);
    assert!(output.stderr.is_empty());
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["scenario"], "read_only");
    let text = std::str::from_utf8(&output.stdout).unwrap();
    for forbidden in ["RTVJOBA", "CPD0031", "QSYS", "diagnostic_id", "raw"] {
        assert!(!text.contains(forbidden));
    }
    value
}
#[test]
fn known_refusal_in_each_supported_diagnostic_format_requires_final_job_and_close() {
    for (cp, rc) in [(0x1102, 1024), (0x1106, 1025), (0x1107, 771)] {
        let (config, task) = start((cp, rc, true, false, true, false), true, false);
        let value = document(process::run_bytes(peer::input(config), &[], false), 0);
        let steps = value["steps"].as_array().unwrap();
        assert_eq!(steps.len(), 11);
        assert!(steps.iter().all(|row| row["ok"] == true));
        let control = &steps[9];
        assert_eq!(control["step"], "defined_command");
        assert_eq!(control["typed"], "expected_host_refusal");
        assert_eq!(control["wire_return_code"], rc);
        assert_eq!(control["cached"], true);
        assert_eq!(control["disposition"], "ready");
        assert_eq!(control["delivery"], "reply_received");
        assert_eq!(steps[10]["step"], "job_final");
        assert_eq!(value["comparisons"]["job_equal"], true);
        assert_eq!(value["close"]["ok"], true);
        task.join().unwrap();
    }
}
#[test]
fn successful_rc_wrong_or_missing_id_unknown_format_tail_and_closed_refusal_are_not_the_control() {
    for (cp, rc, correct, tail, include, extra_unknown, closed) in [
        (0x1106, 0, true, false, true, false, false),
        (0x1106, 1024, false, false, true, false, false),
        (0x1199, 1024, true, false, true, false, true),
        (0x1106, 1024, true, true, true, false, true),
        (0x1106, 1024, true, false, false, false, false),
        (0x1106, 257, true, false, true, false, true),
        // The first diagnostic is valid CPD0031; only the sibling prevents full-envelope support.
        (0x1106, 1024, true, false, true, true, true),
    ] {
        let (config, task) = start(
            (cp, rc, correct, tail, include, extra_unknown),
            false,
            closed,
        );
        let value = document(process::run_bytes(peer::input(config), &[], false), 1);
        let steps = value["steps"].as_array().unwrap();
        assert_eq!(steps.len(), 10);
        assert!(steps[..9].iter().all(|row| row["ok"] == true));
        let control = &steps[9];
        assert_eq!(control["ok"], false);
        assert_ne!(control["typed"], "expected_host_refusal");
        assert_eq!(control["cached"], true);
        assert_eq!(control["wire_return_code"], rc);
        assert_eq!(control["delivery"], "reply_received");
        assert_eq!(
            control["disposition"],
            if closed { "closed" } else { "ready" }
        );
        assert_eq!(value["close"]["attempted"], !closed);
        assert_eq!(value["ok"], false);
        task.join().unwrap();
    }
}
