#!/usr/bin/env python3
"""Real Windows 11 WebView2 + Win32 GetSaveFileNameW E2E smoke for ts5250-desktop (T5.save-dialog-windows).

Runs unmodified `ts5250-desktop.exe` under a Node-free PATH (without `--fixture-downloads`),
sends trusted keyboard input via WebView2 CDP `Input.dispatchKeyEvent` (works reliably even
when the Windows desktop session has no foreground lock), and drives the real OS Win32 Save
dialog (`#32770` / "保存先を選択") across all 3 paths:
  1. Cancel (`IDCANCEL`) -> existing.txt preserved byte-for-byte, no clobber, input focus returns
  2. Confirm (`IDOK`) -> saved.txt written with expected content, input focus returns
  3. Failure (`readonly.txt` FILE_ATTRIBUTE_READONLY) -> readonly.txt preserved byte-for-byte,
     fixed Japanese failure message without real path/username, input focus returns
"""
from __future__ import annotations

import argparse
import base64
import ctypes
from ctypes import wintypes
import hashlib
import json
import os
from pathlib import Path
import queue
import shutil
import signal
import socket
import stat
import struct
import subprocess
import sys
import tempfile
import threading
import time
from urllib.parse import urlsplit
from urllib.request import urlopen

if sys.platform != "win32":
    raise SystemExit("scripts/save-dialog-windows-smoke.py must be run on native Windows Python")

sys.stdout.reconfigure(encoding="utf-8", errors="replace")
sys.stderr.reconfigure(encoding="utf-8", errors="replace")

user32 = ctypes.windll.user32

WM_COMMAND = 0x0111
WM_SETTEXT = 0x000C
WM_GETTEXT = 0x000D
WM_GETTEXTLENGTH = 0x000E
BM_CLICK = 0x00F5
IDOK = 1
IDCANCEL = 2

WNDENUMPROC = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)

user32.EnumWindows.argtypes = [WNDENUMPROC, wintypes.LPARAM]
user32.EnumWindows.restype = wintypes.BOOL
user32.EnumChildWindows.argtypes = [wintypes.HWND, WNDENUMPROC, wintypes.LPARAM]
user32.EnumChildWindows.restype = wintypes.BOOL
user32.GetWindowThreadProcessId.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.DWORD)]
user32.GetWindowThreadProcessId.restype = wintypes.DWORD
user32.GetWindowTextW.argtypes = [wintypes.HWND, wintypes.LPWSTR, ctypes.c_int]
user32.GetWindowTextW.restype = ctypes.c_int
user32.GetClassNameW.argtypes = [wintypes.HWND, wintypes.LPWSTR, ctypes.c_int]
user32.GetClassNameW.restype = ctypes.c_int
user32.IsWindowVisible.argtypes = [wintypes.HWND]
user32.IsWindowVisible.restype = wintypes.BOOL
user32.IsWindow.argtypes = [wintypes.HWND]
user32.IsWindow.restype = wintypes.BOOL
user32.SendMessageW.argtypes = [wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM]
user32.SendMessageW.restype = ctypes.c_ssize_t
user32.PostMessageW.argtypes = [wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM]
user32.PostMessageW.restype = wintypes.BOOL
user32.GetDlgCtrlID.argtypes = [wintypes.HWND]
user32.GetDlgCtrlID.restype = ctypes.c_int
user32.GetDlgItem.argtypes = [wintypes.HWND, ctypes.c_int]
user32.GetDlgItem.restype = wintypes.HWND
user32.GetParent.argtypes = [wintypes.HWND]
user32.GetParent.restype = wintypes.HWND


def get_window_text(hwnd: int) -> str:
    buf = ctypes.create_unicode_buffer(512)
    user32.GetWindowTextW(hwnd, buf, len(buf))
    return buf.value


def get_class_name(hwnd: int) -> str:
    buf = ctypes.create_unicode_buffer(256)
    user32.GetClassNameW(hwnd, buf, len(buf))
    return buf.value


def get_control_text(hwnd: int) -> str:
    length = user32.SendMessageW(hwnd, WM_GETTEXTLENGTH, 0, 0)
    if length <= 0:
        return ""
    buf = ctypes.create_unicode_buffer(length + 2)
    user32.SendMessageW(hwnd, WM_GETTEXT, length + 1, ctypes.addressof(buf))
    return buf.value


