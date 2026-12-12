#!/usr/bin/env python3
"""Verify Windows real OS clipboard paste into VT terminal on real WebView2 + reused Vue VtPane.vue
(T5.clipboard-windows).

Run directly with native Windows Python (`py -3 -I scripts\\native-clipboard-windows.py`).
Uses Python 3 standard library and Win32 ctypes only (no external packages, no Node.js).
"""

from __future__ import annotations

import argparse
import base64
import ctypes
from ctypes import wintypes
import hashlib
import http.client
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

CF_UNICODETEXT = 13
GMEM_MOVEABLE = 0x0002

if sys.platform == "win32":
    user32 = ctypes.WinDLL("user32", use_last_error=True)
    kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)

    user32.OpenClipboard.argtypes = [wintypes.HWND]
    user32.OpenClipboard.restype = wintypes.BOOL
    user32.CloseClipboard.argtypes = []
    user32.CloseClipboard.restype = wintypes.BOOL
    user32.EmptyClipboard.argtypes = []
    user32.EmptyClipboard.restype = wintypes.BOOL
    user32.IsClipboardFormatAvailable.argtypes = [wintypes.UINT]
    user32.IsClipboardFormatAvailable.restype = wintypes.BOOL
    user32.GetClipboardData.argtypes = [wintypes.UINT]
    user32.GetClipboardData.restype = wintypes.HANDLE
    user32.SetClipboardData.argtypes = [wintypes.UINT, wintypes.HANDLE]
    user32.SetClipboardData.restype = wintypes.HANDLE

    kernel32.GlobalAlloc.argtypes = [wintypes.UINT, ctypes.c_size_t]
    kernel32.GlobalAlloc.restype = wintypes.HGLOBAL
    kernel32.GlobalLock.argtypes = [wintypes.HGLOBAL]
    kernel32.GlobalLock.restype = ctypes.c_void_p
    kernel32.GlobalUnlock.argtypes = [wintypes.HGLOBAL]
    kernel32.GlobalUnlock.restype = wintypes.BOOL
    kernel32.GlobalFree.argtypes = [wintypes.HGLOBAL]
    kernel32.GlobalFree.restype = wintypes.HGLOBAL


def _open_clipboard_retry() -> None:
    deadline = time.monotonic() + 5.0
    while time.monotonic() < deadline:
        if user32.OpenClipboard(None):
            return
        time.sleep(0.02)
    raise OSError(f"OpenClipboard failed: {ctypes.get_last_error()}")


def get_win_clipboard_text() -> str | None:
    _open_clipboard_retry()
    try:
        if not user32.IsClipboardFormatAvailable(CF_UNICODETEXT):
            return None
        handle = user32.GetClipboardData(CF_UNICODETEXT)
        if not handle:
            return None
        ptr = kernel32.GlobalLock(handle)
        if not ptr:
            return None
        try:
            return ctypes.wstring_at(ptr)
        finally:
            kernel32.GlobalUnlock(handle)
    finally:
        user32.CloseClipboard()


def set_win_clipboard_text(text: str | None) -> None:
    _open_clipboard_retry()
    try:
        if not user32.EmptyClipboard():
            raise OSError(f"EmptyClipboard failed: {ctypes.get_last_error()}")
        if text is None:
            return
        encoded = (text + "\0").encode("utf-16-le")
        hmem = kernel32.GlobalAlloc(GMEM_MOVEABLE, len(encoded))
        if not hmem:
            raise OSError(f"GlobalAlloc failed: {ctypes.get_last_error()}")
        ptr = kernel32.GlobalLock(hmem)
        if not ptr:
            kernel32.GlobalFree(hmem)
            raise OSError(f"GlobalLock failed: {ctypes.get_last_error()}")
        try:
            ctypes.memmove(ptr, encoded, len(encoded))
        finally:
            kernel32.GlobalUnlock(hmem)
        if not user32.SetClipboardData(CF_UNICODETEXT, hmem):
            kernel32.GlobalFree(hmem)
            raise OSError(f"SetClipboardData failed: {ctypes.get_last_error()}")
    finally:
        user32.CloseClipboard()


