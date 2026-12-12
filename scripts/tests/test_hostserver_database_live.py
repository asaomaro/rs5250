#!/usr/bin/env python3
"""Exercise the SQL harness boundary without an external host."""

import importlib.util
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import unittest

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))
import hostserver_database_contract as database
from hostserver_database_contract import InvalidReceipt, decode
from hostserver_program import contract as common
from hostserver_verification import ConfigurationError

SPEC = importlib.util.spec_from_file_location("hostserver_database_live", SCRIPTS / "hostserver-database-live.py")
live = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(live)

ENVIRONMENT = {
    "AUDIT_HOST": "127.0.0.1",
    "AUDIT_USER": "TESTUSER",
    "AUDIT_PASSWORD": "PASSWORD_CANARY",
    "AUDIT_FACTOR": "TARGET_FACTOR_CANARY",
    "AUDIT_CONTROL_FACTOR": "CONTROL_FACTOR_CANARY",
}


def options(scenario="read_only", *arguments):
    return live.parser().parse_args([
        "--binary", sys.executable, "--scenario", scenario, "--security", "plaintext",
        "--env-prefix", "AUDIT", *arguments,
    ])


def read_only():
    return {"version": 1, "scenario": "read_only", "ok": True, "failure": None, "sql_operations": 3}


def uncertain():
    return {
        "version": 1, "scenario": "transaction", "ok": False, "sql_operations": 0,
        "failure": {"error": "unexpected_eof", "phase": "database_exchange",
                    "delivery": "possibly_sent", "closed": True},
        "transaction": {
            "creation_confirmed": False, "commit_acknowledged": False,
            "rollback_acknowledged": False, "settings_confirmed": False,
            "rows_after_rollback": None,
            "drop_acknowledged": False, "absence_confirmed": False, "remote_unknown": True,
        },
    }


def process(value, status=None):
    return {
        "reason": status,
        "exit_code": int(not value["ok"]),
        "child_stopped": True,
        "stdout": bytearray(json.dumps(value).encode()),
        "stderr": bytearray(),
    }


