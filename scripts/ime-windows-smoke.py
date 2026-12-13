#!/usr/bin/env python3
"""Real Windows 11 OS Japanese IME (Microsoft IME) E2E smoke on existing Vue UI (`ui/dist/`).

Verifies T5.ime-windows end-to-end through unmodified `ts5250-desktop.exe`
(`--web-root ui/dist`, Node.js-free PATH) on Windows 11 with real Microsoft
Japanese IME (`HKL 0x4110411`, `ImmIsIME == 1`, controlled via
`ImmGetDefaultIMEWnd` + `WM_IME_CONTROL`) and Win32 `SendInput` trusted native
keystrokes against a synthetic CCSID 939 TN5250 host:
  1. Line-wrapping DBCS-Open field 0 (row 3 col 76 -> row 4 col 9): real MS-IME commit
     ("aiu" + Return -> "あいう") without misfiring Enter AID
  2. IME conversion cancel ("ka" + Escape) without misfiring Escape/Reset or altering field
  3. Single-row DBCS-Open field 1 (initial "あいう"):
     - Overwrite commit ("e" + Return -> "えいう")
     - Insert mode toggle (Insert) + insert commit ("o" + Return -> "えおいう")
  4. Single-row DBCS-Open field 2 (initial "あいう"):
     - Selection replacement (Insert off, Ctrl+A selecting field value, "ka" + Return -> "か")
     - Zero Enter/Reset AID misfires during all composition commits/cancels
  5. Final plain Return (IME off) delivers Enter AID (0xF1) + exact CCSID 939 SO/SI bytes
     for all three fields to the synthetic TN5250 host, followed by clean `CTRL_BREAK_EVENT`
     shutdown (exit code 0) across 2 consecutive rounds.
"""
from __future__ import annotations

import argparse
import ctypes
import ctypes.wintypes as wt
import json
import os
from pathlib import Path
import queue
import shutil
import signal
import socket
import struct
import subprocess
import sys
import tempfile
import threading
import time
from urllib.request import Request, urlopen

ROOT = Path(__file__).resolve().parents[1]

# Primary-verified via `iconv -f UTF-8 -t IBM939`:
# あ=44 81, い=44 82, う=44 83, え=44 84, お=44 85, か=44 86
IBM939_AIU = bytes([0x0E, 0x44, 0x81, 0x44, 0x82, 0x44, 0x83, 0x0F])
IBM939_EOIU = bytes([0x0E, 0x44, 0x84, 0x44, 0x85, 0x44, 0x82, 0x44, 0x83, 0x0F])
IBM939_KA = bytes([0x0E, 0x44, 0x86, 0x0F])
IBM939_KA_PAIR = bytes([0x44, 0x86])

# Win32 constants
WM_IME_CONTROL = 0x0283
IMC_GETCONVERSIONMODE = 0x0001
IMC_SETCONVERSIONMODE = 0x0002
IMC_GETOPENSTATUS = 0x0005
IMC_SETOPENSTATUS = 0x0006
IME_CMODE_NATIVE = 0x0001
IME_CMODE_FULLSHAPE = 0x0008
IME_CMODE_ROMAN = 0x0010
IME_HIRAGANA_ROMAN = IME_CMODE_NATIVE | IME_CMODE_FULLSHAPE | IME_CMODE_ROMAN

INPUT_MOUSE = 0
INPUT_KEYBOARD = 1
KEYEVENTF_KEYUP = 0x0002
MOUSEEVENTF_MOVE = 0x0001
MOUSEEVENTF_LEFTDOWN = 0x0002
MOUSEEVENTF_LEFTUP = 0x0004
MOUSEEVENTF_ABSOLUTE = 0x8000
SW_RESTORE = 9

VK_TAB = 0x09
VK_RETURN = 0x0D
VK_SHIFT = 0x10
VK_CONTROL = 0x11
VK_ESCAPE = 0x1B
VK_RIGHT = 0x27
VK_INSERT = 0x2D

ULONG_PTR = ctypes.c_size_t


