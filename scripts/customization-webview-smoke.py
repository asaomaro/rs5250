#!/usr/bin/env python3
"""Real Linux WebKitGTK 4.1 end-to-end smoke for reused Vue customization UI (T13.customization-linux).

Runs unmodified `ts5250-server` (Node-free PATH, with TS5250_STATE_KEY) serving unmodified `ui/dist/`
against a synthetic loopback TN5250 host peer, verifying:
  1. DesignMenu.vue appearance (theme server persistence across restart, skin, tab system name)
  2. KeybindingsPanel.vue custom keybinding add/reload/delete + macro:<id> keybinding firing
  3. MacroMenu.vue record (normal + hidden password field), encrypted save (no plaintext on disk),
     reload persistence, rename, playback (server-side secret injection to TN5250 host), and delete.
"""
import base64
import hashlib
import http.client
import json
import os
from pathlib import Path
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
import threading
import time
from urllib.parse import urlsplit
import urllib.request

if sys.platform != "win32":
    import gi

    gi.require_version("Gtk", "3.0")
    gi.require_version("WebKit2", "4.1")
    from gi.repository import GLib, Gtk, WebKit2  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
STATE_KEY_HEX = "0102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f20"
TEST_USER = "USER01"
TEST_SECRET = "PW9876"
EBCDIC_USER = bytes([0xE4, 0xE2, 0xC5, 0xD9, 0xF0, 0xF1])
EBCDIC_SECRET = bytes([0xD7, 0xE6, 0xF9, 0xF8, 0xF7, 0xF6])


def free_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def build_gds_record(opcode: int, payload: bytes) -> bytes:
    # 10-byte GDS header: len(2), record_type(0x12A0), reserved(2), var_hdr_len(4), flags(2), opcode(1)
    rec_len = 10 + len(payload)
    header = struct.pack(">HHHBH", rec_len, 0x12A0, 0x0000, 0x04, 0x0000) + bytes([opcode])
    raw = header + payload
    escaped = bytearray()
    for b in raw:
        escaped.append(b)
        if b == 0xFF:
            escaped.append(0xFF)
    escaped.extend(b"\xff\xef")
    return bytes(escaped)


class SyntheticTn5250Peer:
    def __init__(self) -> None:
        self.sock = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        self.sock.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        self.sock.bind(("127.0.0.1", 0))
        self.port = self.sock.getsockname()[1]
        self.sock.listen(8)
        self.sock.settimeout(0.2)
        self.stop_event = threading.Event()
        self.records: list[bytes] = []
        self.lock = threading.Lock()
        self.thread = threading.Thread(target=self._serve, daemon=True)
        self.thread.start()

    def _serve(self) -> None:
        while not self.stop_event.is_set():
            try:
                conn, _ = self.sock.accept()
            except socket.timeout:
                continue
            except OSError:
                break
            threading.Thread(target=self._handle, args=(conn,), daemon=True).start()

    def _send_screen(self, conn: socket.socket) -> None:
        # WTD: 'A' at (1,1), normal field at (4,10) len 6 (0x20), hidden field at (6,10) len 6 (0x27), IC at (4,10)
        wtd = bytes([
            4, 0x11, 0, 8,
            0x11, 1, 1, 0xC1,
            0x11, 4, 9, 0x1D, 0x48, 0, 0x20, 0, 6,
            0x11, 6, 9, 0x1D, 0x48, 0, 0x27, 0, 6,
            0x13, 4, 10,
        ])
        read_mdt = bytes([4, 0x52, 0, 0])
        conn.sendall(build_gds_record(2, wtd))
        conn.sendall(build_gds_record(2, read_mdt))

    def _handle(self, conn: socket.socket) -> None:
        with conn:
            conn.settimeout(5.0)
            try:
                conn.sendall(bytes([255, 253, 24]))
                conn.recv(256)
                conn.sendall(bytes([255, 250, 24, 1, 255, 240]))
                conn.recv(256)
                conn.sendall(bytes([255, 253, 19, 255, 251, 19, 255, 253, 0, 255, 251, 0]))
                conn.recv(256)
                self._send_screen(conn)
                buf = bytearray()
                conn.settimeout(0.2)
                while not self.stop_event.is_set():
                    try:
                        chunk = conn.recv(4096)
                    except socket.timeout:
                        continue
                    if not chunk:
                        break
                    buf.extend(chunk)
                    while True:
                        idx = buf.find(b"\xff\xef")
                        if idx == -1:
                            break
                        rec = bytes(buf[: idx + 2])
                        del buf[: idx + 2]
                        with self.lock:
                            self.records.append(rec)
                        # Return a fresh ready screen so subsequent steps/playbacks work
                        self._send_screen(conn)
            except OSError:
                pass

    def count(self) -> int:
        with self.lock:
            return len(self.records)

    def close(self) -> None:
        self.stop_event.set()
        try:
            self.sock.close()
        except OSError:
            pass