def enum_pid_windows(pid: int) -> list[tuple[int, str, str]]:
    found: list[tuple[int, str, str]] = []

    def cb(hwnd: int, _lparam: int) -> bool:
        if not user32.IsWindowVisible(hwnd):
            return True
        win_pid = wintypes.DWORD(0)
        user32.GetWindowThreadProcessId(hwnd, ctypes.byref(win_pid))
        if win_pid.value == pid:
            found.append((hwnd, get_class_name(hwnd), get_window_text(hwnd)))
        return True

    user32.EnumWindows(WNDENUMPROC(cb), 0)
    return found


def wait_window(pid: int, title_needle: str, class_name: str | None = None, timeout: float = 15.0) -> int:
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        for hwnd, cls, title in enum_pid_windows(pid):
            if class_name is not None and cls != class_name:
                continue
            if title_needle in title:
                return hwnd
        time.sleep(0.05)
    raise RuntimeError(
        f"Timed out waiting for window title={title_needle!r} class={class_name!r}; "
        f"visible={enum_pid_windows(pid)!r}"
    )


def wait_window_closed(hwnd: int, timeout: float = 10.0) -> None:
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if not user32.IsWindow(hwnd) or not user32.IsWindowVisible(hwnd):
            return
        time.sleep(0.05)
    raise RuntimeError(f"Dialog window {hwnd:#x} did not close within {timeout}s")


def find_filename_edit(dlg_hwnd: int, expected_default: str) -> int:
    edits: list[tuple[int, str, str, int]] = []

    def cb(child: int, _lparam: int) -> bool:
        if get_class_name(child) == "Edit":
            parent_cls = get_class_name(user32.GetParent(child))
            ctrl_id = user32.GetDlgCtrlID(child)
            txt = get_control_text(child)
            edits.append((child, parent_cls, txt, ctrl_id))
        return True

    user32.EnumChildWindows(dlg_hwnd, WNDENUMPROC(cb), 0)
    for hwnd, _pcls, txt, _cid in edits:
        if expected_default and expected_default.lower() in txt.lower():
            return hwnd
    for hwnd, pcls, _txt, _cid in edits:
        if pcls == "ComboBox":
            return hwnd
    raise RuntimeError(f"Could not find File Name Edit control in dialog; edits={edits!r}")


def drive_save_dialog(dlg_hwnd: int, expected_default: str, target_path: Path, confirm: bool) -> None:
    time.sleep(0.15)
    edit_hwnd = find_filename_edit(dlg_hwnd, expected_default)
    path_buf = ctypes.create_unicode_buffer(str(target_path))
    user32.SendMessageW(edit_hwnd, WM_SETTEXT, 0, ctypes.addressof(path_buf))
    time.sleep(0.1)
    if confirm:
        ok_btn = user32.GetDlgItem(dlg_hwnd, IDOK)
        if ok_btn:
            user32.PostMessageW(ok_btn, BM_CLICK, 0, 0)
        else:
            user32.PostMessageW(dlg_hwnd, WM_COMMAND, IDOK, 0)
    else:
        cancel_btn = user32.GetDlgItem(dlg_hwnd, IDCANCEL)
        if cancel_btn:
            user32.PostMessageW(cancel_btn, BM_CLICK, 0, 0)
        else:
            user32.PostMessageW(dlg_hwnd, WM_COMMAND, IDCANCEL, 0)
    wait_window_closed(dlg_hwnd, timeout=10.0)