class MOUSEINPUT(ctypes.Structure):
    _fields_ = [
        ("dx", wt.LONG),
        ("dy", wt.LONG),
        ("mouseData", wt.DWORD),
        ("dwFlags", wt.DWORD),
        ("time", wt.DWORD),
        ("dwExtraInfo", ULONG_PTR),
    ]


class KEYBDINPUT(ctypes.Structure):
    _fields_ = [
        ("wVk", wt.WORD),
        ("wScan", wt.WORD),
        ("dwFlags", wt.DWORD),
        ("time", wt.DWORD),
        ("dwExtraInfo", ULONG_PTR),
    ]


class HARDWAREINPUT(ctypes.Structure):
    _fields_ = [("uMsg", wt.DWORD), ("wParamL", wt.WORD), ("wParamH", wt.WORD)]


class INPUT_UNION(ctypes.Union):
    _fields_ = [("mi", MOUSEINPUT), ("ki", KEYBDINPUT), ("hi", HARDWAREINPUT)]


class INPUT(ctypes.Structure):
    _fields_ = [("type", wt.DWORD), ("union", INPUT_UNION)]


class POINT(ctypes.Structure):
    _fields_ = [("x", wt.LONG), ("y", wt.LONG)]


class RECT(ctypes.Structure):
    _fields_ = [("left", wt.LONG), ("top", wt.LONG), ("right", wt.LONG), ("bottom", wt.LONG)]


