#!/usr/bin/env python3
"""Verify Windows desktop lifecycle (T5.lifecycle-windows):
normal exit while 5250 active, duplicate launch settings.lock exclusion,
TerminateProcess crash recovery with newly saved settings + 5250 AID round-trip,
and abnormal startup (early-exit / missing-assets).

Run directly with native Windows Python (`py -3 -I scripts\\native-lifecycle-windows.py`).
Uses Python 3 standard library only, existing Vue.js build assets (`ui/dist`), and Node-free PATH.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import queue
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import threading
import time
from urllib.parse import urlsplit
import urllib.request

ROOT = Path(__file__).resolve().parents[1]
LIMIT = 25
NO_NODE_PATH = r"C:\Windows\System32;C:\Windows"
SYNTHETIC_PASSWORD = "testlifecyclesample"
INITIAL_5250_SCREEN = bytes.fromhex("0440041100081101021d40002000041101081d400027000413010304420000")


def endpoint(url: str) -> tuple[str, int]:
    parsed = urlsplit(url)
    assert parsed.scheme == "http" and parsed.hostname == "127.0.0.1" and parsed.port
    return parsed.hostname, parsed.port


def assert_closed(url: str) -> None:
    deadline = time.monotonic() + 10.0
    while time.monotonic() < deadline:
        with socket.socket() as conn:
            conn.settimeout(0.3)
            if conn.connect_ex(endpoint(url)) != 0:
                return
        time.sleep(0.05)
    raise AssertionError(f"HTTP listener stayed open: {url}")


def http_json(origin: str, method: str, path: str, body=None, cookie: str | None = None):
    headers = {"Origin": origin.rstrip("/")}
    if body is not None:
        headers["Content-Type"] = "application/json"
    if cookie:
        headers["Cookie"] = cookie
    data = json.dumps(body).encode("utf-8") if body is not None else None
    req = urllib.request.Request(origin.rstrip("/") + path, data=data, headers=headers, method=method)
    with urllib.request.urlopen(req, timeout=LIMIT) as res:
        set_cookie = res.headers.get("Set-Cookie", "").split(";", 1)[0]
        return res.status, json.loads(res.read().decode("utf-8")), set_cookie


def eventually(predicate, label: str, timeout: float = LIMIT):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        value = predicate()
        if value:
            return value
        time.sleep(0.05)
    raise AssertionError(f"timeout waiting for: {label}")


class DesktopProcess:
    def __init__(self, binary: Path, args: list, env: dict[str, str]):
        self.process = subprocess.Popen(
            [str(binary), *map(str, args)],
            env=env,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
            encoding="utf-8",
            errors="replace",
            creationflags=subprocess.CREATE_NEW_PROCESS_GROUP,
        )
        self.events: queue.Queue[dict] = queue.Queue()
        self.records: list[dict] = []
        self.reader = threading.Thread(target=self._read, daemon=True)
        self.reader.start()

    def _read(self) -> None:
        assert self.process.stdout is not None
        for line in iter(lambda: self.process.stdout.readline(8192), ""):
            line = line.strip()
            if not line.startswith("{"):
                continue
            try:
                item = json.loads(line)
            except ValueError:
                continue
            if isinstance(item, dict) and isinstance(item.get("event"), str):
                self.records.append(item)
                self.events.put(item)
        self.events.put({"event": "eof"})

    def wait_event(self, predicate, label: str, timeout: float = LIMIT) -> dict:
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            try:
                item = self.events.get(timeout=max(0.05, deadline - time.monotonic()))
            except queue.Empty:
                continue
            if predicate(item):
                return item
            if item.get("event") == "eof":
                raise AssertionError(f"desktop exited before {label}")
        raise AssertionError(f"timeout waiting for desktop event: {label}")

    def terminate_clean(self) -> None:
        if self.process.poll() is None:
            self.process.send_signal(signal.CTRL_BREAK_EVENT)
        code = self.process.wait(timeout=15)
        assert code == 0, f"expected clean exit 0 after CTRL_BREAK_EVENT, got {code}"
        self.reader.join(timeout=3)
        assert not self.reader.is_alive()

    def kill_crash(self) -> None:
        self.process.kill()
        code = self.process.wait(timeout=15)
        assert code != 0, f"expected non-zero exit after TerminateProcess, got {code}"
        self.reader.join(timeout=3)
        assert not self.reader.is_alive()

    def close(self) -> None:
        if self.process.poll() is None:
            try:
                self.process.send_signal(signal.CTRL_BREAK_EVENT)
                self.process.wait(timeout=5)
            except (OSError, subprocess.TimeoutExpired):
                self.process.terminate()
                try:
                    self.process.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    self.process.kill()
                    self.process.wait(timeout=5)
        self.reader.join(timeout=2)
        if self.process.stdout:
            self.process.stdout.close()


def read_exact(conn: socket.socket, size: int) -> bytes:
    buf = bytearray()
    while len(buf) < size:
        chunk = conn.recv(size - len(buf))
        if not chunk:
            raise AssertionError(f"EOF after {len(buf)} of {size} bytes")
        buf.extend(chunk)
    return bytes(buf)


def send_eor_frame(conn: socket.socket, body: bytes) -> None:
    escaped = bytearray()
    for byte in body:
        escaped.append(byte)
        if byte == 0xFF:
            escaped.append(0xFF)
    escaped.extend(b"\xff\xef")
    conn.sendall(escaped)


def read_eor_frame(conn: socket.socket) -> bytes:
    frame = bytearray()
    while True:
        chunk = conn.recv(1)
        if not chunk:
            raise AssertionError("unexpected EOF before IAC EOR")
        byte = chunk[0]
        if byte == 0xFF:
            nxt = conn.recv(1)
            if not nxt:
                raise AssertionError("truncated IAC sequence")
            if nxt[0] == 0xFF:
                frame.append(0xFF)
            elif nxt[0] == 0xEF:
                return bytes(frame)
            else:
                raise AssertionError(f"unexpected IAC byte {nxt[0]:#x}")
        else:
            frame.append(byte)


def host_write_5250(conn: socket.socket, body: bytes) -> None:
    length = len(body) + 10
    header = bytes([
        (length >> 8) & 0xFF, length & 0xFF, 0x12, 0xA0,
        0x00, 0x00, 0x04, 0x00, 0x00, 0x02,
    ])
    send_eor_frame(conn, header + body)


def host_read_5250(conn: socket.socket) -> bytes:
    frame = read_eor_frame(conn)
    assert len(frame) >= 10 and frame[2:4] == b"\x12\xa0"
    return frame[10:]


def run_5250_peer(listener: socket.socket, events: queue.Queue, expect_aid: bool = False) -> None:
    try:
        with listener.accept()[0] as conn:
            conn.settimeout(LIMIT)
            conn.sendall(bytes.fromhex("fffd00fffb00"))
            assert read_exact(conn, 6) == bytes.fromhex("fffb00fffd00")
            host_write_5250(conn, INITIAL_5250_SCREEN)
            events.put("screen")
            if expect_aid:
                reply = host_read_5250(conn)
                assert reply[:3] == bytes([1, 3, 0xF1]), f"unexpected AID header: {reply[:3].hex()}"
                assert bytes.fromhex("c1c2") in reply and bytes.fromhex("e7e8") in reply, "missing AB/XY EBCDIC payload"
                events.put("aid")
            try:
                assert conn.recv(1) == b"", "5250 host socket did not close with EOF"
            except ConnectionResetError:
                # On Windows, TerminateProcess (crash) resets active TCP sockets with RST (10054).
                pass
            events.put("eof")
    except BaseException as error:
        events.put(error)


def expect_host_event(events: queue.Queue, name: str) -> None:
    item = events.get(timeout=LIMIT)
    if isinstance(item, BaseException):
        raise item
    assert item == name, f"expected host event {name}, got {item}"


def open_ready_5250(origin: str, cookie: str, session_id: str):
    status, opened, _ = http_json(
        origin, "POST", "/api/terminals", {"session": session_id, "selection": {"scope": "personal"}}, cookie
    )
    assert status == 202
    handle = opened["handle"]

    def is_ready():
        st, snap, _ = http_json(origin, "GET", f"/api/terminals/{handle}", cookie=cookie)
        if st == 200 and snap.get("state") == "open":
            view = snap.get("view") or {}
            if not view.get("locked") and len(view.get("fields") or []) == 2:
                return snap
        return None

    snap = eventually(is_ready, f"5250 {session_id} open")
    return handle, snap


def wait_vue_guest(d: DesktopProcess, label: str) -> str:
    origin = d.wait_event(lambda e: e.get("event") == "server-ready", f"{label} server-ready")["url"]
    d.wait_event(lambda e: e.get("event") == "vue-ready" and e.get("vue") is True and e.get("health") is True, f"{label} vue-ready")
    d.wait_event(lambda e: e.get("event") == "vue-ui" and e.get("role") == "guest", f"{label} guest vue-ui")
    return origin


def run_round(desktop_bin: Path, server_bin: Path, web_root: Path) -> dict:
    with tempfile.TemporaryDirectory(prefix="ts5250-lifecycle-win-") as temp_dir:
        temp = Path(temp_dir)
        env = {
            k: v
            for k, v in os.environ.items()
            if not any(w in k.upper() for w in ("TS5250_STATE_KEY", "AS400", "PUB400", "SECRET"))
        }
        env["PATH"] = NO_NODE_PATH
        assert all(shutil.which(tool, path=env["PATH"]) is None for tool in ("node", "npm", "npx"))

        state_dir = temp / "state"
        init = subprocess.run(
            [str(server_bin), "account-init", "--state-dir", str(state_dir), "--user", "testadmin"],
            input=(SYNTHETIC_PASSWORD + "\n").encode("ascii"),
            capture_output=True,
            env=env,
            timeout=LIMIT,
        )
        assert init.returncode == 0 and not init.stdout, f"account-init failed: {init.stderr}"

        with socket.socket() as listener:
            listener.bind(("127.0.0.1", 0))
            listener.listen(4)
            listener.settimeout(LIMIT)
            host_port = listener.getsockname()[1]

            # Phase 1: Normal exit while 5250 terminal is actively connected
            ev1: queue.Queue = queue.Queue()
            t1 = threading.Thread(target=run_5250_peer, args=(listener, ev1, False), daemon=True)
            t1.start()
            d1 = DesktopProcess(desktop_bin, ["--web-root", web_root, "--accounts", "--state-dir", state_dir, "--smoke-test"], env)
            try:
                origin1 = wait_vue_guest(d1, "d1")
                st, _, cookie1 = http_json(
                    origin1, "POST", "/api/access/sessions", {"id": "testadmin", "password": SYNTHETIC_PASSWORD}
                )
                assert st in (200, 201) and cookie1
                st, settings1, _ = http_json(origin1, "GET", "/api/settings?scope=personal", cookie=cookie1)
                assert st == 200
                cfg1 = {
                    "systems": [{"id": "primary", "label": "Primary", "endpoint": {
                        "host": "127.0.0.1", "port": host_port, "security": "plaintext",
                    }}],
                    "sessions": [{"id": "main", "label": "Main 5250", "system": "primary", "kind": "display", "ccsid": 37}],
                }
                st, _, _ = http_json(
                    origin1, "PUT", "/api/settings?scope=personal",
                    {"version": settings1["version"], "configuration": cfg1}, cookie1,
                )
                assert st == 200
                open_ready_5250(origin1, cookie1, "main")
                expect_host_event(ev1, "screen")
                d1.terminate_clean()
                assert_closed(origin1)
                expect_host_event(ev1, "eof")
                t1.join(timeout=3)
                assert not t1.is_alive()
            finally:
                d1.close()

            # Phase 2 & 3: Relaunch -> duplicate launch StorageBusy -> save new setting -> TerminateProcess -> relaunch & AID
            ev2: queue.Queue = queue.Queue()
            t2 = threading.Thread(target=run_5250_peer, args=(listener, ev2, False), daemon=True)
            t2.start()
            d2_primary = DesktopProcess(desktop_bin, ["--web-root", web_root, "--accounts", "--state-dir", state_dir, "--smoke-test"], env)
            try:
                origin2 = wait_vue_guest(d2_primary, "d2")
                st, _, cookie2 = http_json(
                    origin2, "POST", "/api/access/sessions", {"id": "testadmin", "password": SYNTHETIC_PASSWORD}
                )
                assert st in (200, 201) and cookie2
                st, restored_s1, _ = http_json(origin2, "GET", "/api/settings?scope=personal", cookie=cookie2)
                assert st == 200
                assert [s["id"] for s in restored_s1["configuration"]["systems"]] == ["primary"]
                assert [s["id"] for s in restored_s1["configuration"]["sessions"]] == ["main"]
                handle2, _ = open_ready_5250(origin2, cookie2, "main")
                expect_host_event(ev2, "screen")

                # Phase 2: Second instance on same --state-dir hits settings.lock StorageBusy
                d2_dup = DesktopProcess(desktop_bin, ["--web-root", web_root, "--accounts", "--state-dir", state_dir, "--smoke-test"], env)
                try:
                    d2_dup.wait_event(lambda e: e.get("event") == "status-visible", "duplicate status-visible")
                    assert not any(r.get("event") == "server-ready" for r in d2_dup.records), "duplicate bound a server"
                    assert d2_dup.process.poll() is None, "duplicate exited prematurely"
                    d2_dup.terminate_clean()
                finally:
                    d2_dup.close()

                # Verify primary instance and active terminal remained completely undisturbed
                st, health, _ = http_json(origin2, "GET", "/healthz")
                assert st == 200 and health == {"status": "ok"}
                st, snap2, _ = http_json(origin2, "GET", f"/api/terminals/{handle2}", cookie=cookie2)
                assert st == 200 and snap2["state"] == "open"

                # Phase 3a: Save a brand-new setting right before TerminateProcess crash
                cfg2 = {
                    "systems": [
                        {"id": "primary", "label": "Primary", "endpoint": {
                            "host": "127.0.0.1", "port": host_port, "security": "plaintext",
                        }},
                        {"id": "after-crash", "label": "After Crash", "endpoint": {
                            "host": "127.0.0.1", "port": host_port, "security": "plaintext",
                        }},
                    ],
                    "sessions": [
                        {"id": "main", "label": "Main 5250", "system": "primary", "kind": "display", "ccsid": 37},
                        {"id": "secondary", "label": "Secondary 5250", "system": "after-crash", "kind": "display", "ccsid": 37},
                    ],
                }
                st, _, _ = http_json(
                    origin2, "PUT", "/api/settings?scope=personal",
                    {"version": restored_s1["version"], "configuration": cfg2}, cookie2,
                )
                assert st == 200

                # Crash primary with TerminateProcess while terminal is active
                d2_primary.kill_crash()
                assert_closed(origin2)
                expect_host_event(ev2, "eof")
                t2.join(timeout=3)
                assert not t2.is_alive()
            finally:
                d2_primary.close()

            # Phase 3b: Relaunch on same --state-dir, verify both settings intact, connect & send AID
            ev3: queue.Queue = queue.Queue()
            t3 = threading.Thread(target=run_5250_peer, args=(listener, ev3, True), daemon=True)
            t3.start()
            d3 = DesktopProcess(desktop_bin, ["--web-root", web_root, "--accounts", "--state-dir", state_dir, "--smoke-test"], env)
            try:
                origin3 = wait_vue_guest(d3, "d3")
                st, _, cookie3 = http_json(
                    origin3, "POST", "/api/access/sessions", {"id": "testadmin", "password": SYNTHETIC_PASSWORD}
                )
                assert st in (200, 201) and cookie3
                st, restored_s2, _ = http_json(origin3, "GET", "/api/settings?scope=personal", cookie=cookie3)
                assert st == 200
                assert [s["id"] for s in restored_s2["configuration"]["systems"]] == ["primary", "after-crash"]
                assert [s["id"] for s in restored_s2["configuration"]["sessions"]] == ["main", "secondary"]
                handle3, snap3 = open_ready_5250(origin3, cookie3, "secondary")
                expect_host_event(ev3, "screen")
                f1, f2 = snap3["view"]["fields"][0], snap3["view"]["fields"][1]

                def field_edits(field, text):
                    edits = [{"offset": i, "value": {"kind": "character", "character": ch}} for i, ch in enumerate(text)]
                    for i in range(len(text), field["input_length"]):
                        edits.append({"offset": i, "value": {"kind": "null"}})
                    return {"start": field["start"], "length": field["length"], "edits": edits}

                draft_action = {
                    "type": "commit_draft",
                    "fields": [field_edits(f1, "AB"), field_edits(f2, "XY")],
                    "cursor": f1["start"],
                    "aid": "Enter",
                }
                st, input_res, _ = http_json(
                    origin3, "POST", f"/api/terminals/{handle3}/input",
                    {"version": snap3["view"]["version"], "action": draft_action}, cookie3,
                )
                assert st == 200 and input_res.get("outcome") == "accepted", f"unexpected input res: {input_res}"
                expect_host_event(ev3, "aid")
                d3.terminate_clean()
                assert_closed(origin3)
                expect_host_event(ev3, "eof")
                t3.join(timeout=3)
                assert not t3.is_alive()
            finally:
                d3.close()

        # Phase 4: Abnormal server/startup scenarios (early-exit & missing-assets)
        d_early = DesktopProcess(desktop_bin, ["--web-root", web_root, "--smoke-test"], env)
        try:
            d_early.wait_event(lambda e: e.get("event") == "window-ready", "early-exit window-ready")
            d_early.terminate_clean()
            for rec in d_early.records:
                if rec.get("event") == "server-ready":
                    assert_closed(rec["url"])
        finally:
            d_early.close()

        d_missing = DesktopProcess(desktop_bin, ["--web-root", temp / "missing-web-root", "--smoke-test"], env)
        try:
            d_missing.wait_event(lambda e: e.get("event") == "status-visible", "missing-assets status-visible")
            assert not any(r.get("event") == "server-ready" for r in d_missing.records), "missing-assets bound a server"
            assert d_missing.process.poll() is None
            d_missing.terminate_clean()
        finally:
            d_missing.close()

    return {
        "os": "windows",
        "no_node_path": True,
        "vue_ui": True,
        "active_terminal_normal_exit": True,
        "duplicate_launch_storage_busy": True,
        "crash_save_preserved_and_reopened": True,
        "post_crash_5250_aid_wire": True,
        "abnormal_startup_recovered": True,
    }


def main() -> int:
    if sys.platform != "win32":
        raise SystemExit("Windows only")
    default_target = Path(tempfile.gettempdir()) / "rs5250-win-target" / "debug"
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--desktop", type=Path, default=default_target / "ts5250-desktop.exe")
    parser.add_argument("--server", type=Path, default=default_target / "ts5250-server.exe")
    parser.add_argument("--web-root", type=Path, default=ROOT / "ui" / "dist")
    parser.add_argument("--rounds", type=int, default=2)
    args = parser.parse_args()

    desktop_bin = args.desktop.resolve()
    server_bin = args.server.resolve()
    web_root = args.web_root.resolve()
    desktop_sha = hashlib.sha256(desktop_bin.read_bytes()).hexdigest()
    server_sha = hashlib.sha256(server_bin.read_bytes()).hexdigest()

    for idx in range(1, args.rounds + 1):
        result = run_round(desktop_bin, server_bin, web_root)
        result["round"] = idx
        result["desktop_exe_sha256"] = desktop_sha
        result["server_exe_sha256"] = server_sha
        print(json.dumps(result, sort_keys=True), flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
