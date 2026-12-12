#!/usr/bin/env python3
"""Measure full Windows process-tree resources (Working Set, Private Bytes, Handles, Threads, startup)
for ts5250-desktop.exe + WebView2 child processes across idle, active, and multi-connection long-run scenarios.

Run directly with native Windows Python (`py -3 -I scripts\\native-resource-benchmark-windows.py`).
Uses Python 3 standard library and Win32 ctypes only (no external packages, no Node.js).
"""

from __future__ import annotations

import argparse
import ctypes
from ctypes import wintypes
import hashlib
import json
import os
from pathlib import Path
import platform
import queue
import shutil
import signal
import socket
import statistics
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
SYNTHETIC_PASSWORD = "testbenchmarksample"
INITIAL_5250_SCREEN = bytes.fromhex("0440041100081101021d40002000041101081d400027000413010304420000")
TN3270_SCREEN = bytes([
    0x7E, 0xC2, 0x1D, 0xE0, 0x28, 0x42, 0xF6, 0xC1, 0x11, 0x40, 0x4A, 0x1D, 0xC0, 0x13,
    0x11, 0x40, 0x50, 0x1D, 0xCC, 0xE2, 0xC5, 0xC3, 0xD9, 0xC5, 0xE3, 0x11, 0x40, 0x5E,
    0x1D, 0xE0,
])
PRINTER_ACK = bytes.fromhex("000a12a0010204000001")

# Win32 constants & ctypes structures
TH32CS_SNAPPROCESS = 0x00000002
INVALID_HANDLE_VALUE = ctypes.c_void_p(-1).value
PROCESS_QUERY_LIMITED_INFORMATION = 0x1000
PROCESS_VM_READ = 0x0010
STILL_ACTIVE = 259
WM_CLOSE = 0x0010


class PROCESSENTRY32W(ctypes.Structure):
    _fields_ = [
        ("dwSize", wintypes.DWORD),
        ("cntUsage", wintypes.DWORD),
        ("th32ProcessID", wintypes.DWORD),
        ("th32DefaultHeapID", ctypes.c_size_t),
        ("th32ModuleID", wintypes.DWORD),
        ("cntThreads", wintypes.DWORD),
        ("th32ParentProcessID", wintypes.DWORD),
        ("pcPriClassBase", wintypes.LONG),
        ("dwFlags", wintypes.DWORD),
        ("szExeFile", wintypes.WCHAR * 260),
    ]


class PROCESS_MEMORY_COUNTERS_EX(ctypes.Structure):
    _fields_ = [
        ("cb", wintypes.DWORD),
        ("PageFaultCount", wintypes.DWORD),
        ("PeakWorkingSetSize", ctypes.c_size_t),
        ("WorkingSetSize", ctypes.c_size_t),
        ("QuotaPeakPagedPoolUsage", ctypes.c_size_t),
        ("QuotaPagedPoolUsage", ctypes.c_size_t),
        ("QuotaPeakNonPagedPoolUsage", ctypes.c_size_t),
        ("QuotaNonPagedPoolUsage", ctypes.c_size_t),
        ("PagefileUsage", ctypes.c_size_t),
        ("PeakPagefileUsage", ctypes.c_size_t),
        ("PrivateUsage", ctypes.c_size_t),
    ]


class FILETIME(ctypes.Structure):
    _fields_ = [
        ("dwLowDateTime", wintypes.DWORD),
        ("dwHighDateTime", wintypes.DWORD),
    ]


