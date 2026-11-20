#!/usr/bin/env python3
"""Validate the compiled TN3270 probe contract without using an external host."""

from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
import unittest


BINARY = Path(sys.argv.pop()).resolve(strict=True)
SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))
from hostserver_program.process import execute


class Probe(unittest.TestCase):
    def invoke(self, args, payload=""):
        with tempfile.TemporaryDirectory(prefix="tn3270-contract-") as empty_path:
            environment = {"PATH": empty_path}
            if os.name == "nt":
                for name in ("SystemRoot", "WINDIR"):
                    if name in os.environ:
                        environment[name] = os.environ[name]
            result = subprocess.run(
                [str(BINARY), *args], input=payload, env=environment,
                capture_output=True, text=True, encoding="utf-8", timeout=12, check=False,
            )
        self.assertEqual(result.stderr, "")
        self.assertEqual(result.stdout.count("\n"), 1)
        return result.returncode, json.loads(result.stdout)

    def test_self_check_returns_only_the_fixed_receipt(self):
        status, receipt = self.invoke(["--self-check"])
        self.assertEqual(status, 0, receipt)
        self.assertEqual(receipt, {
            "ok": True, "scenario": "self_check", "basic_tcp": True,
            "extended_tls": True, "query_reply": True,
            "edit_and_aid": True, "local_close": True,
        })

    def test_initial_screen_rejects_extra_and_duplicate_inputs_before_connect(self):
        with socket.socket() as listener:
            listener.bind(("127.0.0.1", 0))
            listener.listen()
            listener.settimeout(0.05)
            port = listener.getsockname()[1]
            base = f'{{"host":"127.0.0.1","port":{port},"timeout_ms":1000'
            payloads = (
                base + ',"password":"SYNTHETIC_REJECTED"}',
                base + ',"host":"127.0.0.1"}',
                base + '}[]',
                base + ',"unknown":false}',
                json.dumps(["127.0.0.1", port, 1000]),
                '{"host":"127.0.0.1","port":0,"timeout_ms":1000}',
                f'{{"host":"127.0.0.1","port":{port},"timeout_ms":99}}',
                " " * 4097,
            )
            for payload in payloads:
                with self.subTest(length=len(payload)):
                    status, receipt = self.invoke(["--initial-screen"], payload)
                    self.assertEqual((status, receipt), (1, {"ok": False, "stage": "input"}))
            with self.assertRaises(TimeoutError):
                listener.accept()

    def test_argument_lists_fail_closed(self):
        for arguments in ([], ["--self-check", "extra"], ["--initial-screen", "--self-check"]):
            with self.subTest(arguments=arguments):
                self.assertEqual(self.invoke(arguments), (1, {"ok": False, "stage": "arguments"}))

    def scripted_initial_screen(self, label="USER", row_boundary=False, hidden=True,
                                spacer=False):
        with socket.socket() as listener:
            listener.bind(("127.0.0.1", 0))
            listener.listen()
            listener.settimeout(3)

            def fixed_peer():
                client, _ = listener.accept()
                with client:
                    client.settimeout(3)
                    client.sendall(bytes([255, 253, 25, 255, 251, 25, 255, 253, 0, 255, 251, 0]))
                    replies = bytearray()
                    while len(replies) < 12:
                        chunk = client.recv(12 - len(replies))
                        self.assertTrue(chunk)
                        replies.extend(chunk)
                    self.assertEqual(replies, bytes([255, 251, 25, 255, 253, 25, 255, 251, 0, 255, 253, 0]))
                    screen = bytearray([0xf5, 0xc2, 0x1d, 0xe0])
                    if row_boundary:
                        screen.extend([0x11, 0xc1, 0x4e])
                    screen.extend(label.encode("cp037"))
                    if spacer:
                        screen.extend([0x1d, 0xe0])
                    screen.extend([0x1d, 0xc0, 0x13, 0, 0, 0x1d, 0xe0])
                    screen.extend("PASSWORD option: ".encode("cp037"))
                    screen.extend([0x1d, 0xcc if hidden else 0xc0, 0, 0, 255, 239])
                    client.sendall(screen)
                    self.assertEqual(client.recv(1), b"")

            with ThreadPoolExecutor(max_workers=1) as checked:
                peer = checked.submit(fixed_peer)
                payload = json.dumps({
                    "host": "127.0.0.1",
                    "port": listener.getsockname()[1],
                    "timeout_ms": 3000,
                })
                result = self.invoke(["--initial-screen"], payload)
                peer.result()
                return result

    def test_initial_screen_returns_counts_and_does_not_send_a_key(self):
        status, receipt = self.scripted_initial_screen()
        self.assertEqual(status, 0, receipt)
        self.assertEqual(receipt, {
            "ok": True, "scenario": "initial_screen", "rows": 24, "columns": 80,
            "physical_attributes": 4, "fixed_labels": True, "masked_input": True,
            "visible_input": True, "local_close": True,
        })
        status, receipt = self.scripted_initial_screen("USER name: ", spacer=True)
        self.assertEqual(status, 0, receipt)
        self.assertEqual(receipt["physical_attributes"], 5)

    def test_initial_screen_rejects_partial_cross_row_or_unmatched_labels(self):
        for label, crosses, hidden in (
            ("SUPERUSER", False, True),
            ("USER", True, True),
            ("USER", False, False),
            ("USER label without delimiter", False, True),
            ("USER name: unrelated", False, True),
        ):
            with self.subTest(label=label, crosses=crosses, hidden=hidden):
                self.assertEqual(
                    self.scripted_initial_screen(label, crosses, hidden),
                    (1, {"ok": False, "stage": "initial_screen"}),
                )

    def test_live_harness_argument_errors_do_not_echo_values(self):
        result = subprocess.run(
            [sys.executable, "-I", str(SCRIPTS / "tn3270-live.py"),
             "--binary", str(BINARY), "--port", "SYNTHETIC_INVALID_VALUE"],
            capture_output=True, text=True, encoding="utf-8", timeout=3, check=False,
        )
        self.assertEqual((result.returncode, result.stdout, result.stderr), (
            1, '{"ok":false,"stage":"verification"}\n', "",
        ))

    def test_owner_caps_child_output_and_reaps_it(self):
        for pipe in ("stdout", "stderr"):
            with self.subTest(pipe=pipe):
                code = f"import sys,time; print('x'*512,file=sys.{pipe},flush=True); time.sleep(10)"
                result = execute(
                    [sys.executable, "-I", "-c", code], b"", 2000,
                    output_limit=512, stderr_limit=512,
                )
                self.assertEqual(result["reason"], "output_limit")
                self.assertTrue(result["child_stopped"])
                self.assertEqual(len(result[pipe]), 513)


if __name__ == "__main__":
    unittest.main()