class _StdlibWebSocket:
    _GUID = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11"

    def __init__(self, url: str, timeout: float = 15.0) -> None:
        parsed = urlsplit(url)
        host = parsed.hostname or "127.0.0.1"
        port = parsed.port or 80
        path = parsed.path or "/"
        if parsed.query:
            path = f"{path}?{parsed.query}"
        self._sock = socket.create_connection((host, port), timeout=timeout)
        self._sock.settimeout(timeout)
        key = base64.b64encode(os.urandom(16)).decode("ascii")
        req = (
            f"GET {path} HTTP/1.1\r\n"
            f"Host: {host}:{port}\r\n"
            f"Upgrade: websocket\r\n"
            f"Connection: Upgrade\r\n"
            f"Sec-WebSocket-Key: {key}\r\n"
            f"Sec-WebSocket-Version: 13\r\n\r\n"
        ).encode("ascii")
        self._sock.sendall(req)
        self._buf = bytearray()
        while b"\r\n\r\n" not in self._buf:
            chunk = self._sock.recv(4096)
            if not chunk:
                raise ConnectionError("WebSocket handshake closed")
            self._buf.extend(chunk)
        sep = self._buf.index(b"\r\n\r\n")
        head = bytes(self._buf[:sep]).decode("latin-1")
        del self._buf[: sep + 4]
        lines = head.split("\r\n")
        if lines[0].split()[1] != "101":
            raise ConnectionError(f"WebSocket upgrade rejected: {lines[0]}")
        expected = base64.b64encode(hashlib.sha1((key + self._GUID).encode("ascii")).digest()).decode("ascii")
        headers = {k.strip().lower(): v.strip() for line in lines[1:] if ":" in line for k, v in [line.split(":", 1)]}
        if headers.get("sec-websocket-accept") != expected:
            raise ConnectionError("WebSocket accept mismatch")

    def _read_exact(self, n: int) -> bytes:
        while len(self._buf) < n:
            chunk = self._sock.recv(max(4096, n - len(self._buf)))
            if not chunk:
                raise ConnectionError("WebSocket closed")
            self._buf.extend(chunk)
        out = bytes(self._buf[:n])
        del self._buf[:n]
        return out

    def _send_frame(self, opcode: int, payload: bytes) -> None:
        mask = os.urandom(4)
        header = bytearray([0x80 | opcode])
        n = len(payload)
        if n < 126:
            header.append(0x80 | n)
        elif n < 65536:
            header.append(0x80 | 126)
            header.extend(struct.pack("!H", n))
        else:
            header.append(0x80 | 127)
            header.extend(struct.pack("!Q", n))
        header.extend(mask)
        masked = bytes(b ^ mask[i & 3] for i, b in enumerate(payload))
        self._sock.sendall(bytes(header) + masked)

    def send_text(self, text: str) -> None:
        self._send_frame(0x1, text.encode("utf-8"))

    def recv_text(self) -> str:
        chunks: list[bytes] = []
        while True:
            h = self._read_exact(2)
            fin = (h[0] & 0x80) != 0
            opcode = h[0] & 0x0F
            masked = (h[1] & 0x80) != 0
            length = h[1] & 0x7F
            if length == 126:
                length = struct.unpack("!H", self._read_exact(2))[0]
            elif length == 127:
                length = struct.unpack("!Q", self._read_exact(8))[0]
            mask = self._read_exact(4) if masked else None
            payload = self._read_exact(length)
            if mask is not None:
                payload = bytes(b ^ mask[i & 3] for i, b in enumerate(payload))
            if opcode == 0x8:
                raise ConnectionError("WebSocket closed by peer")
            if opcode == 0x9:
                self._send_frame(0xA, payload)
                continue
            if opcode == 0xA:
                continue
            chunks.append(payload)
            if fin:
                return b"".join(chunks).decode("utf-8", errors="replace")

    def close(self) -> None:
        try:
            self._send_frame(0x8, b"")
        except Exception:
            pass
        try:
            self._sock.close()
        except Exception:
            pass


class CdpClient:
    def __init__(self, ws_url: str) -> None:
        self.ws = _StdlibWebSocket(ws_url, timeout=15.0)
        self._next_id = 1

    def call(self, method: str, params: dict | None = None) -> dict:
        cid = self._next_id
        self._next_id += 1
        self.ws.send_text(json.dumps({"id": cid, "method": method, "params": params or {}}))
        while True:
            msg = json.loads(self.ws.recv_text())
            if msg.get("id") == cid:
                if "error" in msg:
                    raise RuntimeError(f"CDP {method} error: {msg['error']!r}")
                return msg.get("result", {})

    def send_ctrl_digit(self, digit: str) -> None:
        vk = ord(digit)
        self.call(
            "Input.dispatchKeyEvent",
            {
                "type": "rawKeyDown",
                "modifiers": 2,  # Ctrl
                "key": digit,
                "code": f"Digit{digit}",
                "windowsVirtualKeyCode": vk,
                "nativeVirtualKeyCode": vk,
            },
        )
        self.call(
            "Input.dispatchKeyEvent",
            {
                "type": "keyUp",
                "modifiers": 2,
                "key": digit,
                "code": f"Digit{digit}",
                "windowsVirtualKeyCode": vk,
                "nativeVirtualKeyCode": vk,
            },
        )

    def type_ascii(self, text: str) -> None:
        for ch in text:
            vk = ord(ch.upper())
            self.call(
                "Input.dispatchKeyEvent",
                {
                    "type": "keyDown",
                    "key": ch,
                    "code": f"Key{ch.upper()}",
                    "text": ch,
                    "unmodifiedText": ch,
                    "windowsVirtualKeyCode": vk,
                    "nativeVirtualKeyCode": vk,
                },
            )
            self.call(
                "Input.dispatchKeyEvent",
                {
                    "type": "keyUp",
                    "key": ch,
                    "code": f"Key{ch.upper()}",
                    "windowsVirtualKeyCode": vk,
                    "nativeVirtualKeyCode": vk,
                },
            )

    def close(self) -> None:
        self.ws.close()


