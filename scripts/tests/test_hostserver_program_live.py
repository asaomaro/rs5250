#!/usr/bin/env python3
"""Synthetic-only native harness contracts; run with native Python on Linux and Windows."""
import copy
import importlib.util
import json
import os
import re
from pathlib import Path
import signal
import subprocess
import sys
import tempfile
import time
import unittest
from unittest import mock

HERE = Path(__file__).resolve().parent
SCRIPTS = HERE.parent
sys.path.insert(0, str(SCRIPTS))
sys.path.insert(0, str(HERE))
from hostserver_program import contract
from hostserver_program.process import execute, OUTPUT_LIMIT, STDERR_LIMIT
import hostserver_program_fixtures as fixtures
spec = importlib.util.spec_from_file_location("hostserver_program_live", SCRIPTS / "hostserver-program-live.py")
live = importlib.util.module_from_spec(spec)
spec.loader.exec_module(live)
ENV = {"VERIFY_HOST": "127.0.0.1", "VERIFY_USER": "TESTUSER", "VERIFY_PASSWORD": "VERIFY_SECRET_CANARY"}


def options(*args):
    return live.parser().parse_args(["--binary", sys.executable, "--scenario", "queue", "--security", "plaintext", *args])


def payload(scenario="queue"):
    value = {"scenario": scenario, "password": live._units(ENV["VERIFY_PASSWORD"])}
    return bytearray(json.dumps(value).encode())


def child(mode, scenario="queue", extra=(), timeout=3000):
    return execute([sys.executable, "-I", str(HERE / "hostserver_program_fixtures.py"), mode, *map(str, extra)],
                   payload(scenario), timeout)


def raw_receipt(value, code=None):
    return {"reason": None, "exit_code": int(not value["ok"]) if code is None else code,
            "child_stopped": True, "stdout": json.dumps(value, separators=(",", ":")).encode(), "stderr": b""}


def running(pid):
    """Only observe a freshly recorded synthetic child, with no external process-name search."""
    if os.name == "nt":
        import ctypes
        from ctypes import wintypes
        kernel = ctypes.WinDLL("kernel32", use_last_error=True)
        kernel.OpenProcess.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.DWORD]
        kernel.OpenProcess.restype = wintypes.HANDLE
        kernel.WaitForSingleObject.argtypes = [wintypes.HANDLE, wintypes.DWORD]
        kernel.WaitForSingleObject.restype = wintypes.DWORD
        kernel.CloseHandle.argtypes = [wintypes.HANDLE]
        kernel.CloseHandle.restype = wintypes.BOOL
        handle = kernel.OpenProcess(0x00100000, False, pid)
        if not handle:
            return False
        try:
            return kernel.WaitForSingleObject(handle, 0) == 258
        finally:
            kernel.CloseHandle(handle)
    try:
        # A killed adopted descendant can remain a zombie until its OS parent reaps it; it is not running.
        text = Path(f"/proc/{pid}/stat").read_text()
        return text.rsplit(") ", 1)[1].split()[0] != "Z"
    except FileNotFoundError:
        return False


def cleanup_known(pid):
    """A failing mutation must not leave the synthetic descendant behind."""
    if not running(pid):
        return
    if os.name == "nt":
        import ctypes
        from ctypes import wintypes
        kernel = ctypes.WinDLL("kernel32", use_last_error=True)
        kernel.OpenProcess.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.DWORD]
        kernel.OpenProcess.restype = wintypes.HANDLE
        kernel.TerminateProcess.argtypes = [wintypes.HANDLE, wintypes.UINT]
        kernel.TerminateProcess.restype = wintypes.BOOL
        kernel.CloseHandle.argtypes = [wintypes.HANDLE]
        kernel.CloseHandle.restype = wintypes.BOOL
        handle = kernel.OpenProcess(1, False, pid)
        if handle:
            kernel.TerminateProcess(handle, 1)
            kernel.CloseHandle(handle)
    else:
        os.kill(pid, signal.SIGKILL)