if sys.platform == "win32":
    kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
    psapi = ctypes.WinDLL("psapi", use_last_error=True)
    user32 = ctypes.WinDLL("user32", use_last_error=True)

    kernel32.CreateToolhelp32Snapshot.argtypes = [wintypes.DWORD, wintypes.DWORD]
    kernel32.CreateToolhelp32Snapshot.restype = wintypes.HANDLE
    kernel32.Process32FirstW.argtypes = [wintypes.HANDLE, ctypes.POINTER(PROCESSENTRY32W)]
    kernel32.Process32FirstW.restype = wintypes.BOOL
    kernel32.Process32NextW.argtypes = [wintypes.HANDLE, ctypes.POINTER(PROCESSENTRY32W)]
    kernel32.Process32NextW.restype = wintypes.BOOL
    kernel32.OpenProcess.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.DWORD]
    kernel32.OpenProcess.restype = wintypes.HANDLE
    kernel32.CloseHandle.argtypes = [wintypes.HANDLE]
    kernel32.CloseHandle.restype = wintypes.BOOL
    kernel32.GetProcessHandleCount.argtypes = [wintypes.HANDLE, ctypes.POINTER(wintypes.DWORD)]
    kernel32.GetProcessHandleCount.restype = wintypes.BOOL
    kernel32.GetProcessTimes.argtypes = [
        wintypes.HANDLE,
        ctypes.POINTER(FILETIME),
        ctypes.POINTER(FILETIME),
        ctypes.POINTER(FILETIME),
        ctypes.POINTER(FILETIME),
    ]
    kernel32.GetProcessTimes.restype = wintypes.BOOL
    kernel32.GetExitCodeProcess.argtypes = [wintypes.HANDLE, ctypes.POINTER(wintypes.DWORD)]
    kernel32.GetExitCodeProcess.restype = wintypes.BOOL

    psapi.GetProcessMemoryInfo.argtypes = [
        wintypes.HANDLE,
        ctypes.POINTER(PROCESS_MEMORY_COUNTERS_EX),
        wintypes.DWORD,
    ]
    psapi.GetProcessMemoryInfo.restype = wintypes.BOOL

    WNDENUMPROC = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    user32.EnumWindows.argtypes = [WNDENUMPROC, wintypes.LPARAM]
    user32.EnumWindows.restype = wintypes.BOOL
    user32.GetWindowThreadProcessId.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.DWORD)]
    user32.GetWindowThreadProcessId.restype = wintypes.DWORD
    user32.PostMessageW.argtypes = [wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM]
    user32.PostMessageW.restype = wintypes.BOOL


def snapshot_all_processes() -> dict[int, dict]:
    snap = kernel32.CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)
    if snap == INVALID_HANDLE_VALUE:
        raise OSError(f"CreateToolhelp32Snapshot failed: {ctypes.get_last_error()}")
    procs: dict[int, dict] = {}
    try:
        entry = PROCESSENTRY32W()
        entry.dwSize = ctypes.sizeof(PROCESSENTRY32W)
        ok = kernel32.Process32FirstW(snap, ctypes.byref(entry))
        while ok:
            procs[int(entry.th32ProcessID)] = {
                "ppid": int(entry.th32ParentProcessID),
                "exe": entry.szExeFile,
                "threads": int(entry.cntThreads),
            }
            ok = kernel32.Process32NextW(snap, ctypes.byref(entry))
    finally:
        kernel32.CloseHandle(snap)
    return procs


def query_process_metrics(pid: int) -> dict | None:
    handle = kernel32.OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ, False, pid)
    if not handle:
        handle = kernel32.OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, False, pid)
    if not handle:
        return None
    try:
        exit_code = wintypes.DWORD(0)
        if not kernel32.GetExitCodeProcess(handle, ctypes.byref(exit_code)) or exit_code.value != STILL_ACTIVE:
            return None
        ct, et, kt, ut = FILETIME(), FILETIME(), FILETIME(), FILETIME()
        creation = 0
        if kernel32.GetProcessTimes(handle, ctypes.byref(ct), ctypes.byref(et), ctypes.byref(kt), ctypes.byref(ut)):
            creation = (int(ct.dwHighDateTime) << 32) | int(ct.dwLowDateTime)
        mem = PROCESS_MEMORY_COUNTERS_EX()
        mem.cb = ctypes.sizeof(PROCESS_MEMORY_COUNTERS_EX)
        ws_kb = 0
        priv_kb = 0
        if psapi.GetProcessMemoryInfo(handle, ctypes.byref(mem), mem.cb):
            ws_kb = int(mem.WorkingSetSize) // 1024
            priv_kb = int(mem.PrivateUsage) // 1024
        hcount = wintypes.DWORD(0)
        handles = 0
        if kernel32.GetProcessHandleCount(handle, ctypes.byref(hcount)):
            handles = int(hcount.value)
        return {
            "creation_time": creation,
            "working_set_kb": ws_kb,
            "private_bytes_kb": priv_kb,
            "handle_count": handles,
        }
    finally:
        kernel32.CloseHandle(handle)


