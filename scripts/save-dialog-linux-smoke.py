#!/usr/bin/env python3
"""Real Linux X11 + GTK3 FileChooserDialog E2E smoke for ts5250-desktop (T5.save-dialog-linux).

Runs unmodified `target/debug/ts5250-desktop` under Node-free PATH on Xvfb (`DISPLAY=:98`)
and drives the real OS GTK3 Save dialog via X11/Xtst keystrokes across all 3 paths:
  1. Cancel (Escape) -> existing.txt preserved byte-for-byte, no clobber, input focus returns
  2. Confirm (Return) -> saved.txt written with expected content, input focus returns
  3. Failure (readonly.txt 0444) -> readonly.txt preserved byte-for-byte, fixed Japanese
     failure message without real path, input focus returns
"""
import ctypes
import ctypes.util
import json
import os
from pathlib import Path
import queue
import stat
import subprocess
import sys
import tempfile
import threading
import time

ROOT = Path(__file__).resolve().parents[1]

XK_Escape = 0xFF1B
XK_Return = 0xFF0D
XK_BackSpace = 0xFF08
XK_a = 0x0061
XK_1 = 0x0031
XK_2 = 0x0032
XK_3 = 0x0033
XK_4 = 0x0034
XK_Control_L = 0xFFE3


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
    def __init__(self) -> None:
        x11_name = ctypes.util.find_library("X11") or "libX11.so.6"
        xtst_name = ctypes.util.find_library("Xtst") or "libXtst.so.6"
        self.x11 = ctypes.CDLL(x11_name)
        self.xtst = ctypes.CDLL(xtst_name)

        self.x11.XOpenDisplay.argtypes = [ctypes.c_char_p]
        self.x11.XOpenDisplay.restype = ctypes.c_void_p
        self.x11.XCloseDisplay.argtypes = [ctypes.c_void_p]
        self.x11.XCloseDisplay.restype = ctypes.c_int
        self.x11.XDefaultRootWindow.argtypes = [ctypes.c_void_p]
        self.x11.XDefaultRootWindow.restype = ctypes.c_ulong
        self.x11.XQueryTree.argtypes = [
            ctypes.c_void_p,
            ctypes.c_ulong,
            ctypes.POINTER(ctypes.c_ulong),
            ctypes.POINTER(ctypes.c_ulong),
            ctypes.POINTER(ctypes.POINTER(ctypes.c_ulong)),
            ctypes.POINTER(ctypes.c_uint),
        ]
        self.x11.XQueryTree.restype = ctypes.c_int
        self.x11.XFetchName.argtypes = [
            ctypes.c_void_p,
            ctypes.c_ulong,
            ctypes.POINTER(ctypes.c_char_p),
        ]
        self.x11.XFetchName.restype = ctypes.c_int
        self.x11.XGetWindowProperty.argtypes = [
            ctypes.c_void_p,
            ctypes.c_ulong,
            ctypes.c_ulong,
            ctypes.c_long,
            ctypes.c_long,
            ctypes.c_int,
            ctypes.c_ulong,
            ctypes.POINTER(ctypes.c_ulong),
            ctypes.POINTER(ctypes.c_int),
            ctypes.POINTER(ctypes.c_ulong),
            ctypes.POINTER(ctypes.c_ulong),
            ctypes.POINTER(ctypes.c_void_p),
        ]
        self.x11.XGetWindowProperty.restype = ctypes.c_int
        self.x11.XInternAtom.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_int]
        self.x11.XInternAtom.restype = ctypes.c_ulong
        self.x11.XFree.argtypes = [ctypes.c_void_p]
        self.x11.XFree.restype = ctypes.c_int
        self.x11.XKeysymToKeycode.argtypes = [ctypes.c_void_p, ctypes.c_ulong]
        self.x11.XKeysymToKeycode.restype = ctypes.c_ubyte
        self.x11.XFlush.argtypes = [ctypes.c_void_p]
        self.x11.XFlush.restype = ctypes.c_int
        self.x11.XSetInputFocus.argtypes = [
            ctypes.c_void_p,
            ctypes.c_ulong,
            ctypes.c_int,
            ctypes.c_ulong,
        ]
        self.x11.XSetInputFocus.restype = ctypes.c_int
        self.x11.XDefaultScreen.argtypes = [ctypes.c_void_p]
        self.x11.XDefaultScreen.restype = ctypes.c_int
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
        self.x11.XRaiseWindow.argtypes = [ctypes.c_void_p, ctypes.c_ulong]
        self.x11.XRaiseWindow.restype = ctypes.c_int
        self.x11.XGetWindowAttributes.argtypes = [
            ctypes.c_void_p,
            ctypes.c_ulong,
            ctypes.POINTER(XWindowAttributes),
        ]
        self.x11.XGetWindowAttributes.restype = ctypes.c_int

        self.xtst.XTestFakeKeyEvent.argtypes = [
            ctypes.c_void_p,
            ctypes.c_uint,
            ctypes.c_int,
            ctypes.c_ulong,
        ]
        self.xtst.XTestFakeKeyEvent.restype = ctypes.c_int
        self.xtst.XTestFakeMotionEvent.argtypes = [
            ctypes.c_void_p,
            ctypes.c_int,
            ctypes.c_int,
            ctypes.c_int,
            ctypes.c_ulong,
        ]
        self.xtst.XTestFakeMotionEvent.restype = ctypes.c_int
        self.xtst.XTestFakeButtonEvent.argtypes = [
            ctypes.c_void_p,
            ctypes.c_uint,
            ctypes.c_int,
            ctypes.c_ulong,
        ]
        self.xtst.XTestFakeButtonEvent.restype = ctypes.c_int

        self.display = self.x11.XOpenDisplay(None)
        if not self.display:
            raise RuntimeError("XOpenDisplay failed; ensure DISPLAY=:98 Xvfb is running")
        self.net_wm_name = self.x11.XInternAtom(self.display, b"_NET_WM_NAME", 0)
        self.utf8_string = self.x11.XInternAtom(self.display, b"UTF8_STRING", 0)

    def close(self) -> None:
        if self.display:
            self.x11.XCloseDisplay(self.display)
            self.display = None

    def _window_title(self, wid: int) -> str:
        actual_type = ctypes.c_ulong()
        actual_fmt = ctypes.c_int()
        nitems = ctypes.c_ulong()
        bytes_after = ctypes.c_ulong()
        prop = ctypes.c_void_p()
        rc = self.x11.XGetWindowProperty(
            self.display,
            wid,
            self.net_wm_name,
            0,
            256,
            0,
            self.utf8_string,
            ctypes.byref(actual_type),
            ctypes.byref(actual_fmt),
            ctypes.byref(nitems),
            ctypes.byref(bytes_after),
            ctypes.byref(prop),
        )
        if rc == 0 and prop.value and nitems.value > 0:
            raw = ctypes.string_at(prop.value, nitems.value)
            self.x11.XFree(prop)
            return raw.decode("utf-8", "replace")
        if prop.value:
            self.x11.XFree(prop)
        name = ctypes.c_char_p()
        if self.x11.XFetchName(self.display, wid, ctypes.byref(name)) and name.value:
            val = name.value.decode("utf-8", "replace")
            self.x11.XFree(name)
            return val
        return ""

    def _is_viewable(self, wid: int) -> bool:
        attr = XWindowAttributes()
        if not self.x11.XGetWindowAttributes(self.display, wid, ctypes.byref(attr)):
            return False
        # IsViewable == 2
        return attr.map_state == 2 and attr.width > 10 and attr.height > 10

    def find_window_by_title(self, needle: str) -> int | None:
        root = self.x11.XDefaultRootWindow(self.display)
        stack = [root]
        while stack:
            w = stack.pop()
            title = self._window_title(w)
            if needle in title and self._is_viewable(w):
                return w
            r_out = ctypes.c_ulong()
            p_out = ctypes.c_ulong()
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

    def list_viewable_titles(self) -> list[str]:
        root = self.x11.XDefaultRootWindow(self.display)
        stack = [root]
        titles = []
        while stack:
            w = stack.pop()
            if self._is_viewable(w):
                t = self._window_title(w)
                if t:
                    titles.append(t)
            r_out = ctypes.c_ulong()
            p_out = ctypes.c_ulong()
            children = ctypes.POINTER(ctypes.c_ulong)()
            n = ctypes.c_uint()
            if self.x11.XQueryTree(
                self.display, w, ctypes.byref(r_out), ctypes.byref(p_out), ctypes.byref(children), ctypes.byref(n)
            ):
                for i in range(n.value):
                    stack.append(children[i])
                if children:
                    self.x11.XFree(children)
        return titles

    def wait_window(self, needle: str, timeout: float = 10.0) -> int:
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            wid = self.find_window_by_title(needle)
            if wid is not None:
                return wid
            time.sleep(0.05)
        raise RuntimeError(
            f"Timed out waiting for X11 window containing {needle!r}; viewable={self.list_viewable_titles()!r}"
        )

    def focus_window(self, wid: int) -> None:
        self.x11.XRaiseWindow(self.display, wid)
        self.x11.XSetInputFocus(self.display, wid, 2, 0)
        self.x11.XFlush(self.display)
        time.sleep(0.05)

    def focus_and_click(self, wid: int, offset_x: int = 80, offset_y: int = 80) -> None:
        self.focus_window(wid)
        ox, oy, child = ctypes.c_int(), ctypes.c_int(), ctypes.c_ulong()
        root = self.x11.XDefaultRootWindow(self.display)
        if self.x11.XTranslateCoordinates(
            self.display, wid, root, 0, 0, ctypes.byref(ox), ctypes.byref(oy), ctypes.byref(child)
        ):
            screen = self.x11.XDefaultScreen(self.display)
            self.xtst.XTestFakeMotionEvent(self.display, screen, ox.value + offset_x, oy.value + offset_y, 0)
            self.xtst.XTestFakeButtonEvent(self.display, 1, 1, 0)
            self.xtst.XTestFakeButtonEvent(self.display, 1, 0, 0)
            self.x11.XFlush(self.display)
            time.sleep(0.1)

    def tap_keysym(self, keysym: int, delay: float = 0.03) -> None:
        code = self.x11.XKeysymToKeycode(self.display, keysym)
        if not code:
            raise RuntimeError(f"No keycode for keysym 0x{keysym:x}")
        self.xtst.XTestFakeKeyEvent(self.display, code, 1, 0)
        self.xtst.XTestFakeKeyEvent(self.display, code, 0, 0)
        self.x11.XFlush(self.display)
        time.sleep(delay)

    def ctrl_key(self, keysym: int) -> None:
        ctrl = self.x11.XKeysymToKeycode(self.display, XK_Control_L)
        code = self.x11.XKeysymToKeycode(self.display, keysym)
        self.xtst.XTestFakeKeyEvent(self.display, ctrl, 1, 0)
        self.xtst.XTestFakeKeyEvent(self.display, code, 1, 0)
        self.xtst.XTestFakeKeyEvent(self.display, code, 0, 0)
        self.xtst.XTestFakeKeyEvent(self.display, ctrl, 0, 0)
        self.x11.XFlush(self.display)
        time.sleep(0.05)

    def type_ascii(self, text: str) -> None:
        for ch in text:
            self.tap_keysym(ord(ch), delay=0.02)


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
    document.title = 'TS5250_PROBE:' + JSON.stringify({ event: 'status-visible' });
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