class ContractTests(unittest.TestCase):
    def test_both_complete_success_receipts_keep_signed_errno_and_nonzero_absence_rc(self):
        for value in (fixtures.readonly(), fixtures.queue()):
            self.assertEqual(contract.decode(json.dumps(value).encode(), value["scenario"]), value)
        self.assertEqual(fixtures.readonly()["steps"][4]["errno"], -(1 << 31))
        self.assertEqual(fixtures.queue()["steps"][1]["wire_return_code"], 1024)

    def test_legitimate_failed_main_cleanup_close_creation_and_bootstrap_states_remain_distinct(self):
        cases = [fixtures.failed_queue(kind) for kind in
                 ("main", "close", "absence", "delete", "cleanup_job", "preexisting", "uncertain", "post_job", "admission", "fatal")]
        cases.append(fixtures.initial_queue())
        value = fixtures.readonly()
        value.update(ok=False, steps=[], failure=fixtures.client_error("attributes"),
                     close={"attempted": False, "ok": False, "failure": None})
        value["comparisons"] = {"job_equal": False, "getters_equal": False}
        cases.append(value)
        for value in cases:
            with self.subTest(state=value.get("cleanup", {}).get("reason", value["scenario"])):
                self.assertEqual(contract.decode(json.dumps(value).encode(), value["scenario"]), value)

    def test_unknown_missing_keys_types_ranges_cycles_order_and_false_cleanup_claims_are_rejected(self):
        mutations = [
            lambda v: v.update(version=True),
            lambda v: v.update(extra="SYNTHETIC_RAW"),
            lambda v: v.pop("failure"),
            lambda v: v.update(steps={}),
            lambda v: v["steps"][0].update(wire_return_code=True),
            lambda v: v["steps"][0].update(wire_return_code=False),
            lambda v: v["steps"][0].update(api_provided=1 << 32),
            lambda v: v["steps"][0].update(errno=False),
            lambda v: v["steps"][0].update(api_available=1 << 32),
            lambda v: v["steps"][0].update(api_available=24),
            lambda v: v["steps"][5].update(partial=True),
            lambda v: v["steps"][5].update(empty=True),
            lambda v: v["steps"][0].update(errno=-(1 << 31) - 1),
            lambda v: v["steps"][0].update(disposition="arbitrary"),
            lambda v: v["steps"][0].update(typed="arbitrary"),
            lambda v: v["steps"][0].update(cycle=False),
            lambda v: v["steps"][4].update(cycle=3),
            lambda v: v["steps"][4].update(cycle=1),
            lambda v: v["steps"][0].update(step="send"),
            lambda v: v["steps"].append(copy.deepcopy(v["steps"][-1])),
            lambda v: v["steps"][5].update(key_usable={"raw": "SYNTHETIC_RAW"}),
            lambda v: v["steps"][10].update(key_usable=True),
            lambda v: v["steps"][28].update(elapsed_ms=1),
            lambda v: v["cleanup"].update(reason="not_created"),
            lambda v: v["cleanup"].update(attempted=False),
            lambda v: v["ownership"].update(remote_unknown=True),
            lambda v: v["close"].update(ok=False),
            lambda v: v["close"].update(extra=1),
        ]
        for index, mutate in enumerate(mutations):
            value = fixtures.queue()
            mutate(value)
            with self.subTest(case=index), self.assertRaises(contract.InvalidReceipt):
                contract.decode(json.dumps(value).encode(), "queue")
        for field, bad in (("phase", "resolve"), ("error", "SYNTHETIC_SECRET"), ("closed", False), ("host_return_code", -1)):
            value = fixtures.initial_queue()
            value["failure"][field] = bad
            with self.assertRaises(contract.InvalidReceipt):
                contract.decode(json.dumps(value).encode(), "queue")

    def test_duplicate_escaped_members_float_nonfinite_signed_zero_trailing_and_partial_json_are_rejected(self):
        text = json.dumps(fixtures.queue(), separators=(",", ":"))
        for raw in [
            text.replace('"version":1', '"version":1,"ver\\u0073ion":1', 1),
            text.replace('"version":1', '"version":1.0', 1),
            text.replace('"version":1', '"version":NaN', 1),
            text.replace('"wire_return_code":0', '"wire_return_code":-0', 1),
            text + " {}", text[:-1], "[]", "null", "1", "\"TEXT\"", "{}",
        ]:
            with self.assertRaises(contract.InvalidReceipt):
                contract.decode(raw.encode(), "queue")

    def test_all_actual_client_phases_and_program_error_codes_are_closed_without_guessed_aliases(self):
        for phase in ("prepare", "dns", "mapper", "tcp", "tls", "attributes", "seed", "authenticate", "exchange",
                      "database_open", "database_attributes", "database_exchange",
                      "command_attributes", "command", "program", "definition", "queue", "pcml", "close"):
            value = fixtures.initial_queue()
            value["failure"]["phase"] = phase
            contract.validate(value, "queue")
        value = fixtures.readonly()
        value.update(ok=False, steps=[fixtures.row("job_before")])
        value["comparisons"] = {"job_equal": False, "getters_equal": False}
        value["steps"][0].update(ok=False, wire_return_code=None, typed="input_rejected", delivery="not_sent")
        for error in contract.PROGRAM_ERRORS:
            value["steps"][0]["failure"] = {"error": error}
            contract.validate(value, "read_only")

    def test_expected_host_refusal_is_only_a_sent_cached_readonly_control(self):
        value = fixtures.readonly()
        contract.validate(value, "read_only")
        for field, replacement in (("wire_return_code", 0), ("wire_return_code", None),
                                   ("typed", "ok"), ("cached", False), ("ok", False),
                                   ("delivery", "not_sent"), ("disposition", "closed")):
            changed = fixtures.readonly()
            changed["steps"][9][field] = replacement
            with self.subTest(field=field, replacement=replacement):
                with self.assertRaises(contract.InvalidReceipt):
                    contract.validate(changed, "read_only")
        for scenario, index in (("read_only", 1), ("queue", 2)):
            changed = fixtures.readonly() if scenario == "read_only" else fixtures.queue()
            changed["steps"][index].update(typed="expected_host_refusal", wire_return_code=1024, cached=True)
            with self.assertRaises(contract.InvalidReceipt):
                contract.validate(changed, scenario)

        # These failing prefixes would otherwise be valid: isolate the token's scope
        # from successful-step RC rules and the queue's independent cached=false rule.
        changed = fixtures.readonly()
        changed.update(ok=False, steps=changed["steps"][:2])
        changed["steps"][1].update(ok=False, typed="expected_host_refusal", wire_return_code=1024)
        with self.assertRaises(contract.InvalidReceipt):
            contract.validate(changed, "read_only")
        changed = fixtures.failed_queue("main")
        changed["steps"][4]["typed"] = "expected_host_refusal"
        with self.assertRaises(contract.InvalidReceipt):
            contract.validate(changed, "queue")

    def test_failure_and_readonly_vocabulary_matches_its_native_owner(self):
        # Rust and Python cannot share a typed enum here. Detect drift in the fixed declarative mapping,
        # rather than guessing extra aliases or accepting arbitrary future strings (paired-artifact-sync).
        root = SCRIPTS.parent
        support = (root / "crates/hostserver/examples/support/mod.rs").read_text(encoding="utf-8")
        def labels(start, end):
            block = support.split(start, 1)[1].split(end, 1)[0]
            return set(re.findall(r'=> "([a-z_]+)"', block))
        self.assertEqual(contract.PHASES, labels("fn phase_name(", "/// A complete reply"))
        self.assertEqual(contract.CLIENT_ERRORS, labels("fn error_kind(", "/// Phase names"))
        self.assertEqual(contract.DELIVERIES, labels("fn delivery_name(", "/// Numeric host"))
        errors = (root / "crates/hostserver/src/program/error.rs").read_text(encoding="utf-8")
        self.assertEqual(contract.PROGRAM_ERRORS, set(re.findall(r'=> "([a-z_]+)"', errors)))
        source = (root / "crates/hostserver/examples/hostserver_program_probe/scenario.rs").read_text(encoding="utf-8")
        block = source.split("const STEPS:", 1)[1].split("const GETTERS:", 1)[0]
        self.assertEqual(contract.READ_STEPS, tuple(re.findall(r'"([a-z_]+)"', block)))