def reserve_free_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def wait_cdp_ws(port: int, timeout: float = 20.0) -> str:
    deadline = time.monotonic() + timeout
    url = f"http://127.0.0.1:{port}/json/list"
    while time.monotonic() < deadline:
        try:
            with urlopen(url, timeout=2.0) as resp:
                targets = json.loads(resp.read().decode("utf-8"))
            for t in targets:
                if t.get("type") == "page" and "127.0.0.1" in t.get("url", "") and t.get("webSocketDebuggerUrl"):
                    return t["webSocketDebuggerUrl"]
        except Exception:
            pass
        time.sleep(0.1)
    raise RuntimeError(f"Timed out waiting for WebView2 CDP page target on port {port}")


HTML_FIXTURE = """<!doctype html>
<html lang="ja">
<head><meta charset="utf-8"><title>ts5250-save-dialog-fixture</title></head>
<body>
  <main>
    <input id="term-input" type="text" autofocus style="width:400px;height:40px;" />
    <div id="status"></div>
  </main>
  <script src="/assets/app.js"></script>
</body>
</html>
"""

APP_JS_FIXTURE = """
const input = document.getElementById('term-input');
const events = [];
input.focus();
setTimeout(() => {
  document.title = 'TS5250_PROBE:' + JSON.stringify({ event: 'status-visible' });
}, 300);
window.addEventListener('ts5250:save-dialog', (ev) => {
  events.push({ status: ev.detail?.status, message: ev.detail?.message });
  document.getElementById('status').textContent = JSON.stringify(ev.detail);
});
function triggerDownload(filename, content) {
  const blob = new Blob([content], { type: 'text/plain;charset=utf-8' });
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 5000);
}
window.addEventListener('keydown', (ev) => {
  if (ev.ctrlKey && ev.key === '1') {
    ev.preventDefault();
    triggerDownload('existing.txt', 'SHOULD-NOT-OVERWRITE');
  } else if (ev.ctrlKey && ev.key === '2') {
    ev.preventDefault();
    triggerDownload('saved.txt', 'PAYLOAD:' + input.value);
  } else if (ev.ctrlKey && ev.key === '3') {
    ev.preventDefault();
    triggerDownload('readonly.txt', 'SHOULD-FAIL-READONLY');
  } else if (ev.ctrlKey && ev.key === '4') {
    ev.preventDefault();
    triggerDownload('report.json', JSON.stringify({
      inputValue: input.value,
      activeId: document.activeElement?.id || '',
      events
    }));
  }
});
"""


def build_node_free_env(cdp_port: int) -> dict[str, str]:
    sys_root = os.environ.get("SystemRoot", r"C:\Windows")
    node_free_path = os.pathsep.join([
        os.path.join(sys_root, "System32"),
        sys_root,
        os.path.join(sys_root, "System32", "Wbem"),
    ])
    for forbidden in ("node", "npm", "npx", "bun"):
        if shutil.which(forbidden, path=node_free_path) is not None:
            raise RuntimeError(f"forbidden runtime {forbidden!r} found in Node-free PATH")
    env = {}
    for key in (
        "SystemRoot",
        "SYSTEMDRIVE",
        "COMSPEC",
        "TEMP",
        "TMP",
        "USERPROFILE",
        "APPDATA",
        "LOCALAPPDATA",
        "HOMEDRIVE",
        "HOMEPATH",
        "USERNAME",
    ):
        if key in os.environ:
            env[key] = os.environ[key]
    env["PATH"] = node_free_path
    env["WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS"] = f"--remote-debugging-port={cdp_port}"
    return env


