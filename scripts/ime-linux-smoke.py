#!/usr/bin/env python3
"""Real Linux OS Japanese IME (fcitx5 + mozc) E2E smoke on existing Vue UI (`ui/dist/`).

Verifies T5.ime-linux end-to-end through unmodified `target/debug/ts5250-desktop`
(`--web-root ui/dist`, Node.js-free PATH) on `Xvfb :98` with an isolated
`dbus-run-session` + `fcitx5` (`mozc`) + X11/Xtst keystrokes against a synthetic
CCSID 939 TN5250 host:
  1. Line-wrapping DBCS-Open field (row 3 col 76 -> row 4 col 9): real Mozc IME commit
     ("aiu" + Return -> "あいう") without misfiring Enter AID
  2. IME conversion cancel ("ka" + Escape) without misfiring Escape/Reset or altering field
  3. Single-row DBCS-Open field 1 (initial "あいう"):
     - Overwrite commit ("e" + Return -> "えいう", caret advances to "い")
     - Insert mode toggle (Insert) + insert commit ("o" + Return -> "えおいう")
  4. Single-row DBCS-Open field 2 (initial "あいう"):
     - Selection replacement (Insert off, Ctrl+A selecting field value, "ka" + Return -> "か")
     - Zero Enter/Reset AID misfires during all composition commits/cancels
  5. Final plain Return (IME off) delivers Enter AID (0xF1) + exact CCSID 939 SO/SI bytes
     for all three fields to the synthetic TN5250 host.
"""
from __future__ import annotations

import argparse
import ctypes
import ctypes.util
import json
import os
from pathlib import Path
import queue
import shlex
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

XK_Return = 0xFF0D
XK_Escape = 0xFF1B
XK_Tab = 0xFF09
XK_Insert = 0xFF63
XK_Right = 0xFF53
XK_Shift_L = 0xFFE1
XK_Control_L = 0xFFE3

# Primary-verified via `iconv -f UTF-8 -t IBM939`:
# あ=44 81, い=44 82, う=44 83, え=44 84, お=44 85, か=44 86
IBM939_AIU = bytes([0x0E, 0x44, 0x81, 0x44, 0x82, 0x44, 0x83, 0x0F])
IBM939_EOIU = bytes([0x0E, 0x44, 0x84, 0x44, 0x85, 0x44, 0x82, 0x44, 0x83, 0x0F])
IBM939_KA = bytes([0x0E, 0x44, 0x86, 0x0F])
IBM939_KA_PAIR = bytes([0x44, 0x86])


class XWindowAttributes(ctypes.Structure):
    _fields_ = [
        ("x", ctypes.c_int),
        ("y", ctypes.c_int),
        ("width", ctypes.c_int),
        ("height", ctypes.c_int),
        ("border_width", ctypes.c_int),
        ("depth", ctypes.c_int),
        ("visual", ctypes.c_void_p),
        ("root", ctypes.c_ulong),
        ("c_class", ctypes.c_int),
        ("bit_gravity", ctypes.c_int),
        ("win_gravity", ctypes.c_int),
        ("backing_store", ctypes.c_int),
        ("backing_planes", ctypes.c_ulong),
        ("backing_pixel", ctypes.c_ulong),
        ("save_under", ctypes.c_int),
        ("colormap", ctypes.c_ulong),
        ("map_installed", ctypes.c_int),
        ("map_state", ctypes.c_int),
        ("all_event_masks", ctypes.c_long),
        ("your_event_mask", ctypes.c_long),
        ("do_not_propagate_mask", ctypes.c_long),
        ("override_redirect", ctypes.c_int),
        ("screen", ctypes.c_void_p),
    ]