def sample_process_tree(root_pid: int, observed: set[tuple[int, int]]) -> dict:
    procs = snapshot_all_processes()
    children: dict[int, list[int]] = {}
    for pid, info in procs.items():
        children.setdefault(info["ppid"], []).append(pid)

    if root_pid not in procs:
        return {
            "process_count": 0,
            "working_set_kb": 0,
            "private_bytes_kb": 0,
            "handle_count": 0,
            "root_handle_count": 0,
            "thread_count": 0,
            "by_exe": {},
        }

    tree: list[int] = []
    stack = [root_pid]
    seen: set[int] = set()
    while stack:
        pid = stack.pop()
        if pid in seen:
            continue
        seen.add(pid)
        tree.append(pid)
        for child in children.get(pid, ()):
            if child not in seen:
                stack.append(child)

    ws_total = 0
    priv_total = 0
    handle_total = 0
    root_handles = 0
    thread_total = 0
    by_exe: dict[str, dict] = {}
    alive_count = 0

    for pid in tree:
        metrics = query_process_metrics(pid)
        if metrics is None:
            continue
        alive_count += 1
        observed.add((pid, metrics["creation_time"]))
        exe = procs[pid]["exe"]
        threads = procs[pid]["threads"]
        ws_total += metrics["working_set_kb"]
        priv_total += metrics["private_bytes_kb"]
        handle_total += metrics["handle_count"]
        thread_total += threads
        if pid == root_pid:
            root_handles = metrics["handle_count"]
        bucket = by_exe.setdefault(exe, {"count": 0, "working_set_kb": 0, "private_bytes_kb": 0, "handle_count": 0})
        bucket["count"] += 1
        bucket["working_set_kb"] += metrics["working_set_kb"]
        bucket["private_bytes_kb"] += metrics["private_bytes_kb"]
        bucket["handle_count"] += metrics["handle_count"]

    return {
        "process_count": alive_count,
        "working_set_kb": ws_total,
        "private_bytes_kb": priv_total,
        "handle_count": handle_total,
        "root_handle_count": root_handles,
        "thread_count": thread_total,
        "by_exe": by_exe,
    }


def post_wm_close_to_pid(target_pid: int) -> int:
    sent = 0

    @WNDENUMPROC
    def _cb(hwnd, _lparam):
        nonlocal sent
        pid = wintypes.DWORD(0)
        user32.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
        if int(pid.value) == target_pid:
            user32.PostMessageW(hwnd, WM_CLOSE, 0, 0)
            sent += 1
        return True

    user32.EnumWindows(_cb, 0)
    return sent


def assert_no_residual_processes(root_pid: int, observed: set[tuple[int, int]]) -> None:
    deadline = time.monotonic() + 15.0
    while time.monotonic() < deadline:
        alive = False
        for pid, creation in observed:
            metrics = query_process_metrics(pid)
            if metrics is not None and metrics["creation_time"] == creation:
                alive = True
                break
        if not alive:
            procs = snapshot_all_processes()
            if root_pid in procs:
                alive = True
            else:
                for info in procs.values():
                    if info["ppid"] == root_pid:
                        alive = True
                        break
        if not alive:
            return
        time.sleep(0.1)
    raise AssertionError(f"residual desktop/WebView2 process remained after exit of root {root_pid}")


def endpoint(url: str) -> tuple[str, int]:
    parsed = urlsplit(url)
    assert parsed.scheme == "http" and parsed.hostname == "127.0.0.1" and parsed.port
    return parsed.hostname, parsed.port


def assert_closed(url: str) -> None:
    deadline = time.monotonic() + 5.0
    while time.monotonic() < deadline:
        with socket.socket() as conn:
            conn.settimeout(0.3)
            if conn.connect_ex(endpoint(url)) != 0:
                return
        time.sleep(0.05)
    raise AssertionError(f"HTTP listener stayed open: {url}")


def http_raw(origin: str, method: str, path: str, body=None, cookie: str | None = None):
    headers = {"Origin": origin.rstrip("/")}
    if body is not None:
        headers["Content-Type"] = "application/json"
    if cookie:
        headers["Cookie"] = cookie
    data = json.dumps(body).encode("utf-8") if body is not None else None
    req = urllib.request.Request(origin.rstrip("/") + path, data=data, headers=headers, method=method)
    with urllib.request.urlopen(req, timeout=LIMIT) as res:
        set_cookie = res.headers.get("Set-Cookie", "").split(";", 1)[0]
        return res.status, res.read(), set_cookie


def http_json(origin: str, method: str, path: str, body=None, cookie: str | None = None):
    status, raw, set_cookie = http_raw(origin, method, path, body, cookie)
    return status, json.loads(raw.decode("utf-8")) if raw else None, set_cookie


def eventually(predicate, label: str, timeout: float = LIMIT):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        value = predicate()
        if value:
            return value
        time.sleep(0.03)
    raise AssertionError(f"timeout waiting for: {label}")


class DesktopProcess:
    def __init__(self, binary: Path, args: list, env: dict[str, str]):
        self.started_at = time.monotonic()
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
                item["_ts"] = time.monotonic()
                self.events.put(item)
        self.events.put({"event": "eof", "_ts": time.monotonic()})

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
        raise AssertionError(f"timeout waiting for: {label}")

    def terminate_clean(self) -> None:
        if self.process.poll() is None:
            self.process.send_signal(signal.CTRL_BREAK_EVENT)
        code = self.process.wait(timeout=15)
        assert code == 0, f"expected clean exit 0 after CTRL_BREAK_EVENT, got {code}"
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