class _StdlibWebSocket:
    _GUID = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11"

    def __init__(self, url: str, timeout: float = 10.0) -> None:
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
        header = bytearray([0x80 | (opcode & 0x0F)])
        n = len(payload)
        if n < 126:
            header.append(0x80 | n)
        elif n < 65536:
            header.append(0x80 | 126)
            header.extend(n.to_bytes(2, "big"))
        else:
            header.append(0x80 | 127)
            header.extend(n.to_bytes(8, "big"))
        header.extend(mask)
        masked = bytes(b ^ mask[i & 3] for i, b in enumerate(payload))
        self._sock.sendall(bytes(header) + masked)

    def send(self, text: str) -> None:
        self._send_frame(0x1, text.encode("utf-8"))

    def recv(self) -> str:
        chunks = bytearray()
        while True:
            b1, b2 = self._read_exact(2)
            fin = (b1 & 0x80) != 0
            opcode = b1 & 0x0F
            masked = (b2 & 0x80) != 0
            length = b2 & 0x7F
            if length == 126:
                length = int.from_bytes(self._read_exact(2), "big")
            elif length == 127:
                length = int.from_bytes(self._read_exact(8), "big")
            mask = self._read_exact(4) if masked else b""
            payload = self._read_exact(length)
            if masked:
                payload = bytes(b ^ mask[i & 3] for i, b in enumerate(payload))
            if opcode == 0x9:
                self._send_frame(0xA, payload)
                continue
            if opcode == 0xA:
                continue
            if opcode == 0x8:
                raise ConnectionError("WebSocket closed by peer")
            chunks.extend(payload)
            if fin:
                return chunks.decode("utf-8")

    def close(self) -> None:
        try:
            self._send_frame(0x8, b"")
        except OSError:
            pass
        try:
            self._sock.close()
        except OSError:
            pass


def free_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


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


def http_json(origin: str, method: str, path: str, body=None):
    host, port = endpoint(origin)
    conn = http.client.HTTPConnection(host, port, timeout=10)
    headers = {"Origin": origin.rstrip("/")}
    payload = None
    if body is not None:
        payload = json.dumps(body).encode("utf-8")
        headers["Content-Type"] = "application/json"
    try:
        conn.request(method, path, body=payload, headers=headers)
        res = conn.getresponse()
        raw = res.read()
        return res.status, json.loads(raw.decode("utf-8")) if raw else None
    finally:
        conn.close()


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


class WebView2Cdp:
    def __init__(self, debug_port: int, origin: str):
        deadline = time.monotonic() + 15.0
        ws_url = None
        while time.monotonic() < deadline:
            try:
                with urllib.request.urlopen(f"http://127.0.0.1:{debug_port}/json/list", timeout=1.0) as res:
                    pages = json.loads(res.read().decode("utf-8"))
                for page in pages:
                    if page.get("type") == "page" and page.get("url", "").startswith(origin.rstrip("/")):
                        ws_url = page.get("webSocketDebuggerUrl")
                        break
                if ws_url:
                    break
            except OSError:
                pass
            time.sleep(0.1)
        if not ws_url:
            raise AssertionError("WebView2 CDP target page not found")
        self._ws = _StdlibWebSocket(ws_url, timeout=10.0)
        self._seq = 0
        self.command("Page.enable")
        self.command("Page.bringToFront")

    def command(self, method: str, **params) -> dict:
        self._seq += 1
        req_id = self._seq
        self._ws.send(json.dumps({"id": req_id, "method": method, "params": params}))
        for _ in range(200):
            msg = json.loads(self._ws.recv())
            if msg.get("id") == req_id:
                if "error" in msg:
                    raise AssertionError(f"CDP {method} error: {msg['error']}")
                return msg.get("result", {})
        raise AssertionError(f"CDP {method} timed out")

    def eval_js(self, script: str):
        wrapped = f"JSON.stringify((() => {{ {script} }})())"
        res = self.command("Runtime.evaluate", expression=wrapped, returnByValue=True)
        if "exceptionDetails" in res:
            raise AssertionError(f"JS error: {res['exceptionDetails']}")
        val = res.get("result", {}).get("value")
        return json.loads(val) if isinstance(val, str) else None

    def close(self) -> None:
        self._ws.close()