class Win32Driver:
    def __init__(self) -> None:
        self.user32 = ctypes.windll.user32
        self.imm32 = ctypes.windll.imm32
        self.kernel32 = ctypes.windll.kernel32
        try:
            ctypes.windll.shcore.SetProcessDpiAwareness(2)
        except Exception:
            try:
                self.user32.SetProcessDPIAware()
            except Exception:
                pass
        self.user32.SendInput.argtypes = [wt.UINT, ctypes.POINTER(INPUT), ctypes.c_int]
        self.user32.SendInput.restype = wt.UINT
        self.user32.SendMessageW.argtypes = [wt.HWND, wt.UINT, wt.WPARAM, wt.LPARAM]
        self.user32.SendMessageW.restype = ctypes.c_ssize_t
        self.imm32.ImmGetDefaultIMEWnd.argtypes = [wt.HWND]
        self.imm32.ImmGetDefaultIMEWnd.restype = wt.HWND
        self.imm32.ImmIsIME.argtypes = [ctypes.c_void_p]
        self.imm32.ImmIsIME.restype = wt.BOOL

    def verify_japanese_ime_installed(self) -> str:
        n = self.user32.GetKeyboardLayoutList(0, None)
        if n <= 0:
            raise RuntimeError("no Windows keyboard layouts available")
        buf = (ctypes.c_void_p * n)()
        self.user32.GetKeyboardLayoutList(n, buf)
        for hkl in buf:
            if hkl and (hkl & 0xFFFF) == 0x0411 and self.imm32.ImmIsIME(ctypes.c_void_p(hkl)):
                return hex(hkl)
        raise RuntimeError(f"Japanese MS-IME (0x0411) not found in layouts {[hex(x or 0) for x in buf]}")

    def find_window_by_pid(self, pid: int, timeout: float = 15.0) -> int:
        deadline = time.monotonic() + timeout
        found: list[int] = []

        @ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)
        def enum_cb(hwnd: int, _lparam: int) -> bool:
            if not self.user32.IsWindowVisible(hwnd):
                return True
            wpid = wt.DWORD()
            self.user32.GetWindowThreadProcessId(hwnd, ctypes.byref(wpid))
            if wpid.value == pid:
                found.append(hwnd)
                return False
            return True

        while time.monotonic() < deadline:
            found.clear()
            self.user32.EnumWindows(enum_cb, 0)
            if found:
                return found[0]
            time.sleep(0.05)
        raise RuntimeError(f"timed out waiting for visible top-level window of pid {pid}")

    def focus_window(self, hwnd: int) -> None:
        self.user32.ShowWindow(hwnd, SW_RESTORE)
        fg = self.user32.GetForegroundWindow()
        cur_tid = self.kernel32.GetCurrentThreadId()
        fg_tid = self.user32.GetWindowThreadProcessId(fg, None) if fg else 0
        target_tid = self.user32.GetWindowThreadProcessId(hwnd, None)
        attached_fg = False
        attached_tgt = False
        try:
            if fg_tid and fg_tid != cur_tid:
                attached_fg = bool(self.user32.AttachThreadInput(cur_tid, fg_tid, True))
            if target_tid and target_tid != cur_tid:
                attached_tgt = bool(self.user32.AttachThreadInput(cur_tid, target_tid, True))
            self.user32.BringWindowToTop(hwnd)
            self.user32.SetForegroundWindow(hwnd)
            self.user32.SetFocus(hwnd)
        finally:
            if attached_tgt:
                self.user32.AttachThreadInput(cur_tid, target_tid, False)
            if attached_fg:
                self.user32.AttachThreadInput(cur_tid, fg_tid, False)
        time.sleep(0.15)
        actual_fg = self.user32.GetForegroundWindow()
        if actual_fg != hwnd:
            raise RuntimeError(f"failed to foreground desktop window: expected {hex(hwnd)}, got {hex(actual_fg or 0)}")

    def click_vue_rect(self, hwnd: int, rect: list[float], viewport: list[float]) -> None:
        self.focus_window(hwnd)
        crect = RECT()
        if not self.user32.GetClientRect(hwnd, ctypes.byref(crect)):
            raise RuntimeError("GetClientRect failed")
        pt = POINT(0, 0)
        if not self.user32.ClientToScreen(hwnd, ctypes.byref(pt)):
            raise RuntimeError("ClientToScreen failed")
        cw = crect.right - crect.left
        ch = crect.bottom - crect.top
        sx = cw / viewport[0]
        sy = ch / viewport[1]
        cx = int(pt.x + (rect[0] + rect[2] / 2.0) * sx)
        cy = int(pt.y + (rect[1] + rect[3] / 2.0) * sy)
        sw = self.user32.GetSystemMetrics(0)
        sh = self.user32.GetSystemMetrics(1)
        ax = int(cx * 65535 / max(sw - 1, 1))
        ay = int(cy * 65535 / max(sh - 1, 1))
        events = (INPUT * 3)()
        events[0].type = INPUT_MOUSE
        events[0].union.mi = MOUSEINPUT(ax, ay, 0, MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE, 0, 0)
        events[1].type = INPUT_MOUSE
        events[1].union.mi = MOUSEINPUT(ax, ay, 0, MOUSEEVENTF_LEFTDOWN | MOUSEEVENTF_ABSOLUTE, 0, 0)
        events[2].type = INPUT_MOUSE
        events[2].union.mi = MOUSEINPUT(ax, ay, 0, MOUSEEVENTF_LEFTUP | MOUSEEVENTF_ABSOLUTE, 0, 0)
        sent = self.user32.SendInput(3, events, ctypes.sizeof(INPUT))
        if sent != 3:
            raise RuntimeError(f"SendInput mouse click sent {sent}/3")
        time.sleep(0.18)

    def _find_ime_target_hwnd(self, top_hwnd: int) -> int:
        # WebView2 hosts Chrome_WidgetWin_1 / Chrome_RenderWidgetHostHWND as child windows.
        # Prefer the deepest focused/child Chrome widget window for WM_IME_CONTROL.
        candidates: list[int] = []

        @ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)
        def enum_child(child: int, _lp: int) -> bool:
            cls = ctypes.create_unicode_buffer(128)
            self.user32.GetClassNameW(child, cls, 128)
            if "Chrome_RenderWidgetHostHWND" in cls.value or "Chrome_WidgetWin" in cls.value:
                candidates.append(child)
            return True

        self.user32.EnumChildWindows(top_hwnd, enum_child, 0)
        for child in reversed(candidates):
            if self.imm32.ImmGetDefaultIMEWnd(child):
                return child
        return top_hwnd

    def set_ime_open(self, top_hwnd: int, opened: bool, hiragana: bool = True) -> tuple[int, int]:
        target = self._find_ime_target_hwnd(top_hwnd)
        ime_wnd = self.imm32.ImmGetDefaultIMEWnd(target)
        if not ime_wnd:
            ime_wnd = self.imm32.ImmGetDefaultIMEWnd(top_hwnd)
        if not ime_wnd:
            raise RuntimeError("ImmGetDefaultIMEWnd returned NULL")
        self.user32.SendMessageW(ime_wnd, WM_IME_CONTROL, IMC_SETOPENSTATUS, 1 if opened else 0)
        if opened and hiragana:
            self.user32.SendMessageW(ime_wnd, WM_IME_CONTROL, IMC_SETCONVERSIONMODE, IME_HIRAGANA_ROMAN)
        time.sleep(0.15)
        st = int(self.user32.SendMessageW(ime_wnd, WM_IME_CONTROL, IMC_GETOPENSTATUS, 0))
        cm = int(self.user32.SendMessageW(ime_wnd, WM_IME_CONTROL, IMC_GETCONVERSIONMODE, 0))
        return st, cm

    def _send_vk(self, vk: int, keyup: bool = False) -> None:
        inp = INPUT()
        inp.type = INPUT_KEYBOARD
        flags = KEYEVENTF_KEYUP if keyup else 0
        scan = self.user32.MapVirtualKeyW(vk, 0)
        inp.union.ki = KEYBDINPUT(vk, scan, flags, 0, 0)
        if self.user32.SendInput(1, ctypes.byref(inp), ctypes.sizeof(INPUT)) != 1:
            raise RuntimeError(f"SendInput failed for vk=0x{vk:x}")

    def tap(self, vk: int, delay: float = 0.1) -> None:
        self._send_vk(vk, False)
        self._send_vk(vk, True)
        time.sleep(delay)

    def ctrl_tap(self, vk: int, delay: float = 0.15) -> None:
        self._send_vk(VK_CONTROL, False)
        self._send_vk(vk, False)
        self._send_vk(vk, True)
        self._send_vk(VK_CONTROL, True)
        time.sleep(delay)

    def type_ascii(self, text: str, delay: float = 0.1) -> None:
        for ch in text:
            vk = ord(ch.upper())
            self.tap(vk, delay=delay)


