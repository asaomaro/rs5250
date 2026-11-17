use super::{peer, process};
#[path = "queue_peer.rs"]
mod queue_peer;
use queue_peer::Mode;
use serde_json::Value;
/// Real binary status and complete JSON must agree; no partial or diagnostic output is accepted as a receipt.
fn document(output: process::Output, code: i32) -> Value {
    assert_eq!(output.code, code);
    assert!(output.stderr.is_empty());
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["version"], 1);
    assert_eq!(value["scenario"], "queue");
    assert!(output.stdout.len() <= 65536);
    value
}
#[test]
fn explicit_queue_runs_32_requests_with_raw_data_key_semantics_timed_wait_and_verified_finally_cleanup()
 {
    let (config, task) = queue_peer::start(Mode::Success);
    let value = document(
        process::run_bytes(queue_peer::input(config, 3000), &[], false),
        0,
    );
    assert_eq!(value["ok"], true);
    let steps = value["steps"].as_array().unwrap();
    assert_eq!(steps.len(), 32);
    assert!(steps.iter().all(|step| step["ok"] == true));
    for cycle in 0..3 {
        let base = 4 + cycle * 8;
        assert_eq!(steps[base]["step"], "send");
        assert_eq!(steps[base]["cycle"], cycle);
        for offset in [1, 2, 3, 5] {
            assert_eq!(steps[base + offset]["key_usable"], true);
            assert_eq!(steps[base + offset]["partial"], false);
        }
        assert_eq!(steps[base + 6]["key_usable"], false);
        for offset in [4, 7] {
            assert_eq!(steps[base + offset]["empty"], true);
        }
    }
    assert!((900..=6000).contains(&steps[28]["elapsed_ms"].as_u64().unwrap()));
    assert_eq!(
        value["ownership"],
        serde_json::json!({"creation":"confirmed","job":"matched","remote_unknown":false})
    );
    assert_eq!(
        value["cleanup"],
        serde_json::json!({"attempted":true,"job_checked":true,"ok":true,"deleted":true,"absence_confirmed":true,"reason":"completed"})
    );
    assert_eq!(value["close"]["ok"], true);
    let serialized = serde_json::to_string(&value).unwrap();
    for forbidden in [
        "QTEMP", "VERIFYQ", "QMHSNDM", "CPF9801", "AAAA", "raw_key", "payload", "job_name",
        "digest",
    ] {
        assert!(!serialized.contains(forbidden));
    }
    task.join().unwrap();
}
#[test]
fn handled_send_refusal_can_cleanup_but_neither_job_mismatch_authorizes_deletion() {
    for mode in [
        Mode::SendApiRefusal,
        Mode::PostJobMismatch,
        Mode::PreCleanupMismatch,
    ] {
        let (config, task) = queue_peer::start(mode);
        let value = document(
            process::run_bytes(queue_peer::input(config, 3000), &[], false),
            1,
        );
        assert_eq!(value["ok"], false);
        assert_eq!(value["ownership"]["creation"], "confirmed");
        assert_eq!(value["close"]["ok"], true);
        match mode {
            Mode::SendApiRefusal => {
                assert_eq!(value["steps"][4]["typed"], "api_refusal");
                assert_eq!(value["steps"][4]["api_available"], 24);
                assert_eq!(value["cleanup"]["ok"], true);
                assert_eq!(value["ownership"]["remote_unknown"], false);
                assert_eq!(value["steps"].as_array().unwrap().len(), 8);
            }
            Mode::PostJobMismatch => {
                assert_eq!(value["cleanup"]["attempted"], false);
                assert_eq!(value["cleanup"]["job_checked"], false);
                assert_eq!(value["cleanup"]["reason"], "post_create_job_unconfirmed");
                assert_eq!(value["ownership"]["job"], "mismatch");
                assert_eq!(value["ownership"]["remote_unknown"], true);
            }
            Mode::PreCleanupMismatch => {
                assert_eq!(value["cleanup"]["attempted"], false);
                assert_eq!(value["cleanup"]["job_checked"], true);
                assert_eq!(value["cleanup"]["reason"], "pre_cleanup_job_unconfirmed");
                assert_eq!(value["ownership"]["job"], "mismatch");
                assert_eq!(value["ownership"]["remote_unknown"], true);
            }
            _ => unreachable!(),
        }
        task.join().unwrap();
    }
}
#[test]
fn uncertain_create_and_local_wait_timeout_never_start_cleanup_or_another_connection() {
    for mode in [Mode::CreateUnknown, Mode::WaitTimeout] {
        let (config, task) = queue_peer::start(mode);
        let value = document(
            process::run_bytes(queue_peer::input(config, 250), &[], false),
            1,
        );
        assert_eq!(value["ok"], false);
        assert_eq!(value["cleanup"]["attempted"], false);
        assert_eq!(value["cleanup"]["ok"], false);
        assert_eq!(value["close"]["attempted"], false);
        assert_eq!(value["ownership"]["remote_unknown"], true);
        let last = value["steps"].as_array().unwrap().last().unwrap();
        assert_eq!(last["typed"], "conversation_failed");
        assert_eq!(last["delivery"], "possibly_sent");
        match mode {
            Mode::CreateUnknown => {
                assert_eq!(value["ownership"]["creation"], "unconfirmed");
                assert_eq!(value["cleanup"]["reason"], "create_unconfirmed");
            }
            Mode::WaitTimeout => {
                assert_eq!(value["ownership"]["creation"], "confirmed");
                assert_eq!(value["cleanup"]["reason"], "conversation_closed");
                assert_eq!(last["failure"]["error"], "timeout");
            }
            _ => unreachable!(),
        }
        task.join().unwrap();
    }
}
