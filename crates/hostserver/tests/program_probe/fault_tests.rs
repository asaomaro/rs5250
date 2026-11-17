use super::{peer, process};
#[path = "fault_peer.rs"]
mod fault_peer;
use fault_peer::{QueueFault, ReadFault};
use serde_json::Value;
/// Reject unknown or missing metadata keys without printing their values.
fn exact_keys(value: &Value, keys: &[&str]) {
    let object = value.as_object().expect("receipt object");
    assert_eq!(object.len(), keys.len());
    assert!(object.keys().all(|key| keys.contains(&key.as_str())));
}
/// Error owners have only fixed program codes or the existing closed client failure metadata.
fn failure_keys(value: &Value) {
    if value.is_null() {
        return;
    }
    exact_keys(
        value,
        if value.get("phase").is_some() {
            &["error", "phase", "delivery", "closed", "host_return_code"]
        } else {
            &["error"]
        },
    );
}
/// Check complete compiled status/JSON and exact receipt keys, so an added raw/secret field is a behavioral failure.
fn document(output: process::Output, code: i32, scenario: &str) -> Value {
    assert_eq!(output.code, code);
    assert!(output.stderr.is_empty());
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["scenario"], scenario);
    assert_eq!(value["version"], 1);
    if scenario == "queue" {
        exact_keys(
            &value,
            &[
                "version",
                "scenario",
                "ok",
                "steps",
                "ownership",
                "cleanup",
                "close",
                "failure",
            ],
        );
        exact_keys(&value["ownership"], &["creation", "job", "remote_unknown"]);
        exact_keys(
            &value["cleanup"],
            &[
                "attempted",
                "job_checked",
                "ok",
                "deleted",
                "absence_confirmed",
                "reason",
            ],
        );
    } else {
        exact_keys(
            &value,
            &[
                "version",
                "scenario",
                "ok",
                "steps",
                "comparisons",
                "close",
                "failure",
            ],
        );
        exact_keys(&value["comparisons"], &["job_equal", "getters_equal"]);
    }
    exact_keys(&value["close"], &["attempted", "ok", "failure"]);
    failure_keys(&value["failure"]);
    failure_keys(&value["close"]["failure"]);
    for step in value["steps"].as_array().unwrap() {
        exact_keys(
            step,
            if scenario == "queue" {
                &[
                    "step",
                    "ok",
                    "wire_return_code",
                    "typed",
                    "disposition",
                    "delivery",
                    "api_provided",
                    "api_available",
                    "errno",
                    "cached",
                    "failure",
                    "cycle",
                    "empty",
                    "partial",
                    "key_usable",
                    "elapsed_ms",
                ]
            } else {
                &[
                    "step",
                    "ok",
                    "wire_return_code",
                    "typed",
                    "disposition",
                    "delivery",
                    "api_provided",
                    "api_available",
                    "errno",
                    "cached",
                    "failure",
                ]
            },
        );
        failure_keys(&step["failure"]);
        for (key, field) in step.as_object().unwrap() {
            assert!(
                [
                    "step",
                    "ok",
                    "wire_return_code",
                    "typed",
                    "disposition",
                    "delivery",
                    "api_provided",
                    "api_available",
                    "errno",
                    "cached",
                    "failure",
                    "cycle",
                    "empty",
                    "partial",
                    "key_usable",
                    "elapsed_ms"
                ]
                .contains(&key.as_str())
            );
            if key != "failure" {
                assert!(!field.is_object() && !field.is_array());
            }
        }
    }
    let raw = std::str::from_utf8(&output.stdout).unwrap();
    for canary in [
        "QUSRJOBI",
        "QP2USER",
        "VERIFYQ",
        "QTEMP",
        "CPF9801",
        "password",
        "server_seed",
        "raw_key",
        "payload",
        "digest",
        "peer_ip",
    ] {
        assert!(!raw.contains(canary));
    }
    assert!(output.stdout.len() <= 65536);
    value
}
/// Every prefix operation succeeds independently; the selected fault must be the first failing step.
fn first_failure(value: &Value, index: usize, label: &str, typed: &str) {
    let steps = value["steps"].as_array().unwrap();
    assert!(steps[..index].iter().all(|row| row["ok"] == true));
    assert_eq!(steps[index]["step"], label);
    assert_eq!(steps[index]["ok"], false);
    assert_eq!(steps[index]["typed"], typed);
}
#[test]
fn pcml_only_job_identity_difference_is_not_hidden_by_unchanged_ordinary_job_reads() {
    let (config, task) = fault_peer::readonly(ReadFault::PcmlIdentity);
    let value = document(
        process::run_bytes(fault_peer::input(config, false, 3000), &[], false),
        1,
        "read_only",
    );
    first_failure(&value, 3, "pcml_job", "comparison_mismatch");
    assert_eq!(value["steps"].as_array().unwrap().len(), 4);
    assert_eq!(value["steps"][3]["wire_return_code"], 0);
    assert_eq!(value["steps"][3]["delivery"], "reply_received");
    assert_eq!(value["comparisons"]["job_equal"], false);
    assert_eq!(value["close"]["ok"], true);
    task.join().unwrap();
}
#[test]
fn intermediate_program_and_definition_failures_keep_complete_typed_results_distinct_from_wire_failure()
 {
    for fault in [
        ReadFault::ProgramCut,
        ReadFault::DefinitionWire,
        ReadFault::DefinitionText,
    ] {
        let (config, task) = fault_peer::readonly(fault);
        let value = document(
            process::run_bytes(fault_peer::input(config, false, 3000), &[], false),
            1,
            "read_only",
        );
        let typed = matches!(fault, ReadFault::DefinitionText);
        let index = if matches!(fault, ReadFault::ProgramCut) {
            2
        } else {
            8
        };
        first_failure(
            &value,
            index,
            if index == 2 {
                "job_after"
            } else {
                "definition"
            },
            if typed {
                "interpretation_rejected"
            } else {
                "conversation_failed"
            },
        );
        assert_eq!(value["steps"].as_array().unwrap().len(), index + 1);
        assert_eq!(
            value["steps"][index]["delivery"],
            if typed {
                "reply_received"
            } else {
                "possibly_sent"
            }
        );
        assert_eq!(value["close"]["attempted"], typed);
        assert_eq!(value["close"]["ok"], typed);
        task.join().unwrap();
    }
}
#[test]
fn stale_and_queued_extra_replies_close_without_retry_after_the_next_explicit_send_may_have_occurred()
 {
    for fault in [ReadFault::Stale, ReadFault::Extra] {
        let (config, task) = fault_peer::readonly(fault);
        let value = document(
            process::run_bytes(fault_peer::input(config, false, 3000), &[], false),
            1,
            "read_only",
        );
        let index = usize::from(matches!(fault, ReadFault::Extra));
        first_failure(
            &value,
            index,
            if index == 0 {
                "job_before"
            } else {
                "existence"
            },
            "conversation_failed",
        );
        assert_eq!(
            value["steps"][index]["failure"]["error"],
            "correlation_mismatch"
        );
        assert_eq!(value["steps"][index]["delivery"], "possibly_sent");
        assert_eq!(value["close"]["attempted"], false);
        task.join().unwrap();
    }
}
#[test]
fn fragmented_headers_and_bodies_across_bootstrap_program_service_and_definition_still_succeed() {
    let (config, task) = fault_peer::readonly(ReadFault::Fragmented);
    let value = document(
        process::run_bytes(fault_peer::input(config, false, 3000), &[], false),
        0,
        "read_only",
    );
    assert_eq!(value["steps"].as_array().unwrap().len(), 11);
    assert!(
        value["steps"]
            .as_array()
            .unwrap()
            .iter()
            .all(|step| step["ok"] == true)
    );
    assert_eq!(value["comparisons"]["job_equal"], true);
    assert_eq!(value["comparisons"]["getters_equal"], true);
    assert_eq!(value["close"]["ok"], true);
    task.join().unwrap();
}
#[test]
fn valid_queue_data_text_key_partial_and_empty_mismatches_stop_main_but_permit_verified_finally() {
    for fault in [
        QueueFault::DataZero,
        QueueFault::TextOnly,
        QueueFault::Partial,
        QueueFault::KeyMismatch,
        QueueFault::Nonempty,
        QueueFault::MalformedReceiver,
    ] {
        let (config, task) = fault_peer::queue(fault);
        let value = document(
            process::run_bytes(fault_peer::input(config, true, 3000), &[], false),
            1,
            "queue",
        );
        let (index, label) = match fault {
            QueueFault::KeyMismatch => (6, "same_again"),
            QueueFault::Nonempty => (8, "any_empty"),
            _ => (5, "same"),
        };
        first_failure(
            &value,
            index,
            label,
            if matches!(fault, QueueFault::MalformedReceiver) {
                "interpretation_rejected"
            } else {
                "comparison_mismatch"
            },
        );
        assert_eq!(value["steps"][index]["wire_return_code"], 0);
        assert_eq!(value["steps"][index]["delivery"], "reply_received");
        assert_eq!(value["steps"][index]["disposition"], "ready");
        assert_eq!(value["steps"].as_array().unwrap().len(), index + 4);
        assert_eq!(value["cleanup"]["ok"], true);
        assert_eq!(value["cleanup"]["reason"], "completed");
        assert_eq!(value["ownership"]["remote_unknown"], false);
        assert_eq!(value["close"]["ok"], true);
        if matches!(fault, QueueFault::Partial) {
            assert_eq!(value["steps"][index]["partial"], true);
        }
        if matches!(fault, QueueFault::Nonempty) {
            assert_eq!(value["steps"][index]["empty"], false);
        }
        task.join().unwrap();
    }
}
#[test]
fn successful_queue_main_cannot_hide_cleanup_job_refusal_delete_uncertainty_or_missing_absence_confirmation()
 {
    for fault in [
        QueueFault::CleanupJobApi,
        QueueFault::CleanupJobHost,
        QueueFault::DeleteHost,
        QueueFault::DeleteCut,
        QueueFault::AbsenceExisting,
        QueueFault::AbsenceWrongId,
    ] {
        let (config, task) = fault_peer::queue(fault);
        let value = document(
            process::run_bytes(fault_peer::input(config, true, 3000), &[], false),
            1,
            "queue",
        );
        let steps = value["steps"].as_array().unwrap();
        assert!(steps[..29].iter().all(|step| step["ok"] == true));
        assert_eq!(value["ok"], false);
        assert_eq!(value["cleanup"]["ok"], false);
        assert_eq!(value["ownership"]["remote_unknown"], true);
        match fault {
            QueueFault::CleanupJobApi | QueueFault::CleanupJobHost => {
                assert_eq!(value["cleanup"]["attempted"], false);
                assert_eq!(value["cleanup"]["job_checked"], true);
                assert_eq!(value["cleanup"]["reason"], "pre_cleanup_job_unconfirmed");
                assert_eq!(steps.len(), 30);
                assert_eq!(
                    steps[29]["typed"],
                    if matches!(fault, QueueFault::CleanupJobApi) {
                        "api_refusal"
                    } else {
                        "host_refusal"
                    }
                );
            }
            QueueFault::DeleteHost | QueueFault::DeleteCut => {
                assert_eq!(value["cleanup"]["attempted"], true);
                assert_eq!(value["cleanup"]["deleted"], false);
                assert_eq!(value["cleanup"]["reason"], "delete_unconfirmed");
                assert_eq!(steps.len(), 31);
                assert_eq!(
                    steps[30]["typed"],
                    if matches!(fault, QueueFault::DeleteCut) {
                        "conversation_failed"
                    } else {
                        "host_refusal"
                    }
                );
                assert_eq!(
                    steps[30]["delivery"],
                    if matches!(fault, QueueFault::DeleteCut) {
                        "possibly_sent"
                    } else {
                        "reply_received"
                    }
                );
            }
            _ => {
                assert_eq!(value["cleanup"]["deleted"], true);
                assert_eq!(value["cleanup"]["absence_confirmed"], false);
                assert_eq!(value["cleanup"]["reason"], "absence_unconfirmed");
                assert_eq!(steps.len(), 32);
            }
        }
        assert_eq!(
            value["close"]["attempted"],
            !matches!(fault, QueueFault::DeleteCut)
        );
        task.join().unwrap();
    }
}
#[test]
fn created_queue_read_stale_truncated_deadline_and_fatal_terminal_skip_unsafe_cleanup_and_never_reconnect()
 {
    for fault in [
        QueueFault::ReadStale,
        QueueFault::ReadCut,
        QueueFault::ReadDeadline,
        QueueFault::ReadFatal,
    ] {
        let (config, task) = fault_peer::queue(fault);
        let began = std::time::Instant::now();
        let output = process::run_bytes(
            fault_peer::input(
                config,
                true,
                if matches!(fault, QueueFault::ReadDeadline) {
                    250
                } else {
                    3000
                },
            ),
            &[],
            false,
        );
        let elapsed = began.elapsed();
        let value = document(output, 1, "queue");
        // This loose regression boundary includes process/bootstrap costs but excludes the later listener-observation join.
        // It distinguishes the explicit 250ms local deadline from silently using the default multi-second timeout.
        if matches!(fault, QueueFault::ReadDeadline) {
            assert!(elapsed < std::time::Duration::from_secs(2));
        }
        let fatal = matches!(fault, QueueFault::ReadFatal);
        first_failure(
            &value,
            5,
            "same",
            if fatal {
                "host_refusal"
            } else {
                "conversation_failed"
            },
        );
        assert_eq!(value["steps"].as_array().unwrap().len(), 6);
        assert_eq!(
            value["steps"][5]["delivery"],
            if fatal {
                "reply_received"
            } else {
                "possibly_sent"
            }
        );
        if matches!(fault, QueueFault::ReadDeadline) {
            assert_eq!(value["steps"][5]["failure"]["error"], "timeout");
        }
        if matches!(fault, QueueFault::ReadStale) {
            assert_eq!(
                value["steps"][5]["failure"]["error"],
                "correlation_mismatch"
            );
        }
        assert_eq!(value["cleanup"]["attempted"], false);
        assert_eq!(value["cleanup"]["reason"], "conversation_closed");
        assert_eq!(value["ownership"]["remote_unknown"], true);
        assert_eq!(value["close"]["attempted"], false);
        task.join().unwrap();
    }
}
#[test]
fn an_early_empty_host_wait_is_not_success_even_when_the_owned_queue_is_safely_deleted() {
    let (config, task) = fault_peer::queue(QueueFault::EarlyWait);
    let value = document(
        process::run_bytes(fault_peer::input(config, true, 3000), &[], false),
        1,
        "queue",
    );
    first_failure(&value, 28, "wait_empty", "comparison_mismatch");
    assert!(value["steps"][28]["elapsed_ms"].as_u64().unwrap() < 900);
    assert_eq!(value["cleanup"]["ok"], true);
    assert_eq!(value["ownership"]["remote_unknown"], false);
    assert_eq!(value["close"]["ok"], true);
    task.join().unwrap();
}