def build_tn5250_gds_record(opcode: int, data: bytes) -> bytes:
    total_len = 10 + len(data)
    hdr = struct.pack("!HHBBBBB", total_len, 0x12A0, 0x00, 0x00, 0x04, 0x00, 0x00) + bytes([opcode])
    raw = hdr + data
    escaped = bytearray()
    for b in raw:
        escaped.append(b)
        if b == 0xFF:
            escaped.append(0xFF)
    escaped.extend(b"\xFF\xEF")
    return bytes(escaped)


def start_synthetic_ccsid939_host() -> tuple[int, queue.Queue[bytes], threading.Event, threading.Thread]:
    listener = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    listener.bind(("127.0.0.1", 0))
    listener.listen(1)
    port = listener.getsockname()[1]
    aid_q: queue.Queue[bytes] = queue.Queue()
    screen_sent = threading.Event()

    def serve() -> None:
        try:
            listener.settimeout(25.0)
            conn, _ = listener.accept()
            with conn:
                conn.settimeout(1.0)
                conn.sendall(bytes([255, 253, 24]))
                conn.recv(256)
                conn.sendall(bytes([255, 250, 24, 1, 255, 240]))
                conn.recv(256)
                conn.sendall(bytes([255, 253, 19, 255, 251, 19, 255, 253, 0, 255, 251, 0]))
                conn.recv(256)

                # Field 0: Line-wrapping DBCS-Open (O) field at SBA(3,75) len=14 (row 3 cols 76-80 + row 4 cols 1-9)
                # Field 1: Single-row DBCS-Open (O) field at SBA(6,10) len=16, prefilled with SO + "あいう" + SI
                # Field 2: Single-row DBCS-Open (O) field at SBA(8,10) len=16, prefilled with SO + "あいう" + SI
                wtd = bytearray([
                    0x04, 0x40, 0x04, 0x11, 0x00, 0x08,
                    0x11, 3, 75, 0x1D, 0x40, 0x00, 0x82, 0x80, 0x20, 0x00, 0x0E,
                    0x11, 6, 10, 0x1D, 0x40, 0x00, 0x82, 0x80, 0x20, 0x00, 0x10,
                ])
                wtd.extend(IBM939_AIU)
                wtd.extend([0x11, 8, 10, 0x1D, 0x40, 0x00, 0x82, 0x80, 0x20, 0x00, 0x10])
                wtd.extend(IBM939_AIU)
                wtd.extend([0x13, 3, 76])  # IC at start of wrapping field 0
                conn.sendall(build_tn5250_gds_record(2, bytes(wtd)))
                conn.sendall(build_tn5250_gds_record(2, bytes([0x04, 0x52, 0x00, 0x00])))
                screen_sent.set()

                acc = bytearray()
                deadline = time.monotonic() + 40.0
                while time.monotonic() < deadline:
                    try:
                        chunk = conn.recv(1024)
                    except socket.timeout:
                        continue
                    if not chunk:
                        break
                    acc.extend(chunk)
                    while b"\xFF\xEF" in acc:
                        idx = acc.index(b"\xFF\xEF") + 2
                        rec = bytes(acc[:idx])
                        del acc[:idx]
                        aid_q.put(rec)
        finally:
            listener.close()

    t = threading.Thread(target=serve, daemon=True)
    t.start()
    return port, aid_q, screen_sent, t


