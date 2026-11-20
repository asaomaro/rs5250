#!/usr/bin/env python3
"""Check the native VT example and its receipt validator with a fixed peer."""

from concurrent.futures import ThreadPoolExecutor
import importlib.util
import json
from pathlib import Path
import socket
import sys
import unittest

SCRIPT = Path(__file__).resolve().parents[1] / "vt-live.py"
SPEC = importlib.util.spec_from_file_location("vt_live", SCRIPT)
LIVE = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(LIVE)
BINARY = LIVE.native_binary(Path(sys.argv.pop(1)))

INITIAL = {
    "ok": True, "scenario": "initial_screen", "rows": 24, "columns": 80,
    "fixed_labels": True, "vt220": True, "echo": True, "sga": True,
    "binary": False, "application_input": False, "local_close": True,
}


def encode(value):
    return (json.dumps(value) + "\n").encode("ascii")


def receive_exact(stream, length):
    data = bytearray()
    while len(data) < length:
        received = stream.recv(length - len(data))
        if not received:
            raise ValueError("fixture eof")
        data.extend(received)
    return bytes(data)


class ProbeTest(unittest.TestCase):
    def launch(self, arguments, data=b""):
        return LIVE.execute(
            [str(BINARY), *arguments], data, 6_000,
            output_limit=LIVE.RECEIPT_LIMIT, stderr_limit=LIVE.RECEIPT_LIMIT,
        )

    def test_self_check_reports_live_socket_and_replay(self):
        result = self.launch(["--self-check"])
        self.assertTrue(result["child_stopped"])
        self.assertIsNone(result["reason"])
        self.assertEqual(result["exit_code"], 0)
        self.assertEqual(result["stderr"], b"")
        self.assertEqual(json.loads(result["stdout"]), {
            "ok": True, "scenario": "self_check", "tcp": True,
            "ordered_reply": True, "user_input": True, "trace": True,
            "replay": True, "local_close": True,
        })

    def initial_screen(self, screen, timeout_ms):
        def peer(listener):
            with listener.accept()[0] as stream:
                stream.settimeout(3)
                stream.sendall(b"\xff\xfb\x01\xff\xfb\x03\xff\xfd\x18")
                self.assertEqual(receive_exact(stream, 9), b"\xff\xfd\x01\xff\xfd\x03\xff\xfb\x18")
                stream.sendall(b"\xff\xfa\x18\x01\xff\xf0")
                self.assertEqual(receive_exact(stream, 11), b"\xff\xfa\x18\x00VT220\xff\xf0")
                stream.sendall(screen)
                self.assertEqual(stream.recv(1), b"")

        with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as listener:
            listener.bind(("127.0.0.1", 0))
            listener.settimeout(3)
            listener.listen(1)
            request = {"host": "127.0.0.1", "port": listener.getsockname()[1], "timeout_ms": timeout_ms}
            with ThreadPoolExecutor(max_workers=1) as thread:
                observed = thread.submit(peer, listener)
                result = self.launch(["--initial-screen"], encode(request))
                observed.result(timeout=4)
        self.assertTrue(result["child_stopped"])
        self.assertIsNone(result["reason"])
        self.assertEqual(result["stderr"], b"")
        return result

    def test_initial_screen_keeps_the_application_channel_quiet(self):
        wire = b"\x1b[2J\x1b[5;3HYour user name: \x1b[6;3HPassword (private):\x1b[5;25H"
        result = self.initial_screen(wire, 4000)
        self.assertEqual(result["exit_code"], 0)
        self.assertEqual(LIVE.receipt(result["stdout"]), INITIAL)

    def test_similar_words_in_prose_do_not_make_an_initial_screen(self):
        wire = b"\x1b[5;1HUser Services\x1b[6;1HPassword Instructions\x1b[5;25H"
        result = self.initial_screen(wire, 500)
        self.assertEqual(result["exit_code"], 1)
        self.assertEqual(json.loads(result["stdout"]), {"ok": False, "stage": "initial_screen"})

    def test_input_denial_returns_fixed_failure_before_any_connection(self):
        for request in (
            {"host": "synthetic", "port": 0, "timeout_ms": 1200},
            {"host": "synthetic", "port": 23, "timeout_ms": 0},
            {"host": "synthetic", "port": 23, "timeout_ms": 1200, "extra": "private"},
        ):
            with self.subTest(request=request):
                result = self.launch(["--initial-screen"], encode(request))
                self.assertTrue(result["child_stopped"])
                self.assertEqual(result["exit_code"], 1)
                self.assertEqual(result["stderr"], b"")
                self.assertEqual(json.loads(result["stdout"]), {"ok": False, "stage": "input"})

    def test_receipts_reject_duplicate_extra_or_mistyped_fields(self):
        self.assertEqual(LIVE.receipt(encode(INITIAL)), INITIAL)
        invalid = (
            encode({**INITIAL, "ok": 1}),
            encode({**INITIAL, "application_input": 0}),
            encode({**INITIAL, "rows": 24.0}),
            encode({**INITIAL, "screen": "private"}),
            encode(INITIAL) + b"{}\n",
            encode(INITIAL).replace(b'"rows": 24', b'"rows": 24, "rows": 24'),
            b" " * (LIVE.RECEIPT_LIMIT + 1),
        )
        for receipt in invalid:
            with self.assertRaises(ValueError):
                LIVE.receipt(receipt)


if __name__ == "__main__":
    unittest.main()