# Pure-stdlib wire helpers (5250 / 3270 / VT / SCS printer)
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


def send_printer_record(conn: socket.socket, opcode: int, flags: int, body: bytes) -> None:
    length = len(body) + 10
    header = bytes([
        (length >> 8) & 0xFF, length & 0xFF, 0x12, 0xA0,
        0x90 if opcode == 0 else 0x00, 0x00, 0x04, flags, 0x00, opcode,
    ])
    send_eor_frame(conn, header + body)


def peer_5250(listener: socket.socket, cycles: int, results: queue.Queue) -> None:
    try:
        for _ in range(cycles):
            with listener.accept()[0] as conn:
                conn.settimeout(LIMIT)
                conn.sendall(bytes.fromhex("fffd00fffb00"))
                assert read_exact(conn, 6) == bytes.fromhex("fffb00fffd00")
                host_write_5250(conn, INITIAL_5250_SCREEN)
                reply = host_read_5250(conn)
                assert reply[:3] == bytes([1, 3, 0xF1])
                assert bytes.fromhex("c1c2") in reply and bytes.fromhex("e7e8") in reply
                assert conn.recv(1) == b"", "5250 peer did not close cleanly"
        results.put(("5250", True))
    except BaseException as err:
        results.put(("5250", err))


def peer_3270(listener: socket.socket, cycles: int, results: queue.Queue) -> None:
    try:
        for _ in range(cycles):
            with listener.accept()[0] as conn:
                conn.settimeout(LIMIT)
                conn.sendall(bytes([255, 253, 25, 255, 251, 25, 255, 253, 0, 255, 251, 0]))
                assert read_exact(conn, 12) == bytes([255, 251, 25, 255, 253, 25, 255, 251, 0, 255, 253, 0])
                send_eor_frame(conn, TN3270_SCREEN)
                reply = read_eor_frame(conn)
                assert reply[0] == 0x7D
                assert conn.recv(1) == b"", "3270 peer did not close cleanly"
        results.put(("3270", True))
    except BaseException as err:
        results.put(("3270", err))


def peer_vt(listener: socket.socket, cycles: int, results: queue.Queue) -> None:
    try:
        for _ in range(cycles):
            with listener.accept()[0] as conn:
                conn.settimeout(LIMIT)
                conn.sendall(b"\x1b[31mX\x1b[0m\r\nB")
                buf = bytearray()
                while b"hi" not in buf:
                    chunk = conn.recv(64)
                    assert chunk, "VT closed before receiving hi"
                    buf.extend(chunk)
                conn.sendall(b"OK")
                assert conn.recv(1) == b"", "VT peer did not close cleanly"
        results.put(("vt", True))
    except BaseException as err:
        results.put(("vt", err))


def peer_printer(listener: socket.socket, cycles: int, results: queue.Queue) -> None:
    try:
        for _ in range(cycles):
            with listener.accept()[0] as conn:
                conn.settimeout(LIMIT)
                conn.sendall(bytes([255, 253, 0, 255, 251, 0]))
                assert read_exact(conn, 6) == bytes([255, 251, 0, 255, 253, 0])
                status = bytearray([0x40] * 62)
                status[6:10] = bytes([0xC9, 0xF9, 0xF0, 0xF2])
                send_printer_record(conn, 0, 0, bytes(status))
                send_printer_record(conn, 1, 0, bytes([0x4C, 0x0E, 0x45, 0x41, 0x0F, 0x0C, 0xC2]))
                assert read_eor_frame(conn) == PRINTER_ACK
                send_printer_record(conn, 1, 8, b"")
                assert read_eor_frame(conn) == PRINTER_ACK
                assert conn.recv(1) == b"", "printer peer did not close cleanly"
        results.put(("printer", True))
    except BaseException as err:
        results.put(("printer", err))


def prepare_env() -> dict[str, str]:
    env = {
        k: v
        for k, v in os.environ.items()
        if not any(w in k.upper() for w in ("TS5250_STATE_KEY", "AS400", "PUB400", "SECRET"))
    }
    env["PATH"] = NO_NODE_PATH
    assert all(shutil.which(tool, path=env["PATH"]) is None for tool in ("node", "npm", "npx"))
    return env


def init_state(server_bin: Path, state_dir: Path, env: dict[str, str]) -> None:
    init = subprocess.run(
        [str(server_bin), "account-init", "--state-dir", str(state_dir), "--user", "testadmin"],
        input=(SYNTHETIC_PASSWORD + "\n").encode("ascii"),
        capture_output=True,
        env=env,
        timeout=LIMIT,
    )
    assert init.returncode == 0 and not init.stdout