class X11Driver:
    def __init__(self, display_name: str) -> None:
        self.x11 = ctypes.CDLL(ctypes.util.find_library("X11") or "libX11.so.6")
        self.xtst = ctypes.CDLL(ctypes.util.find_library("Xtst") or "libXtst.so.6")
        self.x11.XOpenDisplay.argtypes = [ctypes.c_char_p]
        self.x11.XOpenDisplay.restype = ctypes.c_void_p
        self.x11.XCloseDisplay.argtypes = [ctypes.c_void_p]
        self.x11.XDefaultRootWindow.argtypes = [ctypes.c_void_p]
        self.x11.XDefaultRootWindow.restype = ctypes.c_ulong
        self.x11.XDefaultScreen.argtypes = [ctypes.c_void_p]
        self.x11.XDefaultScreen.restype = ctypes.c_int
        self.x11.XQueryTree.argtypes = [
            ctypes.c_void_p,
            ctypes.c_ulong,
            ctypes.POINTER(ctypes.c_ulong),
            ctypes.POINTER(ctypes.c_ulong),
            ctypes.POINTER(ctypes.POINTER(ctypes.c_ulong)),
            ctypes.POINTER(ctypes.c_uint),
        ]
        self.x11.XQueryTree.restype = ctypes.c_int
        self.x11.XGetWindowAttributes.argtypes = [
            ctypes.c_void_p,
            ctypes.c_ulong,
            ctypes.POINTER(XWindowAttributes),
        ]
        self.x11.XGetWindowAttributes.restype = ctypes.c_int
        self.x11.XFetchName.argtypes = [
            ctypes.c_void_p,
            ctypes.c_ulong,
            ctypes.POINTER(ctypes.c_char_p),
        ]
        self.x11.XFetchName.restype = ctypes.c_int
        self.x11.XFree.argtypes = [ctypes.c_void_p]
        self.x11.XKeysymToKeycode.argtypes = [ctypes.c_void_p, ctypes.c_ulong]
        self.x11.XKeysymToKeycode.restype = ctypes.c_ubyte
        self.x11.XFlush.argtypes = [ctypes.c_void_p]
        self.x11.XRaiseWindow.argtypes = [ctypes.c_void_p, ctypes.c_ulong]
        self.x11.XSetInputFocus.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_int, ctypes.c_ulong]
        self.x11.XTranslateCoordinates.argtypes = [
            ctypes.c_void_p,
            ctypes.c_ulong,
            ctypes.c_ulong,
            ctypes.c_int,
            ctypes.c_int,
            ctypes.POINTER(ctypes.c_int),
            ctypes.POINTER(ctypes.c_int),
            ctypes.POINTER(ctypes.c_ulong),
        ]
        self.x11.XTranslateCoordinates.restype = ctypes.c_int
        self.xtst.XTestFakeKeyEvent.argtypes = [ctypes.c_void_p, ctypes.c_uint, ctypes.c_int, ctypes.c_ulong]
        self.xtst.XTestFakeMotionEvent.argtypes = [
            ctypes.c_void_p,
            ctypes.c_int,
            ctypes.c_int,
            ctypes.c_int,
            ctypes.c_ulong,
        ]
        self.xtst.XTestFakeButtonEvent.argtypes = [ctypes.c_void_p, ctypes.c_uint, ctypes.c_int, ctypes.c_ulong]
        self.display = self.x11.XOpenDisplay(display_name.encode("ascii"))
        if not self.display:
            raise RuntimeError(f"cannot open X11 display {display_name!r}")

    def close(self) -> None:
        if self.display:
            self.x11.XCloseDisplay(self.display)
            self.display = None

    def find_window(self, title_needle: str) -> int | None:
        root = self.x11.XDefaultRootWindow(self.display)
        stack = [root]
        while stack:
            w = stack.pop()
            attrs = XWindowAttributes()
            if self.x11.XGetWindowAttributes(self.display, w, ctypes.byref(attrs)) and attrs.map_state == 2:
                name_ptr = ctypes.c_char_p()
                if self.x11.XFetchName(self.display, w, ctypes.byref(name_ptr)) and name_ptr.value:
                    title = name_ptr.value.decode("utf-8", errors="replace")
                    self.x11.XFree(name_ptr)
                    if title_needle in title:
                        return w
            r_out, p_out = ctypes.c_ulong(), ctypes.c_ulong()
            children = ctypes.POINTER(ctypes.c_ulong)()
            n = ctypes.c_uint()
            if self.x11.XQueryTree(
                self.display, w, ctypes.byref(r_out), ctypes.byref(p_out), ctypes.byref(children), ctypes.byref(n)
            ):
                for i in range(n.value):
                    stack.append(children[i])
                if children:
                    self.x11.XFree(children)
        return None

    def wait_window(self, title_needle: str, timeout: float = 15.0) -> int:
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            wid = self.find_window(title_needle)
            if wid is not None:
                return wid
            time.sleep(0.05)
        raise RuntimeError(f"timed out waiting for X11 window {title_needle!r}")

    def focus(self, wid: int) -> None:
        self.x11.XRaiseWindow(self.display, wid)
        self.x11.XSetInputFocus(self.display, wid, 2, 0)
        self.x11.XFlush(self.display)
        time.sleep(0.08)

    def click_vue_rect(self, wid: int, rect: list[float], viewport: list[float]) -> None:
        self.focus(wid)
        attrs = XWindowAttributes()
        self.x11.XGetWindowAttributes(self.display, wid, ctypes.byref(attrs))
        ox, oy, child = ctypes.c_int(), ctypes.c_int(), ctypes.c_ulong()
        root = self.x11.XDefaultRootWindow(self.display)
        self.x11.XTranslateCoordinates(
            self.display, wid, root, 0, 0, ctypes.byref(ox), ctypes.byref(oy), ctypes.byref(child)
        )
        sx = attrs.width / viewport[0]
        sy = attrs.height / viewport[1]
        cx = int(ox.value + (rect[0] + rect[2] / 2.0) * sx)
        cy = int(oy.value + (rect[1] + rect[3] / 2.0) * sy)
        screen = self.x11.XDefaultScreen(self.display)
        self.xtst.XTestFakeMotionEvent(self.display, screen, cx, cy, 0)
        self.xtst.XTestFakeButtonEvent(self.display, 1, 1, 0)
        self.xtst.XTestFakeButtonEvent(self.display, 1, 0, 0)
        self.x11.XFlush(self.display)
        time.sleep(0.12)

    def tap(self, keysym: int, delay: float = 0.08) -> None:
        kc = self.x11.XKeysymToKeycode(self.display, keysym)
        if not kc:
            raise RuntimeError(f"no keycode for keysym 0x{keysym:x}")
        self.xtst.XTestFakeKeyEvent(self.display, kc, 1, 0)
        self.xtst.XTestFakeKeyEvent(self.display, kc, 0, 0)
        self.x11.XFlush(self.display)
        time.sleep(delay)

    def shift_tap(self, keysym: int, delay: float = 0.1) -> None:
        sh = self.x11.XKeysymToKeycode(self.display, XK_Shift_L)
        kc = self.x11.XKeysymToKeycode(self.display, keysym)
        self.xtst.XTestFakeKeyEvent(self.display, sh, 1, 0)
        self.xtst.XTestFakeKeyEvent(self.display, kc, 1, 0)
        self.xtst.XTestFakeKeyEvent(self.display, kc, 0, 0)
        self.xtst.XTestFakeKeyEvent(self.display, sh, 0, 0)
        self.x11.XFlush(self.display)
        time.sleep(delay)

    def ctrl_tap(self, keysym: int, delay: float = 0.1) -> None:
        ct = self.x11.XKeysymToKeycode(self.display, XK_Control_L)
        kc = self.x11.XKeysymToKeycode(self.display, keysym)
        self.xtst.XTestFakeKeyEvent(self.display, ct, 1, 0)
        self.xtst.XTestFakeKeyEvent(self.display, kc, 1, 0)
        self.xtst.XTestFakeKeyEvent(self.display, kc, 0, 0)
        self.xtst.XTestFakeKeyEvent(self.display, ct, 0, 0)
        self.x11.XFlush(self.display)
        time.sleep(delay)

    def type_ascii(self, text: str, delay: float = 0.09) -> None:
        for ch in text:
            self.tap(ord(ch), delay=delay)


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
            listener.settimeout(20.0)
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
                deadline = time.monotonic() + 30.0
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