class DatabaseLiveTests(unittest.TestCase):
    def test_database_and_control_inputs_use_the_explicit_provider(self):
        selected = options("cancel", "--database-port", "8471", "--signon-port", "8476")
        binary, payload, sensitive = live.request(selected, ENVIRONMENT)
        self.assertEqual(binary, Path(sys.executable).resolve())
        self.assertEqual(set(sensitive), set(ENVIRONMENT.values()))
        document = json.loads(payload)
        self.assertEqual(document["config"]["ports"], {"signon": 8476, "database": 8471})
        self.assertEqual(document["factor"], list(map(ord, ENVIRONMENT["AUDIT_FACTOR"])))
        self.assertEqual(document["control_factor"], list(map(ord, ENVIRONMENT["AUDIT_CONTROL_FACTOR"])))
        _, ordinary, accessed = live.request(options("lob"), ENVIRONMENT)
        self.assertNotIn("control_factor", json.loads(ordinary))
        self.assertNotIn(ENVIRONMENT["AUDIT_CONTROL_FACTOR"], accessed)

    def test_invalid_configuration_is_rejected_before_an_executor_is_called(self):
        def no_execute(*args):
            self.fail("invalid configuration reached the executor")

        for arguments in (
            ("--repeat", "0"), ("--repeat", "9"), ("--deadline-ms", "0"),
            ("--deadline-ms", "300001"), ("--operation-timeout-ms", "30001"),
            ("--database-port", "65536"), ("--env-prefix", "BAD-PREFIX"),
            ("--security", "tls"),
        ):
            with self.subTest(arguments=arguments), self.assertRaisesRegex(
                ConfigurationError, "^invalid_configuration$"
            ):
                live.run(options("cancel", *arguments), ENVIRONMENT, no_execute)
        malformed = {**ENVIRONMENT, "AUDIT_CONTROL_FACTOR": 1}
        with self.assertRaises(ConfigurationError):
            live.run(options("cancel"), malformed, no_execute)

    def test_binary_magic_rejects_a_different_os_without_a_relay(self):
        with tempfile.TemporaryDirectory() as directory:
            binary = Path(directory) / "foreign-probe"
            binary.write_bytes(b"\x7fELF" if os.name == "nt" else b"MZ00")
            selected = options("read_only", "--binary", str(binary))
            with self.assertRaisesRegex(ConfigurationError, "^invalid_configuration$"):
                live.request(selected, ENVIRONMENT)

    def test_success_repeats_a_fresh_child_and_clears_the_mutable_payload(self):
        calls = []

        def execute(argv, payload, deadline):
            self.assertEqual(argv, [str(Path(sys.executable).resolve())])
            self.assertEqual(deadline, 9000)
            self.assertEqual(json.loads(payload)["scenario"], "read_only")
            calls.append(payload)
            return process(read_only())

        report = live.run(options("read_only", "--repeat", "2", "--deadline-ms", "9000"), ENVIRONMENT, execute)
        self.assertTrue(report["ok"])
        self.assertEqual(report["kind"], "native_database_verification")
        self.assertEqual(report["completed_runs"], 2)
        self.assertEqual(len(calls), 2)
        self.assertTrue(all(all(byte == 0 for byte in payload) for payload in calls))
        for secret in ENVIRONMENT.values():
            self.assertNotIn(secret, json.dumps(report))

    def test_unknown_transaction_stops_fresh_attempts_and_keeps_only_its_receipt(self):
        for delivery, error in (("possibly_sent", "unexpected_eof"), ("reply_received", "unclassified_sql")):
            with self.subTest(delivery=delivery):
                calls = []
                failure = uncertain()
                failure["failure"].update(delivery=delivery, error=error)

                def execute(*arguments):
                    calls.append(arguments)
                    return process(failure)

                report = live.run(options("transaction", "--repeat", "8"), ENVIRONMENT, execute)
                self.assertFalse(report["ok"])
                self.assertEqual(len(calls), 1)
                self.assertEqual(report["completed_runs"], 1)
                self.assertEqual(report["runs"][0]["status"], "probe_failed")
                self.assertEqual(report["runs"][0]["receipt"], failure)

    def test_timeout_stops_without_publishing_unverified_bytes(self):
        def execute(*arguments):
            return process(read_only(), "deadline")

        report = live.run(options(), ENVIRONMENT, execute)
        self.assertEqual(report["completed_runs"], 1)
        row, = report["runs"]
        self.assertEqual(row["status"], "deadline")
        self.assertEqual(row["outcome"], "unknown")
        self.assertIsNone(row["receipt"])

    def test_stderr_and_close_receipt_shapes_are_checked_before_publication(self):
        def leaked(*arguments):
            result = process(read_only())
            result["stderr"].extend(ENVIRONMENT["AUDIT_PASSWORD"].encode())
            return result

        report = live.run(options(), ENVIRONMENT, leaked)
        row, = report["runs"]
        self.assertEqual(row["status"], "secret_output")
        self.assertIsNone(row["receipt"])
        self.assertNotIn(ENVIRONMENT["AUDIT_PASSWORD"], json.dumps(report))

        bad = uncertain()
        bad["transaction"]["absence_confirmed"] = True
        with self.assertRaises(InvalidReceipt):
            decode(json.dumps(bad).encode(), "transaction")
        with self.assertRaises(InvalidReceipt):
            decode(br'{"\u0076ersion":1,' + json.dumps(read_only()).encode()[1:], "read_only")
        with self.assertRaises(InvalidReceipt):
            decode(json.dumps({**read_only(), "extra": "untrusted"}).encode(), "read_only")

    def test_invalid_cli_prints_only_the_closed_error(self):
        result = subprocess.run(
            [sys.executable, "-I", str(SCRIPTS / "hostserver-database-live.py"),
             "--unknown", ENVIRONMENT["AUDIT_PASSWORD"]],
            capture_output=True, timeout=5,
        )
        self.assertEqual(result.returncode, 2)
        self.assertEqual(json.loads(result.stdout), {"version": 1, "error": "invalid_arguments"})
        self.assertEqual(result.stderr, b"")

    def test_producer_vocabulary_and_pipe_capacity_match_consumer(self):
        hostserver = SCRIPTS.parent / "crates" / "hostserver"
        examples = hostserver / "examples"
        support = (examples / "support" / "mod.rs").read_text(encoding="utf-8")
        probe = (examples / "hostserver_database_probe.rs").read_text(encoding="utf-8")
        errors = (hostserver / "src" / "database" / "error.rs").read_text(encoding="utf-8")

        def match_outputs(source, name):
            signature = source.split(f"fn {name}(", 1)[1]
            return frozenset(re.findall(r'=> "([a-z_]+)"', signature.split("\n    }", 1)[0]))

        for name, expected in (("phase_name", common.PHASES), ("error_kind", common.CLIENT_ERRORS),
                               ("delivery_name", common.DELIVERIES)):
            self.assertEqual(match_outputs(support, name), expected)
        self.assertEqual(match_outputs(probe, "name"), set(database.SCENARIOS))
        self.assertEqual(
            match_outputs(errors, "code") | match_outputs(probe, "database_failure") | {"fixture_mismatch"},
            database.SQL_ERRORS,
        )
        for name in ("INPUT_LIMIT", "OUTPUT_LIMIT"):
            literal, = re.findall(rf"const {name}: usize = ([0-9_]+);", support)
            self.assertEqual(int(literal), getattr(common, name))

    def test_transaction_evidence_agrees_with_completed_operations(self):
        for count in range(15):
            document = uncertain()
            document["sql_operations"] = count
            details = document["transaction"]
            for key, threshold in zip(database.TRANSACTION_STEPS, (1, 4, 8, 11, 13, 14)):
                details[key] = count >= threshold
            details["remote_unknown"] = count < 14
            details["rows_after_rollback"] = 1 if count >= 9 else None
            with self.subTest(count=count):
                self.assertEqual(decode(json.dumps(document).encode(), "transaction"), document)
                for step in database.TRANSACTION_STEPS:
                    details[step] = not details[step]
                    if (step, count) in (("creation_confirmed", 0), ("drop_acknowledged", 12)):
                        self.assertEqual(decode(json.dumps(document).encode(), "transaction"), document)
                    else:
                        with self.assertRaises(InvalidReceipt):
                            decode(json.dumps(document).encode(), "transaction")
                    details[step] = not details[step]
                for remaining in (None, 0, 1, 2, 3, True, "1"):
                    details["rows_after_rollback"] = remaining
                    if (remaining is None and count < 9) or (
                        type(remaining) is int and 1 <= remaining <= 2 and count >= 9
                    ):
                        self.assertEqual(decode(json.dumps(document).encode(), "transaction"), document)
                    else:
                        with self.assertRaises(InvalidReceipt):
                            decode(json.dumps(document).encode(), "transaction")

    def test_malformed_receipt_and_exit_mismatch_are_never_published(self):
        valid = json.dumps(read_only()).encode()
        exact = valid.ljust(common.OUTPUT_LIMIT)
        self.assertEqual(decode(exact, "read_only"), read_only())
        with self.assertRaises(InvalidReceipt):
            decode(exact + b" ", "read_only")

        for output, exit_code, status in (
            (valid, 1, "exit_mismatch"),
            (valid.replace(b': 3', b': -1'), 0, "invalid_receipt"),
            (valid.replace(b': 3', b': true'), 0, "invalid_receipt"),
            (b'\xff' + ENVIRONMENT["AUDIT_PASSWORD"].encode(), 0, "secret_output"),
        ):
            def execute(*args):
                result = process(read_only())
                result.update(stdout=bytearray(output), exit_code=exit_code)
                return result

            with self.subTest(status=status, exit_code=exit_code):
                row, = live.run(options(), ENVIRONMENT, execute)["runs"]
                self.assertEqual(row["status"], status)
                self.assertIsNone(row["receipt"])


    def test_workflow_and_plan_receipt_contract_rejects_malformed_shapes(self):
        wf_ok = {
            "version": 1, "scenario": "workflow", "ok": True, "failure": None, "sql_operations": 4,
            "workflow": {
                "parsed_rows": 2, "committed_rows": 2, "uncertain_from": None, "uncertain_to": None,
                "batch_completed": 2, "statement_closed": True, "table_dropped": True,
            },
        }
        self.assertEqual(decode(json.dumps(wf_ok).encode(), "workflow"), wf_ok)
        # Reversed uncertain range, half-None uncertain range, ok=True with table_dropped=False
        for bad_wf in (
            {**wf_ok, "ok": False, "failure": {"error": "sql_rejected", "phase": "database_exchange"},
             "workflow": {**wf_ok["workflow"], "uncertain_from": 2, "uncertain_to": 1}},
            {**wf_ok, "ok": False, "failure": {"error": "sql_rejected", "phase": "database_exchange"},
             "workflow": {**wf_ok["workflow"], "uncertain_from": 1, "uncertain_to": None}},
            {**wf_ok, "workflow": {**wf_ok["workflow"], "table_dropped": False}},
        ):
            with self.assertRaises(database.InvalidReceipt):
                decode(json.dumps(bad_wf).encode(), "workflow")

        plan_unauth = {
            "version": 1, "scenario": "plan", "ok": True, "failure": None, "sql_operations": 1,
            "plan": {
                "availability": "unavailable", "summary_count": 0, "detail_node_count": 0,
                "record_count": 0, "statement_closed": False, "table_dropped": False,
            },
        }
        self.assertEqual(decode(json.dumps(plan_unauth).encode(), "plan"), plan_unauth)
        for bad_plan in (
            {**plan_unauth, "plan": {**plan_unauth["plan"], "summary_count": 1}},
            {**plan_unauth, "sql_operations": 3, "plan": {**plan_unauth["plan"], "availability": "available", "table_dropped": False}},
            {**plan_unauth, "plan": {**plan_unauth["plan"], "availability": "failed"}},
        ):
            with self.assertRaises(database.InvalidReceipt):
                decode(json.dumps(bad_plan).encode(), "plan")


if __name__ == "__main__":
    unittest.main()