def sign_in(origin: str) -> str:
    st, _, cookie = http_json(
        origin, "POST", "/api/access/sessions", {"id": "testadmin", "password": SYNTHETIC_PASSWORD}
    )
    assert st in (200, 201) and cookie
    return cookie


def exercise_5250(origin: str, cookie: str, session_id: str) -> str:
    st, opened, _ = http_json(
        origin, "POST", "/api/terminals", {"session": session_id, "selection": {"scope": "personal"}}, cookie
    )
    assert st == 202
    handle = opened["handle"]

    def _ready():
        _, r, _ = http_json(origin, "GET", f"/api/terminals/{handle}", cookie=cookie)
        view = r.get("view") or {}
        if r.get("state") == "open" and not view.get("locked") and len(view.get("fields") or []) == 2:
            return r
        return None

    snap = eventually(_ready, f"5250 {session_id} ready")
    f1, f2 = snap["view"]["fields"][0], snap["view"]["fields"][1]

    def field_edits(field, text):
        edits = [{"offset": i, "value": {"kind": "character", "character": ch}} for i, ch in enumerate(text)]
        for i in range(len(text), field["input_length"]):
            edits.append({"offset": i, "value": {"kind": "null"}})
        return {"start": field["start"], "length": field["length"], "edits": edits}

    action = {
        "type": "commit_draft",
        "fields": [field_edits(f1, "AB"), field_edits(f2, "XY")],
        "cursor": f1["start"],
        "aid": "Enter",
    }
    st, res, _ = http_json(
        origin, "POST", f"/api/terminals/{handle}/input", {"version": snap["view"]["version"], "action": action}, cookie
    )
    assert st == 200 and res.get("outcome") == "accepted"
    return handle


def exercise_3270(origin: str, cookie: str, session_id: str) -> str:
    st, opened, _ = http_json(
        origin, "POST", "/api/terminals", {"session": session_id, "selection": {"scope": "personal"}}, cookie
    )
    assert st == 202
    handle = opened["handle"]

    def ready():
        _, s, _ = http_json(origin, "GET", f"/api/terminals/{handle}", cookie=cookie)
        view = s.get("view") or {}
        return s if s.get("state") == "open" and not view.get("locked") and view.get("rows") == 24 else None

    snap = eventually(ready, "3270 ready")
    st, res, _ = http_json(
        origin, "POST", f"/api/terminals/{handle}/input",
        {"version": snap["view"]["version"], "action": {"type": "text", "text": "B"}}, cookie,
    )
    assert st == 200
    st, res, _ = http_json(
        origin, "POST", f"/api/terminals/{handle}/input",
        {"version": res["next"]["view"]["version"], "action": {"type": "aid", "key": "Enter"}}, cookie,
    )
    assert st == 200
    return handle


def exercise_vt(origin: str, cookie: str, session_id: str) -> str:
    st, opened, _ = http_json(
        origin, "POST", "/api/terminals", {"session": session_id, "selection": {"scope": "personal"}}, cookie
    )
    assert st == 202
    handle = opened["handle"]

    def ready():
        _, s, _ = http_json(origin, "GET", f"/api/terminals/{handle}", cookie=cookie)
        view = s.get("view") or {}
        cells = view.get("cells") or []
        return s if s.get("state") == "open" and cells and cells[0][0] == "X" else None

    snap = eventually(ready, "VT ready")
    st, res, _ = http_json(
        origin, "POST", f"/api/terminals/{handle}/input",
        {"version": snap["view"]["input_version"], "action": {"type": "text", "text": "hi"}}, cookie,
    )
    assert st == 200
    st, res, _ = http_json(
        origin, "POST", f"/api/terminals/{handle}/input",
        {"version": res["next"]["view"]["version"], "action": {"type": "resize", "rows": 26, "columns": 82}}, cookie,
    )
    assert st == 200
    return handle


def exercise_printer(origin: str, cookie: str, session_id: str) -> str:
    st, opened, _ = http_json(
        origin, "POST", "/api/printers", {"session": session_id, "selection": {"scope": "personal"}}, cookie
    )
    assert st == 202
    handle = opened["handle"]

    def awaiting():
        _, s, _ = http_json(origin, "GET", f"/api/printers/{handle}", cookie=cookie)
        jobs = s.get("jobs") or []
        return s if s.get("state") == "waiting_for_output" and jobs and jobs[0].get("judgment") == "awaiting" else None

    eventually(awaiting, "printer awaiting")
    st, prev, _ = http_raw(origin, "GET", f"/api/printers/{handle}/jobs/1/preview", cookie=cookie)
    assert st == 200 and "一".encode("utf-8") in prev
    st, file_body, _ = http_raw(origin, "GET", f"/api/printers/{handle}/jobs/1/file", cookie=cookie)
    assert st == 200 and file_body == prev
    st, dec, _ = http_json(origin, "POST", f"/api/printers/{handle}/jobs/1/decision", {"decision": "written"}, cookie)
    assert st == 200 and dec.get("accepted") is True
    return handle