class SyntheticVtPeer:
    def __init__(self) -> None:
        self.sock = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        self.sock.bind(("127.0.0.1", 0))
        self.port = self.sock.getsockname()[1]
        self.sock.listen(4)
        self.sock.settimeout(LIMIT)
        self.received = bytearray()
        self.lock = threading.Lock()
        self.eof_event = threading.Event()
        self.error: BaseException | None = None
        self.thread = threading.Thread(target=self._run, daemon=True)
        self.thread.start()

    def _run(self) -> None:
        try:
            conn, _ = self.sock.accept()
            with conn:
                conn.settimeout(LIMIT)
                # Enable bracketed paste mode (DECSET 2004) and print VT-READY banner.
                conn.sendall(b"\x1b[?2004hVT-READY\r\n")
                while True:
                    chunk = conn.recv(4096)
                    if not chunk:
                        break
                    with self.lock:
                        self.received.extend(chunk)
                self.eof_event.set()
        except BaseException as err:
            self.error = err

    def data(self) -> bytes:
        with self.lock:
            return bytes(self.received)

    def close(self) -> None:
        try:
            self.sock.close()
        except OSError:
            pass


def wait_until(pred, label: str, timeout: float = LIMIT):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        val = pred()
        if val:
            return val
        time.sleep(0.05)
    raise AssertionError(f"timeout waiting for: {label}")