def fcitx_remote(*args: str) -> str:
    return subprocess.check_output(["fcitx5-remote", *args], text=True, timeout=5).strip()


def run_round(desktop_bin: Path, web_root: Path, display_name: str, round_idx: int) -> dict:
    base = Path(tempfile.mkdtemp(prefix=f"rs5250-ime-linux-r{round_idx}-"))
    state_dir = base / "state"
    host_port, aid_q, screen_sent, host_thread = start_synthetic_ccsid939_host()

    allowed = (
        "HOME", "USER", "LOGNAME", "LANG", "LC_ALL", "DISPLAY",
        "XDG_RUNTIME_DIR", "DBUS_SESSION_BUS_ADDRESS", "XAUTHORITY",
        "XDG_CONFIG_HOME", "GTK_IM_MODULE", "XMODIFIERS",
    )
    env = {k: os.environ[k] for k in allowed if k in os.environ}
    env.update({
        "PATH": "/no-node-runtime",
        "DISPLAY": display_name,
        "GDK_BACKEND": "x11",
        "GTK_IM_MODULE": "fcitx",
        "XMODIFIERS": "@im=fcitx",
        "WEBKIT_DISABLE_DMABUF_RENDERER": "1",
    })
    assert all(shutil.which(tool, path=env["PATH"]) is None for tool in ("node", "npm", "npx", "bun"))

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

    def wait_event(name: str, timeout: float = 15.0) -> dict:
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

    def wait_vue(pred, timeout: float = 15.0) -> dict:
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            cur = drain_vue()
            if cur is not None and pred(cur):
                return cur
            if proc.poll() is not None:
                raise RuntimeError(f"desktop exited early ({proc.returncode}): {stderr_lines[-5:]!r}")
            time.sleep(0.05)
        raise RuntimeError(f"timed out waiting for vue-ui state; latest={latest_vue!r}")

    x11 = X11Driver(display_name)
    try:
        ready = wait_event("server-ready", timeout=15.0)
        origin = ready["url"].rstrip("/")
        wid = x11.wait_window("ts5250", timeout=15.0)

        # Register CCSID 939 display session via /api/settings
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

        # Wait for Vue launcher to see the saved session and click it to connect
        x11.focus(wid)
        obs = wait_vue(
            lambda v: v.get("phase") in ("systems", "launcher")
            and v.get("choices", 0) >= 1
            and v.get("controls", {}).get("choice") is not None,
            timeout=15.0,
        )
        if obs["phase"] == "systems":
            x11.click_vue_rect(wid, obs["controls"]["choice"], obs["viewport"])
            obs = wait_vue(
                lambda v: v.get("phase") == "launcher"
                and v.get("controls", {}).get("choice") is not None,
                timeout=10.0,
            )
        x11.click_vue_rect(wid, obs["controls"]["choice"], obs["viewport"])
        assert screen_sent.wait(timeout=10.0), "synthetic CCSID 939 host did not receive connection"

        obs = wait_vue(
            lambda v: v.get("phase") == "terminal"
            and v.get("fields") == 4
            and v.get("focus") == "field"
            and v.get("controls", {}).get("field") is not None,
            timeout=15.0,
        )
        time.sleep(0.25)

        def ensure_mozc() -> str:
            fcitx_remote("-o")
            for _ in range(20):
                im = fcitx_remote("-n")
                if im == "mozc":
                    time.sleep(0.15)
                    return im
                fcitx_remote("-o")
                time.sleep(0.1)
            raise RuntimeError(f"failed to activate mozc; current={fcitx_remote('-n')!r}")

        def disable_ime() -> None:
            fcitx_remote("-c")
            time.sleep(0.2)

        # 1. Line-wrapping DBCS commit: "aiu" + Return -> "あいう" (no Enter AID sent)
        active_im = ensure_mozc()
        x11.type_ascii("aiu", delay=0.12)
        x11.tap(XK_Return, delay=0.35)
        assert aid_q.empty(), "IME commit Return misfired an AID to host"

        # 2. IME conversion cancel: "ka" + Escape -> cancelled (no Escape/Reset sent, field unchanged)
        # Re-ensure mozc because crossing slice 0 -> slice 1 focused the row 4 <input>.
        ensure_mozc()
        x11.type_ascii("ka", delay=0.12)
        x11.tap(XK_Escape, delay=0.35)
        assert aid_q.empty(), "IME cancel Escape misfired to host"

        # 3. Move to Field 1 (initial SO + "あいう" + SI) via Tab, then Right past SO onto "あ"
        disable_ime()
        x11.tap(XK_Tab, delay=0.25)
        x11.tap(XK_Right, delay=0.2)

        # 4a. Overwrite mode (default): "e" + Return -> overwrites "あ" with "え"
        ensure_mozc()
        x11.type_ascii("e", delay=0.12)
        x11.tap(XK_Return, delay=0.35)
        assert aid_q.empty(), "overwrite IME commit Return misfired an AID"

        # 4b. Insert mode (Insert key): "o" + Return -> inserts "お"
        disable_ime()
        x11.tap(XK_Insert, delay=0.2)
        ensure_mozc()
        x11.type_ascii("o", delay=0.12)
        x11.tap(XK_Return, delay=0.35)
        assert aid_q.empty(), "insert IME commit Return misfired an AID"

        # 4c. Selection replacement on Field 2 (Insert off, Tab -> Field 2, Ctrl+A selecting "あいう", "ka" + Return -> "か")
        disable_ime()
        x11.tap(XK_Insert, delay=0.2)
        x11.tap(XK_Tab, delay=0.25)
        x11.ctrl_tap(ord("a"), delay=0.2)
        ensure_mozc()
        x11.type_ascii("ka", delay=0.12)
        x11.tap(XK_Return, delay=0.35)
        assert aid_q.empty(), "selection-replace IME commit Return misfired an AID"

        # 5. Final plain Return (IME off) -> Enter AID (0xF1) + exact CCSID 939 DBCS bytes
        disable_ime()
        x11.tap(XK_Return, delay=0.25)
        wire = aid_q.get(timeout=8.0)
        assert 0xF1 in wire, f"missing Enter AID 0xF1 in {wire.hex()}"
        assert bytes([0x11, 3, 76]) + IBM939_AIU in wire, f"missing wrapping field 0 CCSID 939 'あいう' in {wire.hex()}"
        assert bytes([0x11, 6, 11]) + IBM939_EOIU in wire, f"missing field 1 CCSID 939 'えおいう' in {wire.hex()}"
        assert bytes([0x11, 8, 11]) + IBM939_KA in wire, f"missing field 2 CCSID 939 'か' in {wire.hex()}"
        # Ensure cancelled "か" was NOT committed into field 0 (only 1 occurrence of 44 86, from field 2)
        assert wire.count(IBM939_KA_PAIR) == 1, f"cancelled 'か' leaked into wire: {wire.hex()}"

        proc.send_signal(signal.SIGTERM)
        rc = proc.wait(timeout=15)
        assert rc == 0, f"expected clean exit 0, got {rc}; stderr={stderr_lines[-5:]!r}"
        host_thread.join(timeout=5.0)

        return {
            "round": round_idx,
            "active_im": active_im,
            "wrapping_dbcs_commit": True,
            "cancel_escape_no_misfire": True,
            "overwrite_insert_select_replace": True,
            "enter_no_misfire_during_ime": True,
            "ccsid939_wire_exact": True,
            "exit_code": rc,
        }
    finally:
        x11.close()
        if proc.poll() is None:
            proc.terminate()
            try:
                proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                proc.kill()
        shutil.rmtree(base, ignore_errors=True)