class ListReceiptTests(unittest.TestCase):
    @staticmethod
    def success():
        return {
            "version": 1, "scenario": "lists", "ok": True, "close": True, "failure": None,
            "steps": [
                {"step": label, "ok": True, "entries": count,
                 "cleanup": "acknowledged", "completion": "max_entries" if label == "pages" else "complete",
                 "ready": True, "failure": None}
                for label, count in (("object", 1), ("pages", 2), ("profile", 1),
                                     ("current_job", 1), ("empty", 0))
            ],
        }

    def test_only_complete_ordered_redacted_list_receipts_can_claim_success(self):
        value = self.success()
        self.assertEqual(live.checked_run(raw_receipt(value), "lists", set())["status"], "verified")
        malformed_steps = (
            None, "x", 5, [{"step": "object"}], [True], [None],
            [list(value["steps"][0])], value["steps"][:-1], value["steps"][::-1],
        )
        for steps in malformed_steps:
            candidate = {**value, "steps": steps}
            self.assertEqual(live.checked_run(raw_receipt(candidate), "lists", set())["status"], "invalid_receipt")
        for changed in (
            {"entries": True}, {"entries": 2}, {"cleanup": "unknown"}, {"ready": False},
            {"completion": "max_entries"}, {"raw": "CANARY"}, {"failure": {"secret": "CANARY"}},
        ):
            candidate = copy.deepcopy(value)
            candidate["steps"][0].update(changed)
            self.assertEqual(live.checked_run(raw_receipt(candidate), "lists", set())["status"], "invalid_receipt")

    def test_list_api_refusal_does_not_retry_or_publish_unsigned_cleanup_as_ack(self):
        candidate = self.success()
        candidate.update(ok=False, close=None)
        candidate["steps"] = [
            {"step": "object", "ok": False, "entries": 0, "cleanup": "unknown",
             "completion": "failed", "ready": False,
             "failure": {"kind": "api_refused", "delivery": "reply_received", "wire_return_code": 0}},
        ]
        selected = options("--scenario", "lists", "--repeat", "3")
        calls = []
        def fake(argv, data, timeout):
            request = json.loads(data)
            self.assertEqual(request["scenario"], "lists")
            self.assertNotIn(ENV["VERIFY_PASSWORD"], " ".join(argv))
            calls.append(data)
            return raw_receipt(candidate)
        report = live.run(selected, ENV, fake)
        self.assertFalse(report["ok"])
        self.assertEqual(len(calls), 1)
        self.assertTrue(calls[0] and all(byte == 0 for byte in calls[0]))
        self.assertEqual(report["runs"][0]["status"], "probe_failed")
        self.assertEqual(report["runs"][0]["receipt"]["steps"][0]["cleanup"], "unknown")