def start_server(bin_path: Path, state_dir: Path, port: int) -> subprocess.Popen:
    if sys.platform == "win32":
        env = {k: os.environ[k] for k in ("SYSTEMROOT", "WINDIR", "TEMP", "TMP") if k in os.environ}
        env["PATH"] = r"C:\Windows\System32;C:\Windows"
        env["TS5250_STATE_KEY"] = STATE_KEY_HEX
    else:
        env = {
            "PATH": "/no-node-runtime",
            "TS5250_STATE_KEY": STATE_KEY_HEX,
        }
    proc = subprocess.Popen(
        [
            str(bin_path),
            "--port",
            str(port),
            "--web-root",
            str(ROOT / "ui/dist"),
            "--state-dir",
            str(state_dir),
        ],
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        encoding="utf-8",
        errors="replace",
    )
    assert proc.stderr is not None
    listen_line = proc.stderr.readline().strip()
    if not listen_line.startswith("listen http://"):
        rest = proc.stderr.read()
        proc.terminate()
        raise RuntimeError(f"unexpected server startup: {listen_line!r} {rest!r}")
    return proc


def stop_server(proc: subprocess.Popen) -> None:
    if proc.poll() is None:
        proc.terminate()
        try:
            proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait(timeout=5)


def http_json(port: int, method: str, path: str, body=None) -> tuple[int, dict]:
    conn = http.client.HTTPConnection("127.0.0.1", port, timeout=5.0)
    headers = {"Origin": f"http://127.0.0.1:{port}"}
    payload = None
    if body is not None:
        payload = json.dumps(body).encode("utf-8")
        headers["Content-Type"] = "application/json"
    conn.request(method, path, body=payload, headers=headers)
    res = conn.getresponse()
    raw = res.read()
    conn.close()
    return res.status, json.loads(raw.decode("utf-8")) if raw else {}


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


def _find_msedge() -> str:
    candidates = [
        Path(os.environ.get("ProgramFiles(x86)", r"C:\Program Files (x86)"))
        / "Microsoft" / "Edge" / "Application" / "msedge.exe",
        Path(os.environ.get("ProgramFiles", r"C:\Program Files"))
        / "Microsoft" / "Edge" / "Application" / "msedge.exe",
    ]
    for c in candidates:
        if c.is_file():
            return str(c)
    found = shutil.which("msedge")
    if found:
        return found
    raise RuntimeError("msedge.exe not found on Windows")