def run_idle_round(desktop_bin: Path, server_bin: Path, web_root: Path) -> dict:
    with tempfile.TemporaryDirectory(prefix="ts5250-win-bench-idle-") as temp_dir:
        temp = Path(temp_dir)
        env = prepare_env()
        state = temp / "state"
        init_state(server_bin, state, env)
        observed: set[tuple[int, int]] = set()
        d = DesktopProcess(desktop_bin, ["--web-root", web_root, "--accounts", "--state-dir", state, "--smoke-test"], env)
        try:
            srv = d.wait_event(lambda e: e.get("event") == "server-ready", "server-ready")
            origin = srv["url"]
            d.wait_event(lambda e: e.get("event") == "vue-ready" and e.get("vue") is True and e.get("health") is True, "vue-ready")
            ui = d.wait_event(lambda e: e.get("event") == "vue-ui" and e.get("role") == "guest", "guest vue-ui")
            server_ready_ms = round((srv["_ts"] - d.started_at) * 1000)
            ui_ready_ms = round((ui["_ts"] - d.started_at) * 1000)
            after_ready = sample_process_tree(d.process.pid, observed)
            time.sleep(5)
            after_idle_5s = sample_process_tree(d.process.pid, observed)
            d.terminate_clean()
            assert_closed(origin)
            assert_no_residual_processes(d.process.pid, observed)
            return {
                "server_ready_ms": server_ready_ms,
                "ui_ready_ms": ui_ready_ms,
                "after_ready": after_ready,
                "after_idle_5s": after_idle_5s,
                "residual_processes": 0,
            }
        finally:
            d.close()


def run_active_round(desktop_bin: Path, server_bin: Path, web_root: Path) -> dict:
    with tempfile.TemporaryDirectory(prefix="ts5250-win-bench-active-") as temp_dir, \
            socket.socket() as l5250, socket.socket() as lprt:
        temp = Path(temp_dir)
        env = prepare_env()
        state = temp / "state"
        init_state(server_bin, state, env)
        for sock in (l5250, lprt):
            sock.bind(("127.0.0.1", 0))
            sock.listen(2)
            sock.settimeout(LIMIT)
        results: queue.Queue = queue.Queue()
        threads = [
            threading.Thread(target=peer_5250, args=(l5250, 1, results), daemon=True),
            threading.Thread(target=peer_printer, args=(lprt, 1, results), daemon=True),
        ]
        for t in threads:
            t.start()
        observed: set[tuple[int, int]] = set()
        d = DesktopProcess(desktop_bin, ["--web-root", web_root, "--accounts", "--state-dir", state, "--smoke-test"], env)
        try:
            origin = d.wait_event(lambda e: e.get("event") == "server-ready", "server-ready")["url"]
            d.wait_event(lambda e: e.get("event") == "vue-ready" and e.get("vue") is True and e.get("health") is True, "vue-ready")
            d.wait_event(lambda e: e.get("event") == "vue-ui" and e.get("role") == "guest", "guest vue-ui")
            cookie = sign_in(origin)
            _, cur, _ = http_json(origin, "GET", "/api/settings?scope=personal", cookie=cookie)
            cfg = {
                "systems": [
                    {"id": "s5250", "label": "5250", "endpoint": {"host": "127.0.0.1", "port": l5250.getsockname()[1], "security": "plaintext"}},
                    {"id": "sprt", "label": "Printer", "endpoint": {"host": "127.0.0.1", "port": lprt.getsockname()[1], "security": "plaintext"}},
                ],
                "sessions": [
                    {"id": "d5250", "label": "5250", "system": "s5250", "kind": "display", "ccsid": 37},
                    {"id": "p5250", "label": "Printer", "system": "sprt", "kind": "printer", "ccsid": 939,
                     "printer_options": {"output_mode": "confirm"}},
                ],
            }
            st, _, _ = http_json(origin, "PUT", "/api/settings?scope=personal",
                                 {"version": cur["version"], "configuration": cfg}, cookie)
            assert st == 200
            h5250 = exercise_5250(origin, cookie, "d5250")
            hprt = exercise_printer(origin, cookie, "p5250")
            during_active = sample_process_tree(d.process.pid, observed)
            assert http_json(origin, "DELETE", f"/api/terminals/{h5250}", cookie=cookie)[0] == 200
            assert http_json(origin, "DELETE", f"/api/printers/{hprt}", cookie=cookie)[0] == 200
            assert http_raw(origin, "DELETE", "/api/access/sessions/current", cookie=cookie)[0] == 204
            time.sleep(2)
            after_logout = sample_process_tree(d.process.pid, observed)
            for _ in range(2):
                name, outcome = results.get(timeout=LIMIT)
                if isinstance(outcome, BaseException):
                    raise RuntimeError(f"peer {name} failed: {outcome}") from outcome
            for t in threads:
                t.join(timeout=2)
                assert not t.is_alive()
            d.terminate_clean()
            assert_closed(origin)
            assert_no_residual_processes(d.process.pid, observed)
            return {
                "during_active": during_active,
                "after_logout": after_logout,
                "all_peers_eof": True,
                "residual_processes": 0,
            }
        finally:
            d.close()


