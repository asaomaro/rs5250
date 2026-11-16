//! Black-box verification requires an explicit examples build and runs only the owned compiled native child.
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    path::PathBuf,
    process::{Child, Command, ExitStatus, Stdio},
    thread,
    time::{Duration, Instant},
};
use ts5250_tn5250::protocol::gds::{RecordOptions, build_record};
const INPUT_LIMIT: usize = 1_048_576;
const REJECTED: &[u8] = b"display_probe: invalid verification input\n";
/// Find the built example beside the native profile rather than selecting a program from PATH.
fn binary() -> PathBuf {
    let exe = std::env::current_exe().unwrap();
    for parent in exe.ancestors().skip(1) {
        let candidate = parent.join("examples").join(if cfg!(windows) {
            "display_probe.exe"
        } else {
            "display_probe"
        });
        if candidate.is_file() {
            return candidate;
        }
    }
    panic!("build display_probe first: cargo build -p ts5250-tn5250 --examples");
}
/// Even a failed assertion cannot leave a verification child running.
struct Owned(Child);
impl Drop for Owned {
    /// Reap the owned child even after a deadline or assertion failure.
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
/// Bound child lifetime and both pipes; submitted input and child diagnostics never appear in assertion messages.
fn run(input: &[u8], args: &[&str]) -> (ExitStatus, Vec<u8>, Vec<u8>) {
    let mut command = Command::new(binary());
    command
        .args(args)
        .env_clear()
        .env("PATH", "")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(root) = std::env::var_os("SystemRoot") {
        command.env("SystemRoot", root);
    }
    let mut child = Owned(command.spawn().unwrap());
    let mut stdin = child.0.stdin.take().unwrap();
    let input = input.to_vec();
    let writer = thread::spawn(move || {
        let _ = stdin.write_all(&input);
    });
    let stdout = child.0.stdout.take().unwrap();
    let stderr = child.0.stderr.take().unwrap();
    let out = thread::spawn(move || {
        let mut bytes = Vec::new();
        stdout.take(8_388_609).read_to_end(&mut bytes).unwrap();
        bytes
    });
    let err = thread::spawn(move || {
        let mut bytes = Vec::new();
        stderr.take(4097).read_to_end(&mut bytes).unwrap();
        bytes
    });
    let deadline = Instant::now() + Duration::from_secs(15);
    let status = loop {
        if let Some(status) = child.0.try_wait().unwrap() {
            break status;
        }
        if Instant::now() >= deadline {
            let _ = child.0.kill();
            panic!("display_probe exceeded finite test deadline");
        }
        thread::sleep(Duration::from_millis(10));
    };
    writer.join().unwrap();
    (status, out.join().unwrap(), err.join().unwrap())
}
/// Schema failures are atomic and use only a fixed message, never serde context or submitted labels.
fn reject(input: &[u8], args: &[&str]) {
    let (status, out, err) = run(input, args);
    assert!(!status.success());
    assert!(out.is_empty());
    assert_eq!(err, REJECTED);
}
/// Real native WTD yields a nonempty masked digest receipt while startup is explicitly routed, not applied.
#[test]
fn compiled_probe_applies_native_records_without_printing_screen_or_raw_payload() {
    let startup = build_record(0, &[0x12], RecordOptions::default()).unwrap();
    let wtd = build_record(2, &[4, 17, 0, 0, 193], RecordOptions::default()).unwrap();
    let input=serde_json::to_vec(&json!({"version":1,"ccsid":37,"alternate":2,"steps":[{"record":startup},{"record":wtd},{"ack":true}]})).unwrap();
    let (status, out, err) = run(&input, &[]);
    assert!(status.success() && err.is_empty());
    let value: Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(value["ok"], true);
    assert_eq!(value["results"][0]["status"], "startup");
    assert!(value["results"][0].get("text_digest").is_none());
    let result = &value["results"][1];
    assert_eq!(result["status"], "applied");
    assert_eq!(result["rows"], 24);
    assert_eq!(result["cols"], 80);
    assert_eq!(result["nonblank_unmasked_cells"], 1);
    assert_eq!(result["one_columns_only"], true);
    assert_eq!(result["text_digest"].as_str().unwrap().len(), 64);
    assert!(result.get("text").is_none() && result.get("record").is_none());
    assert_eq!(value["results"][2]["error"], "not_awaiting_message");
}
/// Stdin has an exact byte bound independent of JSON size and trailing whitespace.
#[test]
fn stdin_exact_limit_and_plus_one_have_no_partial_stdout() {
    let mut input = br#"{"version":1,"ccsid":37,"alternate":2,"steps":[]}"#.to_vec();
    input.resize(INPUT_LIMIT, b' ');
    let (status, out, err) = run(&input, &[]);
    assert!(status.success() && err.is_empty());
    assert_eq!(
        serde_json::from_slice::<Value>(&out).unwrap()["results"],
        json!([])
    );
    input.push(b' ');
    reject(&input, &[]);
}
/// Step and record-size limits are separate from the library's typed malformed-record result.
#[test]
fn exact_operation_and_record_limits_are_bounded_before_processing() {
    let startup = build_record(0, &[], RecordOptions::default()).unwrap();
    let mut steps = vec![json!({"record":startup}); 4096];
    let input =
        serde_json::to_vec(&json!({"version":1,"ccsid":37,"alternate":2,"steps":steps})).unwrap();
    let (status, out, err) = run(&input, &[]);
    assert!(status.success() && err.is_empty());
    assert_eq!(
        serde_json::from_slice::<Value>(&out).unwrap()["results"]
            .as_array()
            .unwrap()
            .len(),
        4096
    );
    steps.push(json!({"ack":true}));
    reject(
        &serde_json::to_vec(&json!({"version":1,"ccsid":37,"alternate":2,"steps":steps})).unwrap(),
        &[],
    );
    for (size, ok) in [(65535, true), (65536, false)] {
        let input = serde_json::to_vec(
            &json!({"version":1,"ccsid":37,"alternate":2,"steps":[{"record":vec![0;size]}]}),
        )
        .unwrap();
        if ok {
            let (status, out, err) = run(&input, &[]);
            assert!(status.success() && err.is_empty());
            assert_eq!(
                serde_json::from_slice::<Value>(&out).unwrap()["results"][0]["status"],
                "error"
            );
        } else {
            reject(&input, &[]);
        }
    }
}
/// Duplicate and unknown fields, type/range aliases, malformed JSON and arguments never echo the input canary.
#[test]
fn strict_schema_and_fixed_diagnostics_reject_ambiguous_or_secret_bearing_inputs() {
    for input in [
        r#"{"version":1,"version":1,"ccsid":37,"alternate":2,"steps":[]}"#,
        r#"{"version":1,"ccsid":37,"alternate":2,"steps":[{"record":[],"record":[]}] }"#,
        r#"{"version":1,"ccsid":37,"alternate":2,"steps":[{"ack":true,"ack":true}] }"#,
        r#"{"version":1,"ccsid":37,"alternate":2,"steps":[],"host":"CANARY-PRIVATE-NOT-PRINTED"}"#,
        r#"{"version":1,"ccsid":37,"alternate":2,"steps":[{"record":[1.0]}]}"#,
        r#"{"version":1,"ccsid":37,"alternate":2,"steps":[{"record":[-0]}]}"#,
        r#"{"version":1,"ccsid":37,"alternate":2,"steps":[{"record":[256]}]}"#,
        r#"{"version":1,"ccsid":37,"alternate":2,"steps":[{"ack":false}]}"#,
        r#"{"version":1,"ccsid":37,"alternate":2,"steps":[{"ack":true,"record":[]}]}"#,
        r#"{"version":1,"ccsid":37,"alternate":2,"steps":[{"record":"CANARY-PRIVATE-NOT-PRINTED"}]}"#,
        r#"{"version":1,"ccsid":37,"alternate":2,"steps":[]}{}"#,
        "",
    ] {
        reject(input.as_bytes(), &[]);
    }
    reject(
        br#"{"version":1,"ccsid":37,"alternate":2,"steps":[]}"#,
        &["--unknown"],
    );
}
/// Build a bounded job without writing verification inputs or digests to disk.
fn job(steps: Vec<Value>, ccsid: u32) -> Value {
    let bytes = serde_json::to_vec(&json!({"version":1,"ccsid":ccsid,"alternate":2,"steps":steps}))
        .unwrap();
    let (status, out, err) = run(&bytes, &[]);
    assert!(status.success() && err.is_empty());
    serde_json::from_slice(&out).unwrap()
}
/// The expected complete reply is synthetic; hash framing is independent of the example's formatter.
fn reply_hash(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    hash.update(b"ts5250-display-reply-v1\0");
    hash.update(bytes);
    format!("{:x}", hash.finalize())
}
/// Normal field input uses the real typed API and READ serializer while output stays value-free.
#[test]
fn input_receipts_expose_only_safe_outcome_status_and_reply_hash() {
    let setup = build_record(
        2,
        &[
            4, 64, 4, 17, 0, 8, 17, 1, 2, 29, 64, 0, 32, 0, 4, 193, 0, 194, 0, 19, 1, 3, 4, 66, 0,
            0,
        ],
        RecordOptions::default(),
    )
    .unwrap();
    let out = job(
        vec![
            json!({"record":setup}),
            json!({"input":{"character":"X"}}),
            json!({"input":{"aid":"enter"}}),
            json!({"input":{"key":"delete"}}),
        ],
        37,
    );
    let results = &out["results"];
    assert_eq!(results[1]["input_outcome"], json!({"kind":"accepted"}));
    assert_eq!(results[1]["input_status"]["cursor"], 3);
    let expected = [
        0, 17, 18, 160, 0, 0, 4, 0, 128, 2, 1, 4, 241, 231, 64, 194, 64,
    ];
    assert_eq!(results[2]["effects"]["send_records"], 1);
    assert_eq!(results[2]["effects"]["send_bytes"], 17);
    assert_eq!(
        results[2]["effects"]["reply_digests"],
        json!([reply_hash(&expected)])
    );
    assert_eq!(results[2]["input_status"]["locked"], true);
    assert_eq!(
        results[3]["input_outcome"],
        json!({"kind":"ignored","reason":"locked"})
    );
    for result in results.as_array().unwrap() {
        assert!(
            result.get("character").is_none()
                && result.get("record").is_none()
                && result.get("text").is_none()
        );
    }
}
/// Supplementary input remains one action/scalar and its declared field makes all typed content digest-invisible.
#[test]
fn supplementary_input_is_one_typed_scalar_and_never_echoed() {
    let setup = build_record(
        2,
        &[
            4, 64, 4, 17, 0, 8, 17, 1, 2, 29, 64, 0, 144, 4, 145, 176, 32, 0, 8, 19, 1, 3,
        ],
        RecordOptions::default(),
    )
    .unwrap();
    let out = job(
        vec![
            json!({"record":setup}),
            json!({"input":{"character":"𠀋"}}),
            json!({"input":{"move_to":{"row":24,"column":0}}}),
        ],
        37,
    );
    assert_eq!(out["results"][1]["input_outcome"]["kind"], "accepted");
    assert_eq!(out["results"][1]["one_columns_only"], false);
    assert_eq!(
        out["results"][1]["text_digest"],
        out["results"][0]["text_digest"]
    );
    assert_eq!(out["results"][1]["nonblank_unmasked_cells"], 0);
    assert_eq!(out["results"][2]["status"], "error");
    assert!(!out.to_string().contains('𠀋'));
}
/// Every ordinary AID queues or sends through its existing owner; header-only differences and Sysreq have real distinct statuses.
#[test]
fn all_thirty_seven_aids_are_reachable_through_closed_probe_names() {
    let names = [
        "enter",
        "f1",
        "f2",
        "f3",
        "f4",
        "f5",
        "f6",
        "f7",
        "f8",
        "f9",
        "f10",
        "f11",
        "f12",
        "f13",
        "f14",
        "f15",
        "f16",
        "f17",
        "f18",
        "f19",
        "f20",
        "f21",
        "f22",
        "f23",
        "f24",
        "page_up",
        "page_down",
        "clear",
        "help",
        "print",
        "record_backspace",
        "pa1",
        "pa2",
        "pa3",
        "sysreq",
        "attn",
        "test_request",
    ];
    for name in names {
        let out = job(vec![json!({"input":{"aid":name}})], 37);
        let r = &out["results"][0];
        assert_eq!(r["input_outcome"]["kind"], "accepted", "aid={name}");
        match name {
            "attn" | "test_request" => {
                let flag = if name == "attn" { 64 } else { 2 };
                let bytes = [0, 10, 18, 160, 0, 0, 4, flag, 0, 0];
                assert_eq!(r["effects"]["reply_digests"], json!([reply_hash(&bytes)]));
                assert_eq!(r["input_status"]["locked"], name == "test_request");
            }
            "sysreq" => {
                assert_eq!(r["input_status"]["sysreq"], true);
                assert_eq!(r["field_count"], 1);
                assert_eq!(r["input_status"]["locked"], false);
                assert_eq!(r["effects"]["send_records"], 0);
            }
            _ => {
                assert_eq!(r["input_status"]["locked"], true);
                assert_eq!(r["effects"]["reply_digests"], json!([]));
            }
        }
    }
}
/// A late schema error rejects the entire job before stdout, including nested duplicates and multi-scalar strings.
#[test]
fn input_shape_matrix_rejects_unknown_mixed_duplicate_and_non_scalar_values() {
    for value in [
        json!(null),
        json!(true),
        json!([]),
        json!({}),
        json!({"character":false}),
        json!({"character":""}),
        json!({"character":"XY"}),
        json!({"character":"e\u{301}"}),
        json!({"key":5}),
        json!({"key":"Reset"}),
        json!({"aid":"F1"}),
        json!({"aid":"unknown"}),
        json!({"character":"X","key":"reset"}),
        json!({"move_to":null}),
        json!({"move_to":{}}),
        json!({"move_to":{"row":0}}),
        json!({"move_to":{"row":0,"column":0,"path":"CANARY-PRIVATE"}}),
        json!({"move_to":{"row":27,"column":0}}),
        json!({"move_to":{"row":0,"column":132}}),
        json!({"move_to":{"row":-1,"column":0}}),
        json!({"move_to":{"row":1.0,"column":0}}),
    ] {
        let bytes=serde_json::to_vec(&json!({"version":1,"ccsid":37,"alternate":2,"steps":[{"input":{"key":"reset"}},{"input":value}]})).unwrap();
        reject(&bytes, &[]);
    }
    for input in [
        r#"{"version":1,"ccsid":37,"alternate":2,"steps":[{"input":{"character":"X","character":"Y"}}]}"#,
        r#"{"version":1,"ccsid":37,"alternate":2,"steps":[{"input":{"move_to":{"row":0,"row":1,"column":0}}}]}"#,
        r#"{"version":1,"ccsid":37,"alternate":2,"steps":[{"input":{"move_to":{"row":-0,"column":0}}}]}"#,
        r#"{"version":1,"ccsid":37,"alternate":2,"steps":[{"input":{"character":"\ud800"}}]}"#,
        r#"{"version":1,"ccsid":37,"alternate":2,"steps":[{"input":{"key":"reset"},"ack":true}]}"#,
    ] {
        reject(input.as_bytes(), &[]);
    }
}
/// Pre-Sysreq fields remain masked during the mode, repeat Sysreq does not replace that set, and closing drops the scoped observation metadata.
#[test]
fn sysreq_digest_unions_preexisting_fields_without_permanent_taint() {
    let setup = build_record(
        2,
        &[
            4, 64, 4, 17, 0, 8, 17, 1, 2, 29, 64, 0, 32, 0, 4, 193, 194, 195, 196, 19, 1, 3,
        ],
        RecordOptions::default(),
    )
    .unwrap();
    let cf = build_record(2, &[4, 80], RecordOptions::default()).unwrap();
    let out = job(
        vec![
            json!({"record":setup}),
            json!({"input":{"aid":"sysreq"}}),
            json!({"input":{"character":"X"}}),
            json!({"input":{"aid":"sysreq"}}),
            json!({"input":{"key":"reset"}}),
            json!({"record":cf}),
        ],
        37,
    );
    let rows = out["results"].as_array().unwrap();
    for (i, masked) in [4, 82, 82, 82, 4, 0].into_iter().enumerate() {
        assert_eq!(rows[i]["masked_cells"], masked, "step={i}");
    }
    for row in &rows[..5] {
        assert_eq!(row["text_digest"], rows[0]["text_digest"]);
        assert_eq!(row["nonblank_unmasked_cells"], 0);
    }
    assert_eq!(rows[5]["nonblank_unmasked_cells"], 4);
    assert_ne!(rows[5]["text_digest"], rows[0]["text_digest"]);
}
/// Retained metadata touching a Four trail closes the whole span even though the current PS overlay no longer declares that field.
#[test]
fn sysreq_retained_field_mask_closes_received_four() {
    let setup = build_record(
        2,
        &[
            4, 64, 4, 17, 0, 8, 17, 1, 3, 29, 64, 0, 32, 0, 1, 17, 1, 3, 21, 0, 12, 217, 84, 64, 0,
            4, 176, 216, 64, 220, 11, 19, 1, 4,
        ],
        RecordOptions::default(),
    )
    .unwrap();
    let out = job(
        vec![json!({"record":setup}), json!({"input":{"aid":"sysreq"}})],
        1399,
    );
    assert_eq!(out["results"][0]["masked_cells"], 4);
    assert_eq!(out["results"][1]["masked_cells"], 82);
    assert_eq!(
        out["results"][0]["text_digest"],
        out["results"][1]["text_digest"]
    );
    assert_eq!(out["results"][1]["one_columns_only"], false);
}
/// Interactive Sysreq continuation returns one reply digest; ordinary message waits remain Busy, and fatal suffixes emit no partial reply batch.
#[test]
fn continuation_input_ack_and_fatal_disposition_are_fixed_metadata() {
    let setup = build_record(
        2,
        &[
            4, 64, 4, 17, 0, 8, 17, 1, 2, 29, 64, 0, 32, 0, 4, 193, 194, 0, 0, 19, 1, 3, 4, 66, 0,
            0,
        ],
        RecordOptions::default(),
    )
    .unwrap();
    let wait = build_record(2, &[4, 17, 0, 8, 194], RecordOptions::default()).unwrap();
    let out = job(
        vec![
            json!({"record":setup.clone()}),
            json!({"input":{"aid":"sysreq"}}),
            json!({"record":wait}),
            json!({"input":{"character":"X"}}),
            json!({"input":{"aid":"enter"}}),
        ],
        37,
    );
    assert_eq!(
        out["results"][2]["progress"],
        "awaiting_system_request_response"
    );
    assert_eq!(
        out["results"][3]["progress"],
        "awaiting_system_request_response"
    );
    assert_eq!(out["results"][4]["progress"], "complete");
    assert_eq!(
        out["results"][4]["effects"]["reply_digests"],
        json!([reply_hash(&[0, 11, 18, 160, 0, 0, 4, 4, 0, 0, 231])])
    );
    let wait = build_record(
        2,
        &[4, 33, 240, 240, 240, 241, 4, 17, 0, 8, 194],
        RecordOptions::default(),
    )
    .unwrap();
    let out = job(
        vec![
            json!({"record":wait}),
            json!({"input":{"key":"reset"}}),
            json!({"ack":true}),
        ],
        37,
    );
    assert_eq!(out["results"][0]["progress"], "awaiting_message_ack");
    assert_eq!(out["results"][1]["error"], "busy");
    assert_eq!(out["results"][2]["progress"], "complete");
    let fail = build_record(2, &[4, 17, 0, 8, 194, 4, 255], RecordOptions::default()).unwrap();
    let out = job(
        vec![
            json!({"record":setup}),
            json!({"input":{"aid":"sysreq"}}),
            json!({"record":fail}),
            json!({"input":{"aid":"enter"}}),
            json!({"input":{"key":"reset"}}),
        ],
        37,
    );
    assert_eq!(out["results"][3]["status"], "fatal");
    assert!(out["results"][3].get("effects").is_none());
    assert_eq!(out["results"][4]["status"], "closed");
}