def main() -> int:
    bin_path = ROOT / "target/debug/ts5250-desktop"
    if not bin_path.is_file():
        raise RuntimeError(f"missing desktop binary: {bin_path}")
    if os.geteuid() == 0:
        raise RuntimeError("must run as non-root so chmod 0444 is kernel-enforced")

    base = Path(tempfile.mkdtemp(prefix="rs5250-save-dialog-smoke-"))
    web_root = base / "web"
    state_dir = base / "state"
    save_dir = base / "downloads"
    cfg_dir = base / "xdg-config"
    web_root.mkdir()
    save_dir.mkdir()
    cfg_dir.mkdir()
    (cfg_dir / "user-dirs.dirs").write_text(
        f'XDG_DOWNLOAD_DIR="{save_dir}"\n', encoding="utf-8"
    )
    (web_root / "index.html").write_text(HTML_FIXTURE, encoding="utf-8")
    (web_root / "assets").mkdir()
    (web_root / "assets" / "app.js").write_text(APP_JS_FIXTURE, encoding="utf-8")

    existing_bytes = b"EXISTING-ORIGINAL-BYTES-999"
    readonly_bytes = b"READONLY-ORIGINAL-BYTES-888"
    existing_file = save_dir / "existing.txt"
    readonly_file = save_dir / "readonly.txt"
    existing_file.write_bytes(existing_bytes)
    readonly_file.write_bytes(readonly_bytes)
    os.chmod(readonly_file, 0o444)

    allowed = (
        "HOME", "USER", "LOGNAME", "LANG", "LC_ALL", "DISPLAY",
        "XDG_RUNTIME_DIR", "DBUS_SESSION_BUS_ADDRESS", "XAUTHORITY",
    )
    env = {k: os.environ[k] for k in allowed if k in os.environ}
    env.update({
        "PATH": "/no-node-runtime",
        "DISPLAY": os.environ.get("DISPLAY", ":98"),
        "GDK_BACKEND": "x11",
        "XDG_CONFIG_HOME": str(cfg_dir),
        "XDG_DOWNLOAD_DIR": str(save_dir),
        "GTK_USE_PORTAL": "0",
    })

    x11 = X11Driver()
    proc = subprocess.Popen(
        [
            str(bin_path),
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
        text=True,
    )

    events_q: queue.Queue[dict] = queue.Queue()

    def reader() -> None:
        assert proc.stdout is not None
        for line in proc.stdout:
            line = line.strip()
            if not line:
                continue
            try:
                events_q.put(json.loads(line))
            except json.JSONDecodeError:
                pass

    threading.Thread(target=reader, daemon=True).start()

    def wait_event(event_name: str, expected_status: str | None = None, timeout: float = 10.0) -> dict:
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            try:
                ev = events_q.get(timeout=0.1)
            except queue.Empty:
                if proc.poll() is not None:
                    raise RuntimeError(f"desktop exited early ({proc.returncode})")
                continue
            if ev.get("event") == event_name:
                if expected_status is None or ev.get("status") == expected_status:
                    return ev
                raise RuntimeError(f"unexpected status for {event_name}: {ev!r}")
        raise RuntimeError(f"Timed out waiting for event {event_name!r} (status={expected_status!r})")

    try:
        # Wait for server-ready + app.js loaded + desktop window and focus #term-input
        wait_event("server-ready", timeout=15.0)
        wait_event("status-visible", timeout=15.0)
        win_id = x11.wait_window("ts5250", timeout=15.0)
        time.sleep(0.3)
        x11.focus_and_click(win_id, 100, 30)

        # ------------------------------------------------------------------
        # 1. Cancel on existing.txt -> preserve bytes, no clobber, focus returns
        # ------------------------------------------------------------------
        x11.ctrl_key(XK_1)
        dlg = x11.wait_window("保存先を選択", timeout=10.0)
        x11.focus_window(dlg)
        time.sleep(0.15)
        x11.tap_keysym(XK_Escape)
        wait_event("save-dialog", "cancelled", timeout=8.0)
        time.sleep(0.25)
        # Ensure wry's cancel->Finished did NOT emit a spurious "failed"
        while not events_q.empty():
            extra = events_q.get_nowait()
            if extra.get("event") == "save-dialog":
                raise RuntimeError(f"unexpected extra save-dialog event after cancel: {extra!r}")
        assert existing_file.read_bytes() == existing_bytes, "existing.txt was modified on cancel!"
        # Type without re-clicking WebView -> proves input focus returned!
        x11.type_ascii("cancelok ")
        time.sleep(0.1)

        # ------------------------------------------------------------------
        # 2. Confirm save (saved.txt) -> file written with payload, focus returns
        # ------------------------------------------------------------------
        x11.ctrl_key(XK_2)
        dlg = x11.wait_window("保存先を選択", timeout=10.0)
        x11.focus_window(dlg)
        time.sleep(0.15)
        x11.tap_keysym(XK_Return)
        wait_event("save-dialog", "saved", timeout=10.0)
        saved_file = save_dir / "saved.txt"
        assert saved_file.is_file(), "saved.txt was not created"
        saved_text = saved_file.read_text(encoding="utf-8")
        assert "PAYLOAD:cancelok" in saved_text, f"saved.txt missing cancelok payload: {saved_text!r}"
        # Type without re-clicking WebView -> proves input focus returned!
        x11.type_ascii("saveok ")
        time.sleep(0.1)

        # ------------------------------------------------------------------
        # 3. Failure on readonly.txt (0444) -> preserve bytes, fixed notice, focus returns
        # ------------------------------------------------------------------
        x11.ctrl_key(XK_3)
        dlg = x11.wait_window("保存先を選択", timeout=10.0)
        x11.focus_window(dlg)
        time.sleep(0.15)
        # Explicitly select all & type readonly.txt so wry's " (1)" dedup is overridden
        x11.ctrl_key(XK_a)
        x11.tap_keysym(XK_BackSpace)
        x11.type_ascii("readonly.txt")
        time.sleep(0.1)
        x11.tap_keysym(XK_Return)
        wait_event("save-dialog", "failed", timeout=10.0)
        time.sleep(0.2)
        assert readonly_file.read_bytes() == readonly_bytes, "readonly.txt was modified on failure!"
        # Type without re-clicking WebView -> proves input focus returned!
        x11.type_ascii("failok")
        time.sleep(0.1)

        # ------------------------------------------------------------------
        # 4. Save final JS verification report to confirm all 3 focus returns & safe messages
        # ------------------------------------------------------------------
        x11.ctrl_key(XK_4)
        dlg = x11.wait_window("保存先を選択", timeout=10.0)
        x11.focus_window(dlg)
        time.sleep(0.15)
        x11.tap_keysym(XK_Return)
        wait_event("save-dialog", "saved", timeout=10.0)
        report_file = save_dir / "report.json"
        report = json.loads(report_file.read_text(encoding="utf-8"))
        val = report.get("inputValue", "")
        assert "cancelok" in val and "saveok" in val and "failok" in val, f"focus did not return on all 3 paths: {report!r}"
        ev_list = report.get("events", [])
        statuses = [e.get("status") for e in ev_list]
        messages = [e.get("message") for e in ev_list]
        assert statuses == ["cancelled", "saved", "failed"], f"unexpected WebView event sequence: {ev_list!r}"
        assert messages == [
            "保存をキャンセルしました",
            "保存しました",
            "保存先へ書き込めません",
        ], f"unexpected WebView messages: {messages!r}"
        for msg in messages:
            assert "/" not in msg and str(base) not in msg, f"real path leaked in message: {msg!r}"

        print(json.dumps({
            "ok": True,
            "cancel_preserved_existing_and_focused": True,
            "confirm_saved_and_focused": True,
            "readonly_failed_preserved_and_focused": True,
            "no_path_leak": True,
            "nodefree_desktop": True,
        }))
        return 0
    except Exception:
        drained = []
        while not events_q.empty():
            drained.append(events_q.get_nowait())
        print("DRAINED_EVENTS:", drained, file=sys.stderr)
        if proc.poll() is None:
            proc.terminate()
            try:
                proc.wait(timeout=3)
            except subprocess.TimeoutExpired:
                proc.kill()
        if proc.stderr is not None:
            print("DESKTOP_STDERR:", proc.stderr.read(), file=sys.stderr)
        raise
    finally:
        x11.close()
        if proc.poll() is None:
            proc.terminate()
            try:
                proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait(timeout=5)
        try:
            os.chmod(readonly_file, stat.S_IRUSR | stat.S_IWUSR)
        except OSError:
            pass
        import shutil
        shutil.rmtree(base, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main())