class SpoolReceiptTests(unittest.TestCase):
    stages = (
        "command_open", "own_list", "command_closed", "print_open", "scs_attributes",
        "no_waiting_message", "eof", "spool_closed", "scs_decoded", "print_closed",
    )

    def test_only_ordered_complete_private_spool_receipts_claim_success(self):
        ok = {"version": 1, "scenario": "spool", "ok": True, "body_size": "up_to_4_kib",
              "steps": list(self.stages), "failure": None}
        self.assertEqual(live.checked_run(raw_receipt(ok), "spool", set())["status"], "verified")
        for changed in (
            {"steps": None}, {"steps": list(reversed(self.stages))},
            {"steps": [*self.stages, "other"]}, {"steps": list(self.stages[:-1])},
            {"body_size": "empty"}, {"body_size": 32}, {"raw_data": "SPOOL_CANARY"},
            {"failure": {"raw": "SPOOL_CANARY"}},
        ):
            invalid = {**ok, **changed}
            report = live.checked_run(raw_receipt(invalid), "spool", {b"SPOOL_CANARY"})
            self.assertIn(report["status"], ("invalid_receipt", "secret_output"))
            self.assertIsNone(report["receipt"])

    def test_waiting_message_or_unconfirmed_close_stops_fresh_workers(self):
        for position, reason, size in (
            (5, "waiting_message", None), (7, "unconfirmed_spool_close", "up_to_4_kib"),
        ):
            receipt = {"version": 1, "scenario": "spool", "ok": False, "body_size": size,
                       "steps": list(self.stages[:position]),
                       "failure": {"step": self.stages[position], "kind": reason,
                                   "delivery": None, "return_code": None}}
            selected = options("--scenario", "spool", "--repeat", "3", "--print-port", "8474")
            calls = []

            def fake(argv, data, timeout):
                request = json.loads(data)
                self.assertEqual(request["config"]["ports"], {"print": 8474})
                self.assertEqual(request["scenario"], "spool")
                self.assertNotIn(ENV["VERIFY_PASSWORD"], " ".join(argv))
                calls.append(data)
                return raw_receipt(receipt)

            report = live.run(selected, ENV, fake)
            self.assertFalse(report["ok"])
            self.assertEqual(report["completed_runs"], 1)
            self.assertEqual(len(calls), 1)
            self.assertTrue(calls[0] and all(byte == 0 for byte in calls[0]))
            self.assertEqual(report["runs"][0]["status"], "probe_failed")
            self.assertEqual(report["runs"][0]["receipt"], receipt)
            for changed in ({"step": ("spool_closed" if position == 5 else "eof")},
                            {"return_code": 14}, {"kind": "USERCANARY"}):
                invalid = {**receipt, "failure": {**receipt["failure"], **changed}}
                self.assertEqual(live.checked_run(raw_receipt(invalid), "spool", set())["status"],
                                 "invalid_receipt")