def run_long_run_round(desktop_bin: Path, server_bin: Path, web_root: Path, cycles: int = 5) -> dict:
    with tempfile.TemporaryDirectory(prefix="ts5250-win-bench-longrun-") as temp_dir, \
            socket.socket() as l5250, socket.socket() as l3270, socket.socket() as lvt, socket.socket() as lprt:
        temp = Path(temp_dir)
        env = prepare_env()
        state = temp / "state"
        init_state(server_bin, state, env)
        for sock in (l5250, l3270, lvt, lprt):
            sock.bind(("127.0.0.1", 0))
            sock.listen(4)
            sock.settimeout(LIMIT)
        results: queue.Queue = queue.Queue()
        threads = [
            threading.Thread(target=peer_5250, args=(l5250, cycles, results), daemon=True),
            threading.Thread(target=peer_3270, args=(l3270, cycles, results), daemon=True),
            threading.Thread(target=peer_vt, args=(lvt, cycles, results), daemon=True),
            threading.Thread(target=peer_printer, args=(lprt, cycles, results), daemon=True),
        ]
        for t in threads:
            t.start()
        observed: set[tuple[int, int]] = set()
        d = DesktopProcess(desktop_bin, ["--web-root", web_root, "--accounts", "--state-dir", state, "--smoke-test"], env)
        try:
            origin = d.wait_event(lambda e: e.get("event") == "server-ready", "server-ready")["url"]
            d.wait_event(lambda e: e.get("event") == "vue-ready" and e.get("vue") is True and e.get("health") is True, "vue-ready")
            d.wait_event(lambda e: e.get("event") == "vue-ui" and e.get("role") == "guest", "guest vue-ui")
            cookie = sign_in(origin)
            _, cur, _ = http_json(origin, "GET", "/api/settings?scope=personal", cookie=cookie)
            cfg = {
                "systems": [
                    {"id": "s5250", "label": "5250", "endpoint": {"host": "127.0.0.1", "port": l5250.getsockname()[1], "security": "plaintext"}},
                    {"id": "s3270", "label": "3270", "endpoint": {"host": "127.0.0.1", "port": l3270.getsockname()[1], "security": "plaintext"}},
                    {"id": "svt", "label": "VT", "endpoint": {"host": "127.0.0.1", "port": lvt.getsockname()[1], "security": "plaintext"}},
                    {"id": "sprt", "label": "Printer", "endpoint": {"host": "127.0.0.1", "port": lprt.getsockname()[1], "security": "plaintext"}},
                ],
                "sessions": [
                    {"id": "d5250", "label": "5250", "system": "s5250", "kind": "display", "ccsid": 37},
                    {"id": "d3270", "label": "3270", "system": "s3270", "kind": "tn3270"},
                    {"id": "dvt", "label": "VT", "system": "svt", "kind": "vt"},
                    {"id": "p5250", "label": "Printer", "system": "sprt", "kind": "printer", "ccsid": 939,
                     "printer_options": {"output_mode": "confirm"}},
                ],
            }
            st, _, _ = http_json(origin, "PUT", "/api/settings?scope=personal",
                                 {"version": cur["version"], "configuration": cfg}, cookie)
            assert st == 200
            baseline = sample_process_tree(d.process.pid, observed)
            cycle_samples = []
            for _ in range(cycles):
                h5250 = exercise_5250(origin, cookie, "d5250")
                h3270 = exercise_3270(origin, cookie, "d3270")
                hvt = exercise_vt(origin, cookie, "dvt")
                hprt = exercise_printer(origin, cookie, "p5250")
                assert http_json(origin, "DELETE", f"/api/terminals/{h5250}", cookie=cookie)[0] == 200
                assert http_json(origin, "DELETE", f"/api/terminals/{h3270}", cookie=cookie)[0] == 200
                assert http_json(origin, "DELETE", f"/api/terminals/{hvt}", cookie=cookie)[0] == 200
                assert http_json(origin, "DELETE", f"/api/printers/{hprt}", cookie=cookie)[0] == 200
                cycle_samples.append(sample_process_tree(d.process.pid, observed))
            assert http_raw(origin, "DELETE", "/api/access/sessions/current", cookie=cookie)[0] == 204
            time.sleep(5)
            after_settle_5s = sample_process_tree(d.process.pid, observed)
            root_delta_cycles = cycle_samples[-1]["root_handle_count"] - cycle_samples[0]["root_handle_count"]
            root_delta_settle = after_settle_5s["root_handle_count"] - baseline["root_handle_count"]
            assert root_delta_cycles <= 64, (
                f"root handle growth across cycles: c1={cycle_samples[0]['root_handle_count']} "
                f"cN={cycle_samples[-1]['root_handle_count']}"
            )
            assert root_delta_settle <= 64, (
                f"root handle leak after settle: baseline={baseline['root_handle_count']} "
                f"settle={after_settle_5s['root_handle_count']}"
            )
            for _ in range(4):
                name, outcome = results.get(timeout=LIMIT)
                if isinstance(outcome, BaseException):
                    raise RuntimeError(f"peer {name} failed: {outcome}") from outcome
            for t in threads:
                t.join(timeout=2)
                assert not t.is_alive()
            d.terminate_clean()
            assert_closed(origin)
            assert_no_residual_processes(d.process.pid, observed)
            return {
                "sessions_completed": cycles * 4,
                "baseline": baseline,
                "cycle_1": cycle_samples[0],
                "cycle_last": cycle_samples[-1],
                "after_settle_5s": after_settle_5s,
                "root_handle_delta_cycles": root_delta_cycles,
                "root_handle_delta_settle_vs_baseline": root_delta_settle,
                "all_peers_eof": True,
                "residual_processes": 0,
            }
        finally:
            d.close()