def run_round(desktop_bin: Path, round_idx: int) -> dict:
    base = Path(tempfile.mkdtemp(prefix=f"rs5250-save-dlg-win-r{round_idx}-"))
    web_root = base / "web"
    state_dir = base / "state"
    save_dir = base / "downloads"
    web_root.mkdir()
    (web_root / "assets").mkdir()
    save_dir.mkdir()
    (web_root / "index.html").write_text(HTML_FIXTURE, encoding="utf-8")
    (web_root / "assets" / "app.js").write_text(APP_JS_FIXTURE, encoding="utf-8")

    existing_bytes = b"EXISTING-ORIGINAL-BYTES-WIN-999"
    readonly_bytes = b"READONLY-ORIGINAL-BYTES-WIN-888"
    existing_file = save_dir / "existing.txt"
    readonly_file = save_dir / "readonly.txt"
    saved_file = save_dir / "saved.txt"
    report_file = save_dir / "report.json"

    existing_file.write_bytes(existing_bytes)
    readonly_file.write_bytes(readonly_bytes)
    # Deny write via NTFS ACL rather than FILE_ATTRIBUTE_READONLY so Explorer's GetSaveFileNameW
    # returns the chosen path to ts5250-desktop.exe and exercises check_destination_writable().
    subprocess.run(
        ["icacls", str(readonly_file), "/deny", "*S-1-1-0:(WD,AD)"],
        check=True,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )

    cdp_port = reserve_free_port()
    env = build_node_free_env(cdp_port)
    proc = subprocess.Popen(
        [
            str(desktop_bin),
            "--web-root",
            str(web_root),
            "--state-dir",
            str(state_dir),
            "--smoke-test",
        ],
        cwd=str(save_dir),
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        encoding="utf-8",
        errors="replace",
        creationflags=subprocess.CREATE_NEW_PROCESS_GROUP,
    )

    events_q: queue.Queue[dict] = queue.Queue()
    stderr_lines: list[str] = []

    def read_stdout() -> None:
        assert proc.stdout is not None
        for line in proc.stdout:
            s = line.strip()
            if not s:
                continue
            try:
                events_q.put(json.loads(s))
            except json.JSONDecodeError:
                pass

    def read_stderr() -> None:
        assert proc.stderr is not None
        for line in proc.stderr:
            stderr_lines.append(line.rstrip())

    threading.Thread(target=read_stdout, daemon=True).start()
    threading.Thread(target=read_stderr, daemon=True).start()

    def wait_event(event_name: str, expected_status: str | None = None, timeout: float = 15.0) -> dict:
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            try:
                ev = events_q.get(timeout=0.1)
            except queue.Empty:
                if proc.poll() is not None:
                    raise RuntimeError(
                        f"desktop exited early ({proc.returncode}); stderr={stderr_lines[-5:]!r}"
                    )
                continue
            if ev.get("event") == event_name:
                if expected_status is None or ev.get("status") == expected_status:
                    return ev
                raise RuntimeError(f"unexpected status for {event_name}: {ev!r}")
        raise RuntimeError(f"Timed out waiting for event {event_name!r} (status={expected_status!r})")

    cdp: CdpClient | None = None
    try:
        wait_event("server-ready", timeout=20.0)
        wait_event("status-visible", timeout=20.0)
        wait_window(proc.pid, "ts5250", timeout=15.0)
        ws_url = wait_cdp_ws(cdp_port, timeout=20.0)
        cdp = CdpClient(ws_url)
        cdp.call("Page.bringToFront")
        time.sleep(0.2)

        # 1. Cancel on existing.txt
        cdp.send_ctrl_digit("1")
        dlg = wait_window(proc.pid, "保存先を選択", class_name="#32770", timeout=12.0)
        drive_save_dialog(dlg, "existing.txt", existing_file, confirm=False)
        wait_event("save-dialog", expected_status="cancelled", timeout=10.0)
        assert existing_file.read_bytes() == existing_bytes, "existing.txt was modified on cancel"
        time.sleep(0.25)
        cdp.type_ascii("AB")

        # 2. Confirm on saved.txt
        cdp.send_ctrl_digit("2")
        dlg = wait_window(proc.pid, "保存先を選択", class_name="#32770", timeout=12.0)
        drive_save_dialog(dlg, "saved.txt", saved_file, confirm=True)
        wait_event("save-dialog", expected_status="saved", timeout=12.0)
        assert saved_file.is_file(), "saved.txt was not created"
        saved_text = saved_file.read_text(encoding="utf-8")
        assert saved_text == "PAYLOAD:AB", f"unexpected saved.txt content: {saved_text!r}"
        time.sleep(0.25)
        cdp.type_ascii("CD")

        # 3. Failure on readonly.txt
        cdp.send_ctrl_digit("3")
        dlg = wait_window(proc.pid, "保存先を選択", class_name="#32770", timeout=12.0)
        drive_save_dialog(dlg, "readonly.txt", readonly_file, confirm=True)
        wait_event("save-dialog", expected_status="failed", timeout=10.0)
        assert readonly_file.read_bytes() == readonly_bytes, "readonly.txt was modified on failure"
        time.sleep(0.25)
        cdp.type_ascii("EF")

        # 4. Save report.json to verify input focus continuity and fixed Japanese notifications
        cdp.send_ctrl_digit("4")
        dlg = wait_window(proc.pid, "保存先を選択", class_name="#32770", timeout=12.0)
        drive_save_dialog(dlg, "report.json", report_file, confirm=True)
        wait_event("save-dialog", expected_status="saved", timeout=12.0)
        report = json.loads(report_file.read_text(encoding="utf-8"))

        assert report["inputValue"] == "ABCDEF", f"focus did not return across dialogs: {report!r}"
        assert report["activeId"] == "term-input", f"unexpected activeElement: {report!r}"
        expected_events = [
            {"status": "cancelled", "message": "保存をキャンセルしました"},
            {"status": "saved", "message": "保存しました"},
            {"status": "failed", "message": "保存先へ書き込めません"},
        ]
        assert report["events"] == expected_events, f"unexpected events: {report['events']!r}"

        username = os.environ.get("USERNAME", "")
        forbidden_tokens = [
            str(base),
            str(save_dir),
            "existing.txt",
            "saved.txt",
            "readonly.txt",
        ]
        if username:
            forbidden_tokens.append(username)
        for ev in report["events"]:
            msg = ev["message"]
            for tok in forbidden_tokens:
                assert tok.lower() not in msg.lower(), f"leaked token {tok!r} in {msg!r}"

        cdp.close()
        cdp = None

        # Clean exit via CTRL_BREAK_EVENT
        proc.send_signal(signal.CTRL_BREAK_EVENT)
        rc = proc.wait(timeout=15)
        assert rc == 0, f"expected clean exit 0, got {rc}; stderr={stderr_lines[-5:]!r}"

        return {
            "round": round_idx,
            "cancel_preserved": True,
            "saved_payload": saved_text,
            "readonly_preserved": True,
            "input_value": report["inputValue"],
            "active_id": report["activeId"],
            "events": report["events"],
            "exit_code": rc,
        }
    finally:
        if cdp is not None:
            cdp.close()
        if proc.poll() is None:
            proc.terminate()
            try:
                proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                proc.kill()
        if readonly_file.exists():
            try:
                subprocess.run(
                    ["icacls", str(readonly_file), "/remove:d", "*S-1-1-0"],
                    check=False,
                    stdout=subprocess.DEVNULL,
                    stderr=subprocess.DEVNULL,
                )
                os.chmod(readonly_file, stat.S_IWRITE | stat.S_IREAD)
            except OSError:
                pass
        shutil.rmtree(base, ignore_errors=True)


def main() -> int:
    parser = argparse.ArgumentParser(description="Windows real Save Dialog E2E smoke")
    parser.add_argument(
        "--desktop-bin",
        type=Path,
        default=Path(os.environ.get("TEMP", r"C:\Temp"))
        / "rs5250-win-target"
        / "debug"
        / "ts5250-desktop.exe",
    )
    parser.add_argument("--rounds", type=int, default=2)
    args = parser.parse_args()

    if not args.desktop_bin.is_file():
        raise SystemExit(f"missing desktop binary: {args.desktop_bin}")

    results = []
    for i in range(1, args.rounds + 1):
        results.append(run_round(args.desktop_bin, i))

    print(
        json.dumps(
            {
                "ok": True,
                "node_free_path": True,
                "rounds": len(results),
                "results": results,
            },
            ensure_ascii=False,
        )
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