def main() -> int:
    parser = argparse.ArgumentParser(description="Linux real OS Japanese IME E2E smoke (T5.ime-linux)")
    parser.add_argument("--desktop-bin", type=Path, default=ROOT / "target/debug/ts5250-desktop")
    parser.add_argument("--web-root", type=Path, default=ROOT / "ui/dist")
    parser.add_argument("--display", default=os.environ.get("DISPLAY", ":98"))
    parser.add_argument("--rounds", type=int, default=2)
    parser.add_argument("--inside-dbus", action="store_true", help=argparse.SUPPRESS)
    args = parser.parse_args()

    if not args.inside_dbus:
        # Spawn isolated dbus-run-session + fcitx5 (mozc) so we never disturb user's :0 desktop.
        cmd = [
            "dbus-run-session",
            "--",
            "bash",
            "-c",
            (
                "fcitx5 -d --disable=wayland,waylandim >/dev/null 2>&1; "
                "sleep 1.2; "
                f"exec {shlex.quote(sys.executable)} {shlex.quote(str(Path(__file__).resolve()))} "
                f"--inside-dbus --desktop-bin {shlex.quote(str(args.desktop_bin))} --web-root {shlex.quote(str(args.web_root))} "
                f"--display {shlex.quote(args.display)} --rounds {args.rounds}"
            ),
        ]
        env = dict(os.environ)
        env.update({
            "DISPLAY": args.display,
            "GDK_BACKEND": "x11",
            "GTK_IM_MODULE": "fcitx",
            "XMODIFIERS": "@im=fcitx",
        })
        return subprocess.call(cmd, env=env)

    if not args.desktop_bin.is_file():
        raise SystemExit(f"missing desktop binary: {args.desktop_bin}")
    if not (args.web_root / "index.html").is_file():
        raise SystemExit(f"missing Vue dist web root: {args.web_root}")

    results = [run_round(args.desktop_bin, args.web_root, args.display, i) for i in range(1, args.rounds + 1)]
    print(
        json.dumps(
            {
                "ok": True,
                "node_free_path": True,
                "original_vue": True,
                "os_ime": "fcitx5-mozc",
                "rounds": len(results),
                "results": results,
            },
            ensure_ascii=False,
        )
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