def http_json(origin: str, method: str, path: str, payload: dict | None = None) -> tuple[int, dict]:
    data = json.dumps(payload).encode("utf-8") if payload is not None else None
    headers = {"Origin": origin}
    if data is not None:
        headers["Content-Type"] = "application/json"
    req = Request(origin + path, data=data, headers=headers, method=method)
    with urlopen(req, timeout=10.0) as resp:
        raw = resp.read().decode("utf-8", errors="replace")
        return resp.status, (json.loads(raw) if raw.strip() else {})


def run_round(desktop_bin: Path, web_root: Path, round_idx: int) -> dict:
    drv = Win32Driver()
    hkl_hex = drv.verify_japanese_ime_installed()

    base = Path(tempfile.mkdtemp(prefix=f"rs5250-ime-win-r{round_idx}-"))
    state_dir = base / "state"
    host_port, aid_q, screen_sent, host_thread = start_synthetic_ccsid939_host()

    system_root = os.environ.get("SystemRoot", r"C:\Windows")
    node_free_path = f"{system_root}\\System32;{system_root}"
    assert all(shutil.which(tool, path=node_free_path) is None for tool in ("node", "npm", "npx", "bun"))

    env = dict(os.environ)
    env["PATH"] = node_free_path

    proc = subprocess.Popen(
        [
            str(desktop_bin),
            "--web-root",
            str(web_root),
            "--state-dir",
            str(state_dir),
            "--smoke-test",
        ],
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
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

    latest_vue: dict | None = None

    def drain_vue() -> dict | None:
        nonlocal latest_vue
        while True:
            try:
                ev = events_q.get_nowait()
            except queue.Empty:
                break
            if ev.get("event") == "vue-ui":
                latest_vue = ev
        return latest_vue

    def wait_event(name: str, timeout: float = 20.0) -> dict:
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            try:
                ev = events_q.get(timeout=0.1)
            except queue.Empty:
                if proc.poll() is not None:
                    raise RuntimeError(f"desktop exited early ({proc.returncode}): {stderr_lines[-5:]!r}")
                continue
            if ev.get("event") == "vue-ui":
                nonlocal latest_vue
                latest_vue = ev
            if ev.get("event") == name:
                return ev
        raise RuntimeError(f"timed out waiting for {name!r}")

    def wait_vue(pred, timeout: float = 20.0) -> dict:
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            cur = drain_vue()
            if cur is not None and pred(cur):
                return cur
            if proc.poll() is not None:
                raise RuntimeError(f"desktop exited early ({proc.returncode}): {stderr_lines[-5:]!r}")
            time.sleep(0.05)
        raise RuntimeError(f"timed out waiting for vue-ui state; latest={latest_vue!r}")

    try:
        ready = wait_event("server-ready", timeout=20.0)
        origin = ready["url"].rstrip("/")
        hwnd = drv.find_window_by_pid(proc.pid, timeout=15.0)

        st, cur_settings = http_json(origin, "GET", "/api/settings")
        assert st == 200
        st, _ = http_json(
            origin,
            "PUT",
            "/api/settings",
            {
                "version": cur_settings["version"],
                "configuration": {
                    "systems": [{
                        "id": "sys1",
                        "label": "IME939",
                        "endpoint": {"host": "127.0.0.1", "port": host_port, "security": "plaintext"},
                    }],
                    "sessions": [{
                        "id": "disp1",
                        "label": "IME939",
                        "system": "sys1",
                        "kind": "display",
                        "ccsid": 939,
                        "device": None,
                    }],
                },
            },
        )
        assert st == 200

        drv.focus_window(hwnd)
        obs = wait_vue(
            lambda v: v.get("phase") in ("systems", "launcher")
            and v.get("choices", 0) >= 1
            and v.get("controls", {}).get("choice") is not None,
            timeout=20.0,
        )
        if obs["phase"] == "systems":
            drv.click_vue_rect(hwnd, obs["controls"]["choice"], obs["viewport"])
            obs = wait_vue(
                lambda v: v.get("phase") == "launcher"
                and v.get("controls", {}).get("choice") is not None,
                timeout=15.0,
            )
        drv.click_vue_rect(hwnd, obs["controls"]["choice"], obs["viewport"])
        assert screen_sent.wait(timeout=15.0), "synthetic CCSID 939 host did not receive connection"

        obs = wait_vue(
            lambda v: v.get("phase") == "terminal"
            and v.get("fields") == 4
            and v.get("controls", {}).get("field") is not None,
            timeout=20.0,
        )
        # Ensure WebView2 holds foreground focus (document.hasFocus() === true) and Field 0 is focused
        if obs.get("focused") is not True or obs.get("focus") != "field":
            rect = obs["controls"]["field"]
            leading = [rect[0], rect[1], min(rect[2], 2.0), rect[3]]
            drv.click_vue_rect(hwnd, leading, obs["viewport"])
            obs = wait_vue(
                lambda v: v.get("phase") == "terminal"
                and v.get("fields") == 4
                and v.get("focus") == "field"
                and v.get("focused") is True,
                timeout=15.0,
            )
        time.sleep(0.25)

        def enable_ms_ime() -> tuple[int, int]:
            fg = drv.user32.GetForegroundWindow()
            assert fg == hwnd, f"desktop window lost foreground before IME enable: got {hex(fg or 0)}"
            open_st, conv_st = drv.set_ime_open(hwnd, True, hiragana=True)
            assert open_st == 1, f"MS-IME failed to open: open_status={open_st}, conv={hex(conv_st)}"
            return open_st, conv_st

        def disable_ms_ime() -> None:
            fg = drv.user32.GetForegroundWindow()
            assert fg == hwnd, f"desktop window lost foreground before IME disable: got {hex(fg or 0)}"
            open_st, _ = drv.set_ime_open(hwnd, False, hiragana=False)
            assert open_st == 0, f"MS-IME failed to close: open_status={open_st}"

        # 1. Line-wrapping DBCS commit: "aiu" + Return -> "あいう" (no Enter AID sent)
        _, conv_mode = enable_ms_ime()
        drv.type_ascii("aiu", delay=0.12)
        drv.tap(VK_RETURN, delay=0.35)
        assert aid_q.empty(), "IME commit Return misfired an AID to host"

        # 2. IME conversion cancel: "ka" + Escape -> cancelled (no Escape/Reset sent, field unchanged)
        enable_ms_ime()
        drv.type_ascii("ka", delay=0.12)
        drv.tap(VK_ESCAPE, delay=0.35)
        assert aid_q.empty(), "IME cancel Escape misfired to host"

        # 3. Move to Field 1 (initial SO + "あいう" + SI) via Tab, then Right onto "あ"
        disable_ms_ime()
        drv.tap(VK_TAB, delay=0.25)
        drv.tap(VK_RIGHT, delay=0.2)

        # 4a. Overwrite mode (default): "e" + Return -> overwrites "あ" with "え"
        enable_ms_ime()
        drv.type_ascii("e", delay=0.12)
        drv.tap(VK_RETURN, delay=0.35)
        assert aid_q.empty(), "overwrite IME commit Return misfired an AID"

        # 4b. Insert mode (Insert key): "o" + Return -> inserts "お" -> "えおいう"
        disable_ms_ime()
        drv.tap(VK_INSERT, delay=0.2)
        enable_ms_ime()
        drv.type_ascii("o", delay=0.12)
        drv.tap(VK_RETURN, delay=0.35)
        assert aid_q.empty(), "insert IME commit Return misfired an AID"

        # 4c. Selection replacement on Field 2 (Insert off, Tab -> Field 2, Ctrl+A, "ka" + Return -> "か")
        disable_ms_ime()
        drv.tap(VK_INSERT, delay=0.2)
        drv.tap(VK_TAB, delay=0.25)
        drv.ctrl_tap(ord("A"), delay=0.2)
        enable_ms_ime()
        drv.type_ascii("ka", delay=0.12)
        drv.tap(VK_RETURN, delay=0.35)
        assert aid_q.empty(), "selection-replace IME commit Return misfired an AID"

        # 5. Final plain Return (IME off) -> Enter AID (0xF1) + exact CCSID 939 DBCS bytes
        disable_ms_ime()
        drv.tap(VK_RETURN, delay=0.25)
        wire = aid_q.get(timeout=8.0)
        assert 0xF1 in wire, f"missing Enter AID 0xF1 in {wire.hex()}"
        assert bytes([0x11, 3, 76]) + IBM939_AIU in wire, f"missing wrapping field 0 CCSID 939 'あいう' in {wire.hex()}"
        assert bytes([0x11, 6, 11]) + IBM939_EOIU in wire, f"missing field 1 CCSID 939 'えおいう' in {wire.hex()}"
        assert bytes([0x11, 8, 11]) + IBM939_KA in wire, f"missing field 2 CCSID 939 'か' in {wire.hex()}"
        assert wire.count(IBM939_KA_PAIR) == 1, f"cancelled 'か' leaked into wire: {wire.hex()}"

        proc.send_signal(signal.CTRL_BREAK_EVENT)
        rc = proc.wait(timeout=15)
        assert rc == 0, f"expected clean exit 0, got {rc}; stderr={stderr_lines[-5:]!r}"
        host_thread.join(timeout=5.0)

        return {
            "round": round_idx,
            "hkl": hkl_hex,
            "conv_mode": hex(conv_mode),
            "wrapping_dbcs_commit": True,
            "cancel_escape_no_misfire": True,
            "overwrite_insert_select_replace": True,
            "enter_no_misfire_during_ime": True,
            "ccsid939_wire_exact": True,
            "exit_code": rc,
        }
    finally:
        if proc.poll() is None:
            try:
                proc.send_signal(signal.CTRL_BREAK_EVENT)
                proc.wait(timeout=5)
            except Exception:
                proc.kill()
        shutil.rmtree(base, ignore_errors=True)


def main() -> int:
    parser = argparse.ArgumentParser(description="Windows 11 real OS Japanese IME E2E smoke (T5.ime-windows)")
    default_bin = Path(os.environ.get("TEMP", r"C:\Temp")) / "rs5250-win-target" / "debug" / "ts5250-desktop.exe"
    parser.add_argument("--desktop-bin", type=Path, default=default_bin)
    parser.add_argument("--web-root", type=Path, default=ROOT / "ui" / "dist")
    parser.add_argument("--rounds", type=int, default=2)
    args = parser.parse_args()

    if not args.desktop_bin.is_file():
        raise SystemExit(f"missing Windows desktop binary: {args.desktop_bin}")
    if not (args.web_root / "index.html").is_file():
        raise SystemExit(f"missing Vue dist web root: {args.web_root}")

    results = [run_round(args.desktop_bin, args.web_root, i) for i in range(1, args.rounds + 1)]
    print(
        json.dumps(
            {
                "ok": True,
                "node_free_path": True,
                "original_vue": True,
                "os_ime": "windows-ms-ime",
                "rounds": len(results),
                "results": results,
            },
            ensure_ascii=False,
        )
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