def sha256_file(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main() -> int:
    if sys.platform != "win32":
        raise SystemExit("Windows only")
    default_target = Path(tempfile.gettempdir()) / "rs5250-win-target" / "debug"
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--desktop", type=Path, default=default_target / "ts5250-desktop.exe")
    parser.add_argument("--server", type=Path, default=default_target / "ts5250-server.exe")
    parser.add_argument("--web-root", type=Path, default=ROOT / "ui" / "dist")
    parser.add_argument("--idle-rounds", type=int, default=3)
    parser.add_argument("--active-rounds", type=int, default=2)
    parser.add_argument("--long-run-rounds", type=int, default=2)
    parser.add_argument("--long-run-cycles", type=int, default=5)
    args = parser.parse_args()

    desktop_bin = args.desktop.resolve()
    server_bin = args.server.resolve()
    web_root = args.web_root.resolve()

    idle = [run_idle_round(desktop_bin, server_bin, web_root) for _ in range(args.idle_rounds)]
    active = [run_active_round(desktop_bin, server_bin, web_root) for _ in range(args.active_rounds)]
    long_run = [
        run_long_run_round(desktop_bin, server_bin, web_root, args.long_run_cycles)
        for _ in range(args.long_run_rounds)
    ]

    report = {
        "environment": {
            "os": "windows",
            "version": platform.version(),
            "release": platform.release(),
            "arch": platform.machine(),
            "cpus": os.cpu_count(),
            "binary_profile": "release" if "release" in str(desktop_bin).lower() else "debug",
            "desktop_exe_sha256": sha256_file(desktop_bin),
            "server_exe_sha256": sha256_file(server_bin),
            "no_node_path": True,
            "renderer": "windows-webview2",
        },
        "idle": {
            "rounds": idle,
            "median_server_ready_ms": statistics.median(r["server_ready_ms"] for r in idle),
            "median_ui_ready_ms": statistics.median(r["ui_ready_ms"] for r in idle),
            "max_idle_working_set_kb": max(r["after_idle_5s"]["working_set_kb"] for r in idle),
            "max_idle_private_bytes_kb": max(r["after_idle_5s"]["private_bytes_kb"] for r in idle),
        },
        "active": {
            "rounds": active,
            "max_active_working_set_kb": max(r["during_active"]["working_set_kb"] for r in active),
            "max_active_private_bytes_kb": max(r["during_active"]["private_bytes_kb"] for r in active),
        },
        "long_run": {
            "rounds": long_run,
            "max_settle_working_set_kb": max(r["after_settle_5s"]["working_set_kb"] for r in long_run),
            "max_settle_private_bytes_kb": max(r["after_settle_5s"]["private_bytes_kb"] for r in long_run),
            "max_root_handle_delta_cycles": max(r["root_handle_delta_cycles"] for r in long_run),
            "max_root_handle_delta_settle_vs_baseline": max(
                r["root_handle_delta_settle_vs_baseline"] for r in long_run
            ),
        },
    }
    print(json.dumps(report, indent=2), flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
