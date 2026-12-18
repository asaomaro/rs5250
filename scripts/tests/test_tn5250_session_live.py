#!/usr/bin/env python3
"""Check the native display harness with synthetic process results."""
import importlib.util
import json
from pathlib import Path
import sys
import unittest

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))
from hostserver_program.contract import InvalidReceipt

SPEC = importlib.util.spec_from_file_location("display_session_live", SCRIPTS / "tn5250-session-live.py")
live = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(live)
ENVIRONMENT = {"VERIFY_HOST": "127.0.0.1", "VERIFY_USER": "PROBEUSER", "VERIFY_PASSWORD": "FICTIVE_PASSWORD"}


def options(scenario, *extra):
    return live.parser().parse_args(["--binary", sys.executable, "--scenario", scenario, *extra])


def receipt(scenario, ok):
    evidence = dict.fromkeys(live.FIELDS, False)
    evidence.update(connected=True, signon_form=True, local_stopped=True)
    if scenario == "manual_signon":
        evidence.update(credentials_submitted=True, authenticated_menu=ok, signoff_submitted=ok, signoff_confirmed=ok)
    elif scenario == "seeded_signon":
        evidence.update(proof_prepared=True, authenticated_menu=ok, signoff_submitted=ok, signoff_confirmed=ok)
    return {"version": 1, "scenario": scenario, "ok": ok,
            "error": None if ok else "signon_rejected", "evidence": evidence}


def result(doc):
    return {"reason": None, "child_stopped": True, "exit_code": int(not doc["ok"]),
            "stdout": bytearray(json.dumps(doc).encode()), "stderr": bytearray()}


class NativeDisplayHarnessTests(unittest.TestCase):
    def test_observing_the_screen_uses_no_credentials_even_when_available(self):
        def execute(_, payload, __):
            initial = json.loads(payload)
            self.assertEqual(initial["scenario"], "anonymous")
            self.assertTrue(initial["plaintext"])
            self.assertNotIn("user", initial)
            self.assertNotIn("password", initial)
            return result(receipt("anonymous", True))
        report = live.run(options("anonymous"), ENVIRONMENT, execute)
        self.assertTrue(report["ok"])
        self.assertEqual(report["completed_runs"], 2)

    def test_failed_signon_stops_before_a_second_connection(self):
        calls = []
        def execute(_, payload, __):
            calls.append(json.loads(payload)["password"] == ENVIRONMENT["VERIFY_PASSWORD"])
            return result(receipt("manual_signon", False))
        report = live.run(options("manual_signon"), ENVIRONMENT, execute)
        self.assertFalse(report["ok"])
        self.assertEqual(calls, [True])
        self.assertEqual(report["completed_runs"], 1)
        self.assertNotIn(ENVIRONMENT["VERIFY_PASSWORD"], json.dumps(report))

    def test_receipt_rejects_unknown_fields_unconfirmed_success_and_non_boolean_evidence(self):
        for fault in ("extra", "signoff_confirmed", "connected"):
            doc = receipt("manual_signon", True)
            if fault == "extra":
                doc["evidence"]["extra"] = "forbidden"
            else:
                doc["evidence"][fault] = False if fault == "signoff_confirmed" else 1
            with self.assertRaises(InvalidReceipt):
                live.decode(result(doc)["stdout"], "manual_signon")

    def test_seeded_signon_requires_an_explicit_level_and_a_prepared_proof(self):
        with self.assertRaises(live.ConfigurationError):
            live.request(options("seeded_signon"), ENVIRONMENT)
        failures = []
        def execute(_, payload, __):
            self.assertEqual(json.loads(payload)["password_level"], 3)
            doc = receipt("seeded_signon", True)
            doc["evidence"]["proof_prepared"] = False
            failures.append(True)
            return result(doc)
        report = live.run(options("seeded_signon", "--password-level", "3"), ENVIRONMENT, execute)
        self.assertFalse(report["ok"])
        self.assertEqual(failures, [True])

    def test_enhanced_live_receipt_validates_causal_chain(self):
        with self.assertRaises(live.ConfigurationError):
            live.request(options("enhanced_live"), ENVIRONMENT)
        doc = receipt("seeded_signon", True)
        doc["scenario"] = "enhanced_live"
        doc["enhanced"] = {
            "enhanced_profile": True, "prompt_opened": True, "help_opened": True,
            "window_observed": True, "selection_observed": False, "scrollbar_observed": False,
            "returned_to_menu": True,
        }
        decoded = live.decode(result(doc)["stdout"], "enhanced_live")
        self.assertTrue(decoded["ok"])
        doc["scenario"] = "dsm_live"
        doc["enhanced"]["selection_observed"] = True
        self.assertTrue(live.decode(result(doc)["stdout"], "dsm_live")["ok"])
        doc["scenario"] = "enhanced_live"
        doc["enhanced"]["prompt_opened"] = False
        with self.assertRaises(InvalidReceipt):
            live.decode(result(doc)["stdout"], "enhanced_live")

    def test_printer_live_receipt_handles_success_and_host_rejection(self):
        with self.assertRaises(live.ConfigurationError):
            live.request(options("printer_live"), ENVIRONMENT)
        ok_doc = receipt("seeded_signon", True)
        ok_doc["scenario"] = "printer_live"
        ok_doc["printer"] = dict.fromkeys(live.PRINTER_FIELDS, True)
        self.assertTrue(live.decode(result(ok_doc)["stdout"], "printer_live")["ok"])

        rej_doc = {
            "version": 1, "scenario": "printer_live", "ok": False,
            "error": "printer_startup_rejected",
            "evidence": dict.fromkeys(live.FIELDS, False),
            "printer": {**dict.fromkeys(live.PRINTER_FIELDS, False), "printer_closed": True},
        }
        self.assertFalse(live.decode(result(rej_doc)["stdout"], "printer_live")["ok"])

        bad_doc = dict(ok_doc)
        bad_doc["printer"] = {**dict.fromkeys(live.PRINTER_FIELDS, True), "device_assigned": False}
        with self.assertRaises(InvalidReceipt):
            live.decode(result(bad_doc)["stdout"], "printer_live")


if __name__ == "__main__":
    unittest.main()