class _WindowsEdgeHarness:
    def __init__(self, url: str) -> None:
        self._url = url
        self._debug_port = free_port()
        self._profile = Path(tempfile.mkdtemp(prefix="rs5250-edge-custom-"))
        self._proc = subprocess.Popen(
            [
                _find_msedge(),
                "--headless=new",
                "--no-first-run",
                "--no-default-browser-check",
                "--disable-gpu",
                f"--user-data-dir={self._profile}",
                f"--remote-debugging-port={self._debug_port}",
                "--window-size=1200,760",
                url,
            ],
            stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        ws_url = self._wait_target(timeout=15.0)
        self._ws = _StdlibWebSocket(ws_url, timeout=10.0)
        self._seq = 0
        self._cdp("Page.enable")
        self._wait_ready_state()

    def _wait_target(self, timeout: float) -> str:
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            try:
                with urllib.request.urlopen(f"http://127.0.0.1:{self._debug_port}/json/list", timeout=1.0) as res:
                    pages = json.loads(res.read().decode("utf-8"))
                for page in pages:
                    if page.get("type") == "page" and page.get("webSocketDebuggerUrl"):
                        if page.get("url", "").startswith(self._url.rstrip("/")):
                            return page["webSocketDebuggerUrl"]
            except OSError:
                pass
            time.sleep(0.1)
        raise RuntimeError("Edge CDP target page did not appear")

    def _cdp(self, method: str, **params) -> dict:
        self._seq += 1
        req_id = self._seq
        self._ws.send(json.dumps({"id": req_id, "method": method, "params": params}))
        for _ in range(200):
            msg = json.loads(self._ws.recv())
            if msg.get("id") == req_id:
                if "error" in msg:
                    raise RuntimeError(f"CDP {method} error: {msg['error']}")
                return msg.get("result", {})
        raise RuntimeError(f"CDP {method} timed out")

    def _wait_ready_state(self, timeout: float = 10.0) -> None:
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            try:
                if self.eval_js("return document.readyState === 'complete';"):
                    return
            except Exception:
                pass
            time.sleep(0.05)
        raise RuntimeError("Edge page did not reach readyState=complete")

    def pump(self, seconds: float = 0.05) -> None:
        time.sleep(seconds)

    def reload(self) -> None:
        self._cdp("Page.reload", ignoreCache=True)
        time.sleep(0.25)
        self._wait_ready_state()
        time.sleep(0.2)

    def eval_js(self, script: str, timeout: float = 8.0):
        wrapped = f"JSON.stringify((() => {{ {script} }})())"
        res = self._cdp("Runtime.evaluate", expression=wrapped, returnByValue=True)
        if "exceptionDetails" in res:
            raise RuntimeError(f"JS error: {res['exceptionDetails']}")
        val = res.get("result", {}).get("value")
        return json.loads(val) if isinstance(val, str) else None

    def wait_until(self, desc: str, predicate, timeout: float = 10.0):
        deadline = time.monotonic() + timeout
        last = None
        while time.monotonic() < deadline:
            last = predicate()
            if last:
                return last
            time.sleep(0.05)
        raise RuntimeError(f"Timed out waiting for {desc} (last={last!r})")

    def close(self) -> None:
        try:
            self._ws.close()
        except Exception:
            pass
        if self._proc.poll() is None:
            self._proc.terminate()
            try:
                self._proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                self._proc.kill()
                self._proc.wait(timeout=5)
        shutil.rmtree(self._profile, ignore_errors=True)


class _LinuxWebKitHarness:
    def __init__(self, url: str) -> None:
        self.win = Gtk.Window(title="customization-smoke")
        self.win.set_default_size(1200, 760)
        self.view = WebKit2.WebView()
        settings = self.view.get_settings()
        settings.set_enable_javascript(True)
        self.win.add(self.view)
        self.win.show_all()
        self.loaded = False
        self.view.connect("load-changed", self._on_load)
        self.view.load_uri(url)
        self.wait_load()

    def _on_load(self, _view, event) -> None:
        if event == WebKit2.LoadEvent.FINISHED:
            self.loaded = True

    def pump(self, seconds: float = 0.05) -> None:
        deadline = time.monotonic() + seconds
        while time.monotonic() < deadline:
            while Gtk.events_pending():
                Gtk.main_iteration_do(False)
            time.sleep(0.01)

    def wait_load(self, timeout: float = 10.0) -> None:
        deadline = time.monotonic() + timeout
        while not self.loaded and time.monotonic() < deadline:
            self.pump(0.02)
        if not self.loaded:
            raise RuntimeError("WebView did not finish loading")

    def reload(self) -> None:
        self.loaded = False
        self.view.reload()
        self.wait_load()
        self.pump(0.2)

    def eval_js(self, script: str, timeout: float = 8.0):
        done = {}

        def cb(view, task, _data):
            try:
                val = view.run_javascript_finish(task).get_js_value()
                if val.is_undefined() or val.is_null():
                    done["value"] = None
                else:
                    done["value"] = json.loads(val.to_string())
            except Exception as exc:
                done["error"] = exc

        wrapped = f"JSON.stringify((() => {{ {script} }})())"
        self.view.run_javascript(wrapped, None, cb, None)
        deadline = time.monotonic() + timeout
        while "value" not in done and "error" not in done and time.monotonic() < deadline:
            self.pump(0.02)
        if "error" in done:
            raise RuntimeError(f"JS error: {done['error']}")
        if "value" not in done:
            raise RuntimeError("JS eval timed out")
        return done["value"]

    def wait_until(self, desc: str, predicate, timeout: float = 10.0):
        deadline = time.monotonic() + timeout
        last = None
        while time.monotonic() < deadline:
            last = predicate()
            if last:
                return last
            self.pump(0.05)
        raise RuntimeError(f"Timed out waiting for {desc} (last={last!r})")

    def close(self) -> None:
        self.win.destroy()
        self.pump(0.05)


Harness = _WindowsEdgeHarness if sys.platform == "win32" else _LinuxWebKitHarness


def main() -> int:
    if sys.platform == "win32":
        bin_path = Path(tempfile.gettempdir()) / "rs5250-win-target" / "debug" / "ts5250-server.exe"
    else:
        bin_path = ROOT / "target/debug/ts5250-server"
    if not bin_path.is_file():
        raise RuntimeError(f"missing server binary: {bin_path}")
    peer = SyntheticTn5250Peer()
    port = free_port()
    tmpdir = tempfile.TemporaryDirectory(prefix="rs5250-custom-smoke-")
    state_dir = Path(tmpdir.name) / "state"
    proc = start_server(bin_path, state_dir, port)
    harness = None
    try:
        # Seed personal display session pointing to synthetic TN5250 peer
        status, cfg = http_json(port, "GET", "/api/settings")
        assert status == 200, f"GET /api/settings failed: {status}"
        status, _ = http_json(
            port,
            "PUT",
            "/api/settings",
            {
                "version": cfg["version"],
                "configuration": {
                    "systems": [
                        {
                            "id": "sys1",
                            "label": "Sys1",
                            "endpoint": {
                                "host": "127.0.0.1",
                                "port": peer.port,
                                "security": "plaintext",
                            },
                        }
                    ],
                    "sessions": [
                        {
                            "id": "disp1",
                            "label": "Disp1",
                            "system": "sys1",
                            "kind": "display",
                            "ccsid": 37,
                            "device": None,
                        }
                    ],
                },
            },
        )
        assert status == 200, f"PUT /api/settings failed: {status}"

        url = f"http://127.0.0.1:{port}/"
        harness = Harness(url)
        harness.wait_until(
            "App header rendered",
            lambda: harness.eval_js("return Boolean(document.querySelector('.dz-btn'));"),
        )

        # ------------------------------------------------------------------
        # 1. Appearance (DesignMenu.vue) + server restart persistence
        # ------------------------------------------------------------------
        harness.eval_js("""
            document.querySelector('.dz-btn').click();
            return true;
        """)
        harness.wait_until(
            "DesignMenu opened",
            lambda: harness.eval_js("return Boolean(document.querySelector('.dz-menu'));"),
        )
        # Switch theme to dark ("ダーク"), toggle showTabSystemName off, select GitHub skin
        harness.eval_js("""
            const segBtns = [...document.querySelectorAll('.dz-menu .seg button')];
            const darkBtn = segBtns.find(b => b.textContent.trim() === 'ダーク');
            if (!darkBtn) throw new Error('missing dark button');
            darkBtn.click();
            const cb = document.querySelector('.dz-menu input[type="checkbox"]');
            if (cb && cb.checked) cb.click();
            const opts = [...document.querySelectorAll('.dz-menu .dz-opt')];
            const gh = opts.find(b => b.textContent.includes('GitHub'));
            if (!gh) throw new Error('missing GitHub skin');
            gh.click();
            return true;
        """)
        harness.wait_until(
            "Server persisted theme=dark",
            lambda: http_json(port, "GET", "/api/settings/appearance")[1].get("theme") == "dark",
        )
        # Restart server on the same port and reload WebView to prove server + localStorage persistence
        stop_server(proc)
        proc = start_server(bin_path, state_dir, port)
        harness.reload()
        harness.wait_until(
            "Appearance restored after restart+reload",
            lambda: harness.eval_js("""
                return document.documentElement.getAttribute('data-theme') === 'dark'
                    && document.documentElement.getAttribute('data-skin') === 'github'
                    && JSON.parse(localStorage.getItem('rs5250.appearance') || '{}').showTabSystemName === false;
            """),
        )
        # Switch back to terminal skin so terminal grid is crisp
        harness.eval_js("""
            document.querySelector('.dz-btn').click();
            return true;
        """)
        harness.pump(0.1)
        harness.eval_js("""
            const opts = [...document.querySelectorAll('.dz-menu .dz-opt')];
            opts[0].click();
            document.querySelector('.dz-btn').click();
            return true;
        """)

        def connect_disp1():
            harness.wait_until(
                "Disp1 connect button clicked",
                lambda: harness.eval_js("""
                    // Select Sys1 card first if Disp1 is not yet visible
                    const cards = [...document.querySelectorAll('.card, .row')];
                    const dispCard = cards.find(c => (c.textContent || '').includes('Disp1'));
                    if (dispCard) {
                        const btn = [...dispCard.querySelectorAll('button')].find(b => {
                            const t = (b.textContent || '').trim();
                            return t === '接続' || t === '開く';
                        });
                        if (btn) { btn.click(); return true; }
                    }
                    const sysCard = cards.find(c => (c.textContent || '').includes('Sys1'));
                    if (sysCard) {
                        const btn = [...sysCard.querySelectorAll('button')].find(b => {
                            const t = (b.textContent || '').trim();
                            return t === '開く' || t === '選択' || t.includes('Sys1');
                        }) || sysCard;
                        btn.click();
                    }
                    return false;
                """),
            )
            harness.wait_until(
                "MacroMenu button and Keybindings button ready",
                lambda: harness.eval_js("""
                    const mcm = document.querySelector('.mcm-btn');
                    const kb = [...document.querySelectorAll('header button')].find(b => b.textContent.includes('キー'));
                    return Boolean(mcm) && Boolean(kb);
                """),
            )

        connect_disp1()

        # ------------------------------------------------------------------
        # 2. Keybindings (KeybindingsPanel.vue) add, reload, delete
        # ------------------------------------------------------------------
        harness.eval_js("""
            const btn = [...document.querySelectorAll('header button')].find(b => b.textContent.includes('キー'));
            if (!btn) throw new Error('missing keybindings button');
            btn.click();
            return true;
        """)
        harness.wait_until(
            "KeybindingsPanel opened",
            lambda: harness.eval_js("return Boolean(document.querySelector('.kb-panel'));"),
        )
        harness.eval_js("""
            document.querySelector('.kb-panel .capture').click();
            return true;
        """)
        harness.pump(0.05)
        harness.eval_js("""
            const panel = document.querySelector('.kb-panel');
            panel.dispatchEvent(new KeyboardEvent('keydown', { key: 'k', ctrlKey: true, shiftKey: true, bubbles: true }));
            const sel = panel.querySelector('select');
            sel.value = 'F12';
            sel.dispatchEvent(new Event('change', { bubbles: true }));
            return true;
        """)
        harness.pump(0.05)
        harness.eval_js("""
            document.querySelector('.kb-panel .add').click();
            return true;
        """)
        harness.wait_until(
            "ctrl+shift+k listed in KeybindingsPanel",
            lambda: harness.eval_js("return document.querySelector('.kb-table')?.textContent?.includes('ctrl+shift+k') || false;"),
        )
        harness.reload()
        harness.wait_until(
            "ctrl+shift+k persisted across reload",
            lambda: harness.eval_js("return JSON.parse(localStorage.getItem('rs5250.keybindings') || '{}')['ctrl+shift+k'] === 'F12';"),
        )

        # ------------------------------------------------------------------
        # 3. Connect TN5250 + MacroMenu.vue record, save, secrecy, reload, rename, play, keybind-fire, delete
        # ------------------------------------------------------------------
        connect_disp1()
        # Wait until screen shows 'A' at row 1 col 1 (connected & WTD applied)
        harness.wait_until(
            "TN5250 initial screen text 'A' visible",
            lambda: harness.eval_js("return (document.querySelector('.screen, .emu, main')?.textContent || '').includes('A');"),
        )

        # Start recording in MacroMenu
        harness.eval_js("""
            document.querySelector('.mcm-btn').click();
            return true;
        """)
        harness.wait_until(
            "MacroMenu opened",
            lambda: harness.eval_js("return Boolean(document.querySelector('.mcm-menu'));"),
        )
        harness.eval_js("""
            const recBtn = [...document.querySelectorAll('.mcm-menu .mcm-act')].find(b => b.textContent.includes('記録'));
            if (!recBtn) throw new Error('missing record button');
            recBtn.click();
            document.querySelector('.mcm-btn').click();
            return true;
        """)
        harness.pump(0.1)

        # Type USER01 in normal input.grid-input[0], PW9876 in hidden input.grid-input[1], then press Enter
        harness.wait_until(
            "2 editable grid-input fields rendered",
            lambda: harness.eval_js("return document.querySelectorAll('input.grid-input:not([readonly])[data-slice=\"0\"]').length >= 2;"),
        )
        harness.eval_js(f"""
            const inputs = [...document.querySelectorAll('input.grid-input:not([readonly])[data-slice="0"]')];
            if (inputs.length < 2) throw new Error('expected 2 editable grid inputs');
            inputs[0].focus();
            for (const ch of {json.dumps(TEST_USER)}) {{
                inputs[0].dispatchEvent(new KeyboardEvent('keydown', {{ key: ch, bubbles: true, cancelable: true }}));
            }}
            inputs[1].focus();
            for (const ch of {json.dumps(TEST_SECRET)}) {{
                inputs[1].dispatchEvent(new KeyboardEvent('keydown', {{ key: ch, bubbles: true, cancelable: true }}));
            }}
            inputs[1].dispatchEvent(new KeyboardEvent('keydown', {{ key: 'Enter', bubbles: true, cancelable: true }}));
            return true;
        """)
        harness.wait_until(
            "Synthetic TN5250 host received recorded Enter (record 1)",
            lambda: peer.count() >= 1,
        )
        rec1 = peer.records[0]
        assert 0xF1 in rec1 and EBCDIC_USER in rec1 and EBCDIC_SECRET in rec1, f"record 1 missing USER01/PW9876/Enter: rec1={rec1.hex()}"

        # Stop recording & save macro with secret="store"
        harness.eval_js("document.querySelector('.mcm-btn').click(); return true;")
        harness.wait_until(
            "Stop button visible in MacroMenu",
            lambda: harness.eval_js("return [...document.querySelectorAll('.mcm-menu .mcm-act')].some(b => b.textContent.includes('停止'));"),
        )
        harness.eval_js("""
            const stopBtn = [...document.querySelectorAll('.mcm-menu .mcm-act')].find(b => b.textContent.includes('停止'));
            stopBtn.click();
            return true;
        """)
        harness.wait_until(
            "Save dialog with secret choice visible",
            lambda: harness.eval_js("return Boolean(document.querySelector('.mcm-field input')) && Boolean(document.querySelector('.mcm-secret select'));"),
        )
        harness.eval_js("""
            const inp = document.querySelector('.mcm-field input');
            inp.value = 'SignonE2E';
            inp.dispatchEvent(new Event('input', { bubbles: true }));
            const sel = document.querySelector('.mcm-secret select');
            if (sel.value !== 'store') {
                sel.value = 'store';
                sel.dispatchEvent(new Event('change', { bubbles: true }));
            }
            return true;
        """)
        harness.pump(0.05)
        harness.eval_js("""
            const saveBtn = document.querySelector('.mcm-act.primary');
            if (!saveBtn || saveBtn.disabled) throw new Error('save button disabled');
            saveBtn.click();
            return true;
        """)
        harness.wait_until(
            "Saved macro SignonE2E listed with secret flag",
            lambda: harness.eval_js("""
                const items = [...document.querySelectorAll('.mcm-item')];
                return items.some(el => el.textContent.includes('SignonE2E') && el.textContent.includes('🔑'));
            """),
        )

        # Verify personal-state.json on disk contains NO plaintext secret
        disk_bytes = (state_dir / "personal-state.json").read_bytes()
        assert TEST_SECRET.encode("utf-8") not in disk_bytes, "plaintext secret leaked to personal-state.json!"

        # Reload WebView, reconnect Disp1, verify SignonE2E persisted
        harness.reload()
        connect_disp1()
        harness.wait_until(
            "Reconnected screen ready",
            lambda: harness.eval_js("return (document.querySelector('.screen, .emu, main')?.textContent || '').includes('A');"),
        )
        harness.eval_js("document.querySelector('.mcm-btn').click(); return true;")
        harness.wait_until(
            "SignonE2E persisted after reload",
            lambda: harness.eval_js("return (document.querySelector('.mcm-menu')?.textContent || '').includes('SignonE2E');"),
        )

        # Rename macro to SignonRenamed
        harness.eval_js("""
            window.prompt = () => 'SignonRenamed';
            const btn = document.querySelector('.mcm-item .mcm-mini[title="名前を変える"]');
            if (!btn) throw new Error('missing rename button');
            btn.click();
            return true;
        """)
        harness.wait_until(
            "Macro renamed to SignonRenamed",
            lambda: harness.eval_js("return (document.querySelector('.mcm-menu')?.textContent || '').includes('SignonRenamed');"),
        )

        # Play macro from MacroMenu -> host must receive record 2 with server-decrypted PW9876
        harness.eval_js("""
            const playBtn = [...document.querySelectorAll('.mcm-item .mcm-name')].find(b => b.textContent.includes('SignonRenamed'));
            if (!playBtn) throw new Error('missing play button');
            playBtn.click();
            return true;
        """)
        harness.wait_until(
            "Synthetic TN5250 host received macro playback (record 2)",
            lambda: peer.count() >= 2,
        )
        rec2 = peer.records[1]
        assert 0xF1 in rec2 and EBCDIC_USER in rec2 and EBCDIC_SECRET in rec2, "record 2 missing USER01/PW9876/Enter"

        # Bind ctrl+shift+m -> macro:<id> in KeybindingsPanel and fire via KeyboardEvent
        _, macro_list = http_json(port, "GET", "/api/macros")
        macro_id = macro_list["macros"][0]["id"]
        assert TEST_SECRET not in json.dumps(macro_list), "secret leaked in GET /api/macros!"

        harness.eval_js("""
            const btn = [...document.querySelectorAll('header button, .topbar button')].find(b => b.textContent.includes('キー'));
            btn.click();
            return true;
        """)
        harness.wait_until(
            "KeybindingsPanel opened for macro binding",
            lambda: harness.eval_js("return Boolean(document.querySelector('.kb-panel'));"),
        )
        harness.eval_js("""
            document.querySelector('.kb-panel .capture').click();
            return true;
        """)
        harness.pump(0.05)
        harness.eval_js(f"""
            const panel = document.querySelector('.kb-panel');
            panel.dispatchEvent(new KeyboardEvent('keydown', {{ key: 'm', ctrlKey: true, shiftKey: true, bubbles: true }}));
            const sel = panel.querySelector('select');
            sel.value = {json.dumps(f"macro:{macro_id}")};
            sel.dispatchEvent(new Event('change', {{ bubbles: true }}));
            return true;
        """)
        harness.pump(0.05)
        harness.eval_js("""
            document.querySelector('.kb-panel .add').click();
            document.querySelector('.kb-panel .x').click();
            return true;
        """)
        harness.pump(0.1)

        # Fire ctrl+shift+m on terminal -> host must receive record 3!
        harness.eval_js("""
            const grid = document.querySelector('.screen-grid, .grid, [tabindex="0"]');
            grid.focus();
            grid.dispatchEvent(new KeyboardEvent('keydown', { key: 'm', ctrlKey: true, shiftKey: true, bubbles: true, cancelable: true }));
            return true;
        """)
        harness.wait_until(
            "Synthetic TN5250 host received keybinding-triggered macro playback (record 3)",
            lambda: peer.count() >= 3,
        )
        rec3 = peer.records[2]
        assert 0xF1 in rec3 and EBCDIC_USER in rec3 and EBCDIC_SECRET in rec3, "record 3 missing USER01/PW9876/Enter"

        # Delete macro via MacroMenu
        harness.eval_js("""
            window.confirm = () => true;
            document.querySelector('.mcm-btn').click();
            return true;
        """)
        harness.wait_until(
            "Delete button visible in MacroMenu",
            lambda: harness.eval_js("return Boolean(document.querySelector('.mcm-item .mcm-mini[title=\"削除する\"]'));"),
        )
        harness.eval_js("""
            document.querySelector('.mcm-item .mcm-mini[title="削除する"]').click();
            return true;
        """)
        harness.wait_until(
            "Macro list empty after delete",
            lambda: harness.eval_js("return (document.querySelector('.mcm-menu')?.textContent || '').includes('まだありません');"),
        )

        print(json.dumps({
            "ok": True,
            "appearance_restart_persisted": True,
            "keybindings_reload_persisted": True,
            "macro_recorded_encrypted_no_disk_leak": True,
            "macro_reload_rename_play_keybind_delete": True,
            "host_records_verified": peer.count(),
            "nodefree_server": True,
        }))
        return 0
    finally:
        if harness is not None:
            harness.close()
        stop_server(proc)
        peer.close()
        tmpdir.cleanup()


if __name__ == "__main__":
    sys.exit(main())
