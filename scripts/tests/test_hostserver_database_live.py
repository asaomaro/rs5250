#!/usr/bin/env python3
"""Exercise the SQL harness boundary without an external host."""

import importlib.util
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))
from hostserver_database_contract import InvalidReceipt, decode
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
        calls = []

        def execute(*arguments):
            calls.append(arguments)
            return process(uncertain())

        report = live.run(options("transaction", "--repeat", "8"), ENVIRONMENT, execute)
        self.assertFalse(report["ok"])
        self.assertEqual(len(calls), 1)
        self.assertEqual(report["completed_runs"], 1)
        self.assertEqual(report["runs"][0]["status"], "probe_failed")
        self.assertTrue(report["runs"][0]["receipt"]["transaction"]["remote_unknown"])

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
            decode(b'{"version":1,"version":1}', "read_only")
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


if __name__ == "__main__":
    unittest.main()