class AdmissionTests(unittest.TestCase):
    def test_explicit_env_provider_is_native_bounded_and_never_copies_secrets_to_argv(self):
        environment = {**ENV, "VERIFY_FACTOR": "FACTOR_CANARY"}
        selected = options("--repeat", "3", "--signon-port", "1234", "--command-port", "2345")
        binary, data, sensitive = live.request(selected, environment)
        value = json.loads(data)
        self.assertEqual(binary, Path(sys.executable).resolve())
        self.assertEqual(value["user"], [84, 69, 83, 84, 85, 83, 69, 82])
        self.assertEqual(value["config"]["host"], [49, 50, 55, 46, 48, 46, 48, 46, 49])
        self.assertEqual(value["config"]["ports"], {"signon": 1234, "command": 2345})
        self.assertEqual(len(sensitive), 4)
        self.assertLessEqual(len(data), live.INPUT_LIMIT)

    def test_missing_overlong_surrogate_and_wrong_env_values_or_options_fail_before_executor(self):
        for change in [
            {"VERIFY_USER": ""}, {"VERIFY_USER": "X" * 11}, {"VERIFY_PASSWORD": "X" * 129},
            {"VERIFY_HOST": "X" * 254}, {"VERIFY_FACTOR": ""}, {"VERIFY_FACTOR": "X" * 4097},
            {"VERIFY_PASSWORD": "\ud800"}, {"VERIFY_HOST": True},
        ]:
            with self.subTest(change=list(change)), self.assertRaises(live.ConfigurationError):
                live.request(options(), {**ENV, **change})
        for name in ENV:
            environment = ENV.copy()
            del environment[name]
            with self.assertRaises(live.ConfigurationError):
                live.request(options(), environment)
        for args in [("--repeat", "1"), ("--repeat", "9"), ("--deadline-ms", "0"),
                     ("--operation-timeout-ms", "30001"), ("--bootstrap-timeout-ms", "0"),
                     ("--signon-port", "0"), ("--command-port", "65536"), ("--env-prefix", "bad-value")]:
            with self.assertRaises(live.ConfigurationError):
                live.request(options(*args), ENV)

    def test_explicit_tls_ca_bounds_and_native_os_binary_are_admitted_without_discovery_or_fallback(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "synthetic.der"
            path.write_bytes(b"DER")
            selected = options()
            selected.security = "tls"
            with self.assertRaises(live.ConfigurationError):
                live.request(selected, ENV)
            selected.ca_der = [path]
            self.assertEqual(json.loads(live.request(selected, ENV)[1])["config"]["ca"], [[68, 69, 82]])
            selected.security = "plaintext"
            with self.assertRaises(live.ConfigurationError):
                live.request(selected, ENV)
            selected.security = "tls"
            path.write_bytes(b"D" * 65537)
            with self.assertRaises(live.ConfigurationError):
                live.request(selected, ENV)
            selected = options()
            path.write_bytes(b"MZxx" if os.name != "nt" else b"\x7fELF")
            selected.binary = path
            with self.assertRaises(live.ConfigurationError):
                live.request(selected, ENV)

    def test_any_failed_run_stops_later_fresh_repetitions_and_overwrites_only_the_mutable_stdin_copy(self):
        calls = []
        def fake(argv, data, timeout):
            self.assertNotIn(ENV["VERIFY_PASSWORD"], " ".join(argv))
            calls.append(data)
            return raw_receipt(fixtures.failed_queue("main"))
        report = live.run(options("--repeat", "3"), ENV, fake)
        self.assertEqual(len(calls), 1)
        self.assertEqual(report["completed_runs"], 1)
        self.assertFalse(report["ok"])
        self.assertEqual(report["runs"][0]["status"], "probe_failed")
        self.assertTrue(report["runs"][0]["receipt"]["cleanup"]["ok"])
        self.assertTrue(calls[0] and all(byte == 0 for byte in calls[0]))

    def test_two_successful_repetitions_invoke_fresh_real_synthetic_processes(self):
        calls = []
        def real(argv, data, timeout):
            calls.append(1)
            return execute([sys.executable, "-I", str(HERE / "hostserver_program_fixtures.py"), "success"], data, timeout)
        report = live.run(options(), ENV, real)
        self.assertEqual(len(calls), 2)
        self.assertTrue(report["ok"])
        self.assertEqual([row["status"] for row in report["runs"]], ["verified", "verified"])


class ProcessTests(unittest.TestCase):
    def test_native_child_eof_and_minimal_environment_path_are_real_bounded_process_behaviors(self):
        with mock.patch.dict(os.environ, {"VERIFY_PASSWORD": "ENV_ONLY_CANARY", "HTTP_PROXY": "http://sentinel", "NODE_OPTIONS": "--bad"}):
            for scenario in ("read_only", "queue"):
                raw = child("environment", scenario)
                self.assertIsNone(raw["reason"])
                self.assertTrue(raw["child_stopped"])
                checked = live.checked_run(raw, scenario, live.needles(ENV.values()))
                self.assertTrue(checked["ok"])

    def test_bad_full_json_exit_and_stderr_are_not_published_as_receipts(self):
        for mode, expected in (("stderr", "unexpected_stderr"), ("stdout_secret", "secret_output"),
                               ("stderr_secret", "secret_output"), ("reject", "probe_rejected"), ("files", "files_written")):
            raw = child(mode)
            result = live.checked_run(raw, "queue", live.needles(ENV.values()))
            self.assertFalse(result["ok"])
            self.assertEqual(result["status"], expected)
            self.assertIsNone(result["receipt"])
            self.assertNotIn(ENV["VERIFY_PASSWORD"], json.dumps(result))
        raw = child("exit_mismatch")
        self.assertEqual(live.checked_run(raw, "queue", set())["status"], "exit_mismatch")
        raw["exit_code"] = 42
        self.assertEqual(live.checked_run(raw, "queue", set())["status"], "process_exit")
        for mode in ("duplicate", "trailing", "incomplete"):
            raw = raw_receipt(fixtures.queue())
            if mode == "duplicate":
                raw["stdout"] = raw["stdout"].replace(b'"version":1', b'"version":1,"version":1', 1)
            elif mode == "trailing":
                raw["stdout"] += b" {}"
            else:
                raw["stdout"] = raw["stdout"][:-1]
            self.assertEqual(live.checked_run(raw, "queue", set())["status"], "invalid_receipt")

    def test_known_public_metadata_that_coincides_with_a_secret_is_not_a_freeform_leak(self):
        raw = raw_receipt(fixtures.queue())
        self.assertTrue(live.checked_run(raw, "queue", live.needles(["matched", "ready", "1000"]))["ok"])
        raw["stderr"] = b"matched"
        self.assertEqual(live.checked_run(raw, "queue", live.needles(["matched"]))["status"], "secret_output")
        secret = "SYNTHÉTIC_😀"
        encoded = secret.encode("utf-16-le")
        units = [int.from_bytes(encoded[index:index + 2], "little") for index in range(0, len(encoded), 2)]
        forms = [secret.encode("utf-8"), encoded, secret.encode("utf-16-be"),
                 json.dumps(secret, ensure_ascii=True).encode("ascii"),
                 json.dumps(units, separators=(",", ":")).encode("ascii"), json.dumps(units).encode("ascii")]
        for form in forms:
            raw = raw_receipt(fixtures.queue())
            raw["stderr"] = form
            self.assertEqual(live.checked_run(raw, "queue", live.needles([secret]))["status"], "secret_output")
            raw["stderr"], raw["stdout"] = b"", form
            self.assertEqual(live.checked_run(raw, "queue", live.needles([secret]))["status"], "secret_output")

    def test_cli_argument_errors_do_not_echo_an_unknown_argument_or_create_a_probe(self):
        run = subprocess.run([sys.executable, "-I", str(SCRIPTS / "hostserver-program-live.py"),
                              "--binary", sys.executable, "--scenario", "queue", "--security", "plaintext",
                              "--SYNTHETIC_ARGUMENT_CANARY"], capture_output=True, timeout=5)
        self.assertEqual(run.returncode, 2)
        self.assertEqual(json.loads(run.stdout), {"version": 1, "error": "invalid_arguments"})
        self.assertEqual(run.stderr, b"")
        self.assertNotIn(b"SYNTHETIC_ARGUMENT_CANARY", run.stdout)

    def test_stdout_and_stderr_caps_kill_without_retaining_unbounded_buffers(self):
        for mode in ("flood", "flood_stderr"):
            began = time.monotonic()
            raw = child(mode)
            self.assertEqual(raw["reason"], "output_limit")
            self.assertTrue(raw["child_stopped"])
            self.assertLessEqual(len(raw["stdout"]), 65_537)
            self.assertLessEqual(len(raw["stderr"]), 4097)
            self.assertLess(time.monotonic() - began, 6)

    def test_unconsumed_stdin_has_a_real_deadline_and_writer_thread_finishes_after_kill(self):
        began = time.monotonic()
        raw = execute([sys.executable, "-I", str(HERE / "hostserver_program_fixtures.py"), "ignore_stdin"],
                      bytearray(b"x" * 1_048_576), 150)
        self.assertEqual(raw["reason"], "deadline")
        self.assertTrue(raw["child_stopped"])
        self.assertLess(time.monotonic() - began, 6)

    def test_timeout_and_normal_parent_exit_both_terminate_owned_descendant_pipe_holders(self):
        for mode in ("descendant_timeout", "descendant_exit"):
            with tempfile.TemporaryDirectory() as directory:
                observer = Path(directory) / "pid"
                raw = child(mode, extra=(observer,), timeout=1000 if mode == "descendant_timeout" else 3000)
                self.assertTrue(observer.is_file(), "synthetic child reached its descendant creation point")
                pid = int(observer.read_text(encoding="ascii"))
                try:
                    deadline = time.monotonic() + 3
                    while running(pid) and time.monotonic() < deadline:
                        time.sleep(.01)
                    self.assertFalse(running(pid), "owned synthetic descendant still running")
                    self.assertTrue(raw["child_stopped"])
                    self.assertEqual(raw["reason"], "deadline" if mode == "descendant_timeout" else None)
                    if mode == "descendant_exit":
                        self.assertTrue(live.checked_run(raw, "queue", set())["ok"])
                finally:
                    cleanup_known(pid)

    def test_interrupt_during_monitor_still_stops_the_owned_child_and_writes_no_raw_exception(self):
        original_sleep = time.sleep
        sent = False
        def interrupt_once(delay):
            nonlocal sent
            if not sent:
                sent = True
                raise KeyboardInterrupt()
            original_sleep(delay)
        with mock.patch("hostserver_program.process.time.sleep", side_effect=interrupt_once):
            raw = execute([sys.executable, "-I", str(HERE / "hostserver_program_fixtures.py"), "ignore_stdin"],
                          bytearray(b"synthetic"), 1000)
        self.assertEqual(raw["reason"], "interrupted")
        self.assertTrue(raw["child_stopped"])
        self.assertEqual(live.checked_run(raw, "queue", set())["outcome"], "unknown")

    def test_spawn_failure_has_no_raw_os_error_or_fake_remote_success(self):
        with tempfile.TemporaryDirectory() as directory:
            raw = execute([str(Path(directory) / "absent-binary")], payload(), 1000)
            result = live.checked_run(raw, "queue", set())
            self.assertEqual(result["status"], "process_setup")
            self.assertIsNone(result["exit_code"])
            self.assertIsNone(result["receipt"])
            self.assertEqual(result["outcome"], "unknown")
            self.assertNotIn(directory, json.dumps(result))


class IfsContract(unittest.TestCase):
    STEPS = [
        "file_open", "home_directory", "directory_pages", "absent_stat", "absent_open",
        "fixture_scope", "body_eof", "content_ccsid", "text_decoded", "handle_closed", "file_closed",
    ]
    ENVIRONMENT = {**ENV, "VERIFY_IFS_FIXTURE": "my-fixtures/FIXTURE_CANARY", "VERIFY_IFS_CCSID": "1208"}

    def test_fixture_admission_and_ports_are_explicit_and_bounded(self):
        selected = options("--scenario", "ifs", "--file-port", "8473")
        _, serialized, protected = live.request(selected, self.ENVIRONMENT)
        value = json.loads(serialized)
        self.assertEqual(value["ifs_fixture"], list(b"my-fixtures/FIXTURE_CANARY"))
        self.assertEqual(value["ifs_ccsid"], 1208)
        self.assertEqual(value["config"]["ports"], {"file": 8473})
        self.assertIn("FIXTURE_CANARY", protected)
        _, other, _ = live.request(options(), self.ENVIRONMENT)
        self.assertNotIn("ifs_fixture", json.loads(other))
        self.assertNotIn("ifs_ccsid", json.loads(other))

    def test_invalid_fixture_never_launches_a_child(self):
        selected = options("--scenario", "ifs")
        for key, value in (
            ("VERIFY_IFS_FIXTURE", None), ("VERIFY_IFS_FIXTURE", "/dir/file"),
            ("VERIFY_IFS_FIXTURE", "../leaf"), ("VERIFY_IFS_FIXTURE", "dir/../leaf"),
            ("VERIFY_IFS_FIXTURE", "dir/*"), ("VERIFY_IFS_FIXTURE", "dir/file\\extra"),
            ("VERIFY_IFS_CCSID", "65535"), ("VERIFY_IFS_CCSID", "0"),
            ("VERIFY_IFS_CCSID", " 1208"),
        ):
            with self.subTest(key=key):
                variables = {**self.ENVIRONMENT, key: value}
                launch = mock.Mock()
                with self.assertRaisesRegex(live.ConfigurationError, "invalid_configuration"):
                    live.run(selected, variables, executor=launch)
                launch.assert_not_called()

    def test_ifs_receipt_is_an_ordered_prefix_and_repetition_stops_at_failure(self):
        ok = {"version": 1, "scenario": "ifs", "ok": True, "steps": self.STEPS, "failure": None}
        self.assertTrue(live.checked_run(raw_receipt(ok), "ifs", set())["ok"])
        for invalid in (
            {**ok, "body": "FIXTURE_CANARY"},
            {**ok, "steps": self.STEPS[:-1]},
            {**ok, "steps": ["home_directory", *self.STEPS[1:]]},
            {**ok, "failure": {"step": "file_closed", "kind": "local_close"}},
        ):
            outcome = live.checked_run(raw_receipt(invalid), "ifs", {b"FIXTURE_CANARY"})
            self.assertFalse(outcome["ok"])
            self.assertNotIn("FIXTURE_CANARY", json.dumps(outcome))
        failure = {**ok, "ok": False, "steps": self.STEPS[:5],
                   "failure": {"step": "fixture_scope", "kind": "scope_unavailable"}}
        launch = mock.Mock(side_effect=(raw_receipt(ok), raw_receipt(failure)))
        result = live.run(options("--scenario", "ifs", "--repeat", "3"), self.ENVIRONMENT, executor=launch)
        self.assertFalse(result["ok"])
        self.assertEqual(result["completed_runs"], 2)
        self.assertEqual(launch.call_count, 2)
        self.assertNotIn("FIXTURE_CANARY", json.dumps(result))


class DataQueueContract(unittest.TestCase):
    SCENARIO = "data_queue"
    STEPS = ["data_queue_open", "absent_attributes", "absent_peek", "data_queue_closed"]
    ENVIRONMENT = {**ENV, "VERIFY_DATA_QUEUE_NAME": "DQCANARY", "VERIFY_DATA_QUEUE_CCSID": "273"}

    def test_target_port_and_system_ccsid_are_explicit_and_target_is_protected(self):
        selected = options("--scenario", self.SCENARIO, "--data-queue-port", "8472")
        _, serialized, protected = live.request(selected, self.ENVIRONMENT)
        value = json.loads(serialized)
        self.assertEqual(value["data_queue_name"], list(b"DQCANARY"))
        self.assertEqual(value["data_queue_ccsid"], 273)
        self.assertEqual(value["config"]["ports"], {"data_queue": 8472})
        self.assertIn("DQCANARY", protected)
        _, other, _ = live.request(options(), self.ENVIRONMENT)
        self.assertNotIn("data_queue_name", json.loads(other))
        self.assertNotIn("data_queue_ccsid", json.loads(other))

    def test_incomplete_or_invalid_target_stops_before_launch(self):
        selected = options("--scenario", self.SCENARIO)
        for key, value in (
            ("VERIFY_DATA_QUEUE_NAME", None), ("VERIFY_DATA_QUEUE_NAME", "LIB/DQ"),
            ("VERIFY_DATA_QUEUE_NAME", "dqcanary"), ("VERIFY_DATA_QUEUE_NAME", "1DQ"),
            ("VERIFY_DATA_QUEUE_NAME", "TOOLONGNAME"),
            ("VERIFY_DATA_QUEUE_CCSID", None), ("VERIFY_DATA_QUEUE_CCSID", "0"),
            ("VERIFY_DATA_QUEUE_CCSID", "273 "), ("VERIFY_DATA_QUEUE_CCSID", "65535"),
        ):
            with self.subTest(key=key, value=value):
                launch = mock.Mock()
                with self.assertRaisesRegex(live.ConfigurationError, "invalid_configuration"):
                    live.run(selected, {**self.ENVIRONMENT, key: value}, executor=launch)
                launch.assert_not_called()

    def test_stage_prefix_schema_rejects_extra_values_and_stops_on_a_failure(self):
        ok = {"version": 1, "scenario": self.SCENARIO, "ok": True,
              "steps": self.STEPS, "failure": None}
        failure = {**ok, "ok": False, "steps": self.STEPS[:1],
                   "failure": {"step": "absent_attributes", "kind": "absence_unconfirmed"}}
        self.assertTrue(live.checked_run(raw_receipt(ok), self.SCENARIO, set())["ok"])
        for invalid in (
            {**ok, "steps": self.STEPS[:-1]},
            {**ok, "steps": [*self.STEPS, "extra"]},
            {**ok, "body": "DQCANARY"},
            {**failure, "failure": {"step": "absent_peek", "kind": "absence_unconfirmed"}},
            {**failure, "failure": {"step": "absent_attributes", "kind": "DQCANARY"}},
        ):
            receipt = live.checked_run(raw_receipt(invalid), self.SCENARIO, {b"DQCANARY"})
            self.assertFalse(receipt["ok"])
            self.assertIsNone(receipt["receipt"])
            self.assertNotIn("DQCANARY", json.dumps(receipt))
        launch = mock.Mock(side_effect=(raw_receipt(ok), raw_receipt(failure)))
        result = live.run(options("--scenario", self.SCENARIO, "--repeat", "3"),
                          self.ENVIRONMENT, executor=launch)
        self.assertFalse(result["ok"])
        self.assertEqual(result["completed_runs"], 2)
        self.assertEqual(launch.call_count, 2)
        self.assertNotIn("DQCANARY", json.dumps(result))


class DdmContract(unittest.TestCase):
    SCENARIO = "ddm"
    STEPS = ["ddm_authenticated", "ddm_closed"]
    ENVIRONMENT = {**ENV, "VERIFY_DDM_CCSID": "273"}

    def test_probe_request_has_ccsid_and_optional_port_without_file_scope(self):
        selected = options("--scenario", self.SCENARIO, "--ddm-port", "446")
        _, payload, _ = live.request(selected, self.ENVIRONMENT)
        request = json.loads(payload)
        self.assertEqual(request["ddm_ccsid"], 273)
        self.assertEqual(request["config"]["ports"], {"ddm": 446})
        self.assertEqual({name for name in request if name.startswith("ddm_")}, {"ddm_ccsid"})
        _, payload, _ = live.request(options("--scenario", self.SCENARIO), self.ENVIRONMENT)
        self.assertNotIn("ddm", json.loads(payload)["config"]["ports"])
        _, payload, _ = live.request(options(), self.ENVIRONMENT)
        self.assertNotIn("ddm_ccsid", json.loads(payload))

    def test_wrong_port_scope_and_malformed_settings_reject_before_launch(self):
        selected = options("--scenario", self.SCENARIO)
        launch = mock.Mock()
        for ccsid in (None, "0", " 273", "65535", "01 7"):
            with self.subTest(ccsid=ccsid), self.assertRaises(live.ConfigurationError):
                live.run(selected, {**ENV, "VERIFY_DDM_CCSID": ccsid}, executor=launch)
        for setting in (options("--ddm-port", "446"),
                        options("--scenario", self.SCENARIO, "--ddm-port", "0")):
            with self.assertRaises(live.ConfigurationError):
                live.run(setting, self.ENVIRONMENT, executor=launch)
        launch.assert_not_called()

    def test_ddm_fixed_stage_receipt_rejects_extra_data_and_stops_on_failure(self):
        ok = {"version": 1, "scenario": self.SCENARIO, "ok": True,
              "steps": self.STEPS, "failure": None}
        failure = {**ok, "ok": False, "steps": self.STEPS[:1],
                   "failure": {"step": self.STEPS[1], "kind": "local_close"}}
        self.assertTrue(live.checked_run(raw_receipt(ok), self.SCENARIO, set())["ok"])
        for invalid in (
            {**ok, "steps": [*self.STEPS, "member_open"]},
            {**ok, "steps": self.STEPS[:1]},
            {**ok, "member": "CANARY"},
            {**failure, "failure": {"step": self.STEPS[1], "kind": "CANARY"}},
            {**failure, "steps": []},
        ):
            bad = live.checked_run(raw_receipt(invalid), self.SCENARIO, {b"CANARY"})
            self.assertFalse(bad["ok"])
            self.assertIsNone(bad["receipt"])
            self.assertNotIn("CANARY", json.dumps(bad))
        launch = mock.Mock(side_effect=(raw_receipt(ok), raw_receipt(failure)))
        result = live.run(options("--scenario", self.SCENARIO, "--repeat", "3"),
                          self.ENVIRONMENT, executor=launch)
        self.assertFalse(result["ok"])
        self.assertEqual(result["completed_runs"], 2)
        self.assertEqual(launch.call_count, 2)


if __name__ == "__main__":
    unittest.main()