def run_round(desktop_bin: Path, web_root: Path, round_idx: int) -> dict:
    expected_clip = f"WinClip-2026-PasteOK-R{round_idx}"
    saved_clipboard = get_win_clipboard_text()
    peer = SyntheticVtPeer()
    cdp: WebView2Cdp | None = None
    try:
        set_win_clipboard_text(expected_clip)
        assert get_win_clipboard_text() == expected_clip, "Win32 clipboard verification mismatch"

        with tempfile.TemporaryDirectory(prefix="rs5250-win-clip-") as temp_dir:
            state_dir = Path(temp_dir) / "state"
            debug_port = free_port()
            env = {
                k: v
                for k, v in os.environ.items()
                if not any(w in k.upper() for w in ("TS5250_STATE_KEY", "AS400", "PUB400", "SECRET"))
            }
            env["PATH"] = NO_NODE_PATH
            env["WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS"] = f"--remote-debugging-port={debug_port}"
            assert all(shutil.which(t, path=env["PATH"]) is None for t in ("node", "npm", "npx"))

            d = DesktopProcess(
                desktop_bin,
                ["--web-root", web_root, "--state-dir", state_dir, "--smoke-test"],
                env,
            )
            try:
                origin = d.wait_event(lambda e: e.get("event") == "server-ready", "server-ready")["url"]
                d.wait_event(
                    lambda e: e.get("event") == "vue-ready" and e.get("vue") is True and e.get("health") is True,
                    "vue-ready",
                )

                st, cfg = http_json(origin, "GET", "/api/settings")
                assert st == 200
                st, _ = http_json(
                    origin,
                    "PUT",
                    "/api/settings",
                    {
                        "version": cfg["version"],
                        "configuration": {
                            "systems": [
                                {
                                    "id": "vtsys",
                                    "label": "VtSys",
                                    "endpoint": {"host": "127.0.0.1", "port": peer.port, "security": "plaintext"},
                                }
                            ],
                            "sessions": [
                                {
                                    "id": "vtsess",
                                    "label": "VtSess",
                                    "system": "vtsys",
                                    "kind": "vt",
                                }
                            ],
                        },
                    },
                )
                assert st == 200

                cdp = WebView2Cdp(debug_port, origin)
                cdp.command("Page.reload", ignoreCache=True)
                wait_until(
                    lambda: cdp.eval_js("return Boolean(document.querySelector('.launcher .card'));"),
                    "launcher card after reload",
                )

                # Open VT session from reused Vue launcher
                cdp.eval_js("""
                    const btn = [...document.querySelectorAll('.launcher .card button')]
                      .find(b => b.textContent.includes('VtSess') || b.textContent.includes('接続') || b.textContent.includes('VT'));
                    (btn || document.querySelector('.launcher .card .actions .btn')).click();
                    return true;
                """)

                # Wait for VT-READY rendered in reused Vue VtPane
                wait_until(
                    lambda: cdp.eval_js(
                        "return (document.querySelector('.vt-pane, .vt, main')?.innerText || '').includes('VT-READY');"
                    ),
                    "VT-READY rendered in VtPane",
                )

                # Focus VtPane without ever passing clipboard text to JS
                focused = cdp.eval_js("""
                    const el = document.querySelector('.vt-pane[tabindex], .vt[tabindex], [tabindex="0"]');
                    if (!el) return false;
                    el.focus();
                    return document.activeElement === el;
                """)
                assert focused, "failed to focus VtPane"

                # Trigger Chromium/WebView2 native OS clipboard paste via Ctrl+Shift+V + commands=['paste']
                # (In VT terminals, plain Ctrl+V is reserved control char 0x16; VtPane.vue reserves Ctrl+Shift+V for OS paste.)
                cdp.command("Page.bringToFront")
                cdp.command(
                    "Input.dispatchKeyEvent",
                    type="rawKeyDown",
                    key="V",
                    code="KeyV",
                    modifiers=10,
                    windowsVirtualKeyCode=86,
                    nativeVirtualKeyCode=86,
                    commands=["paste"],
                )
                cdp.command(
                    "Input.dispatchKeyEvent",
                    type="keyUp",
                    key="V",
                    code="KeyV",
                    modifiers=10,
                    windowsVirtualKeyCode=86,
                    nativeVirtualKeyCode=86,
                )

                expected_wire = f"\x1b[200~{expected_clip}\x1b[201~".encode("utf-8")
                wait_until(
                    lambda: expected_wire in peer.data(),
                    "bracketed paste from real Win32 OS clipboard",
                )
                time.sleep(0.15)

                # Send reserved keys sequentially (wait for each host receipt so inputVersion advances):
                # 1. ArrowUp -> ESC[A
                # 2. Enter -> \r
                for key, code, vk, expected_bytes in (
                    ("ArrowUp", "ArrowUp", 38, b"\x1b[A"),
                    ("Enter", "Enter", 13, b"\r"),
                ):
                    cdp.command(
                        "Input.dispatchKeyEvent",
                        type="rawKeyDown",
                        key=key,
                        code=code,
                        windowsVirtualKeyCode=vk,
                        nativeVirtualKeyCode=vk,
                    )
                    cdp.command(
                        "Input.dispatchKeyEvent",
                        type="keyUp",
                        key=key,
                        code=code,
                        windowsVirtualKeyCode=vk,
                        nativeVirtualKeyCode=vk,
                    )
                    wait_until(
                        lambda eb=expected_bytes: eb in peer.data(),
                        f"reserved key {key} on VT host",
                    )
                    time.sleep(0.15)

                # Close tab explicitly and exit desktop cleanly
                cdp.eval_js("""
                    const closeBtn = document.querySelector('button.x[title="閉じる"], .tab .x');
                    if (closeBtn) closeBtn.click();
                    return true;
                """)
                cdp.close()
                cdp = None
                d.terminate_clean()
                assert_closed(origin)
                assert peer.eof_event.wait(timeout=10.0), "VT peer did not observe EOF"
                assert peer.error is None, f"VT peer error: {peer.error}"
            finally:
                if cdp is not None:
                    cdp.close()
                d.close()
    finally:
        peer.close()
        try:
            set_win_clipboard_text(saved_clipboard)
        except OSError:
            pass

    return {
        "round": round_idx,
        "os": "windows",
        "no_node_path": True,
        "vue_vt_pane": True,
        "win32_os_clipboard_bracketed_paste": True,
        "reserved_keys_arrow_up_and_enter": True,
        "clean_exit_and_eof": True,
    }


def main() -> int:
    if sys.platform != "win32":
        raise SystemExit("Windows only")
    default_desktop = Path(tempfile.gettempdir()) / "rs5250-win-target" / "debug" / "ts5250-desktop.exe"
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--desktop", type=Path, default=default_desktop)
    parser.add_argument("--web-root", type=Path, default=ROOT / "ui" / "dist")
    parser.add_argument("--rounds", type=int, default=2)
    args = parser.parse_args()

    desktop_bin = args.desktop.resolve()
    web_root = args.web_root.resolve()
    desktop_sha = hashlib.sha256(desktop_bin.read_bytes()).hexdigest()

    for idx in range(1, args.rounds + 1):
        res = run_round(desktop_bin, web_root, idx)
        res["desktop_exe_sha256"] = desktop_sha
        print(json.dumps(res, sort_keys=True), flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
