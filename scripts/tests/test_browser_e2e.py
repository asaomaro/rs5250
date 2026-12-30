#!/usr/bin/env python3
"""Real-WebView (GTK3 + WebKit2 4.1) DOM E2E test against compiled rs5250-server.

Verifies end-to-end in a real browser engine (same WebKitGTK engine as Linux Tauri):
1. Live bidirectional WebSocket connection to a synthetic 5250 CCSID 930 host (27x132).
2. Attribute marker cell left of an underlined input field has NO underline in DOM/CSS.
3. Copying DBCS text from an Open DBCS input field produces clean Japanese text with NO NUL (\u0000).
4. Submitting Enter over WebSocket does NOT trigger the false
   "画面が更新されたため、未送信の入力を取り消しました" notice and renders the host WINDOW border.
"""
from __future__ import annotations

import json
import os
import socket
import struct
import subprocess
import sys
import tempfile
import threading
import time
import urllib.request
from pathlib import Path

import gi

gi.require_version("Gtk", "3.0")
gi.require_version("WebKit2", "4.1")
from gi.repository import GLib, Gtk, WebKit2  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]


def find_server_binary() -> Path:
    for candidate in [
        ROOT / "target" / "release" / "rs5250-server",
        ROOT / "target" / "debug" / "rs5250-server",
    ]:
        if candidate.is_file():
            return candidate
    raise FileNotFoundError("rs5250-server binary not found in target/release or target/debug")


def free_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def build_gds(opcode: int, body: bytes) -> bytes:
    ll = 10 + len(body)
    hdr = struct.pack(">HHBBBBBB", ll, 0x12A0, 0, 0, 4, 0, 0, opcode)
    return hdr + body + b"\xff\xef"


def run_synthetic_5250_host(port: int, stop: threading.Event) -> None:
    srv = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    srv.bind(("127.0.0.1", port))
    srv.listen(4)
    srv.settimeout(0.5)
    try:
        while not stop.is_set():
            try:
                conn, _ = srv.accept()
            except socket.timeout:
                continue
            threading.Thread(target=_handle_5250_client, args=(conn, stop), daemon=True).start()
    finally:
        srv.close()


def _handle_5250_client(conn: socket.socket, stop: threading.Event) -> None:
    conn.settimeout(5.0)
    try:
        conn.sendall(bytes([255, 253, 24, 255, 253, 25, 255, 251, 25, 255, 253, 0, 255, 251, 0]))
        buf = b""
        deadline = time.time() + 2.0
        while len(buf) < 15 and time.time() < deadline:
            buf += conn.recv(512)
        conn.sendall(bytes([255, 250, 24, 1, 255, 240]))
        buf = b""
        while b"\xff\xf0" not in buf and time.time() < deadline:
            buf += conn.recv(512)

        body = bytes([
            4, 0x20, 0x00,  # Clear Unit Alternate (27x132)
            4, 0x11, 0, 0x08,  # WTD unlock
            0x11, 2, 1,  # SBA(2,1) -> attr cell at row 2 col 1
            0x1d, 0x40, 0x00, 0x82, 0x80, 0x24, 0x00, 12,  # Open DBCS field, underlined
            0x0e, 0x44, 0x81, 0x0f,  # SO + 'あ' + SI
            0x11, 3, 1,  # SBA(3,1)
            0x1d, 0x40, 0x00, 0x24, 0x00, 10,  # SBCS field, underlined
            4, 0x52, 0, 0x08,  # Read MDT unlock
        ])
        conn.sendall(build_gds(2, body))

        acc = b""
        while not stop.is_set():
            try:
                chunk = conn.recv(1024)
            except socket.timeout:
                continue
            if not chunk:
                break
            acc += chunk
            if b"\x12\xa0" in acc and b"\xff\xef" in acc:
                win_body = bytes([
                    4, 0x11, 0, 0x08,
                    0x11, 5, 10,
                    0x15, 0x00, 0x09, 0xd9, 0x51, 0x80, 0x00, 0x00, 0x06, 0x18,
                    4, 0x52, 0, 0x08,
                ])
                conn.sendall(build_gds(2, win_body))
                acc = b""
    except OSError:
        pass
    finally:
        conn.close()


def http_json(url: str, method: str = "GET", body: dict | None = None, origin: str = "") -> dict:
    data = json.dumps(body).encode("utf-8") if body is not None else None
    headers = {"Origin": origin} if origin else {}
    if data is not None:
        headers["Content-Type"] = "application/json"
    req = urllib.request.Request(url, data=data, headers=headers, method=method)
    with urllib.request.urlopen(req, timeout=5) as resp:
        return json.loads(resp.read().decode("utf-8"))


def main() -> int:
    server_bin = find_server_binary()
    host_port = free_port()
    server_port = free_port()
    stop_host = threading.Event()
    threading.Thread(target=run_synthetic_5250_host, args=(host_port, stop_host), daemon=True).start()

    with tempfile.TemporaryDirectory() as tmp:
        state_dir = Path(tmp) / "state"
        server_proc = subprocess.Popen(
            [str(server_bin), "--port", str(server_port), "--state-dir", str(state_dir), "--web-root", str(ROOT / "ui" / "dist")],
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
        )
        try:
            origin = f"http://127.0.0.1:{server_port}"
            for _ in range(50):
                try:
                    urllib.request.urlopen(f"{origin}/healthz", timeout=1).read()
                    break
                except Exception:
                    time.sleep(0.1)
            else:
                raise RuntimeError("rs5250-server did not become healthy")

            cur = http_json(f"{origin}/api/settings?scope=shared", origin=origin)
            http_json(
                f"{origin}/api/settings?scope=shared",
                method="PUT",
                origin=origin,
                body={
                    "version": cur["version"],
                    "configuration": {
                        "systems": [{
                            "id": "e2e5250",
                            "label": "E2E 5250",
                            "endpoint": {"host": "127.0.0.1", "port": host_port, "security": "plaintext"},
                        }],
                        "sessions": [{
                            "id": "seu930",
                            "label": "SEU 930",
                            "system": "e2e5250",
                            "kind": "display",
                            "ccsid": 930,
                        }],
                    },
                },
            )

            Gtk.init([])
            win = Gtk.Window(title="rs5250-dom-e2e")
            win.set_default_size(1280, 800)
            webview = WebKit2.WebView()
            win.add(webview)
            win.show_all()

            result_box: dict = {"done": False, "error": None}

            def eval_js(script: str, callback) -> None:
                webview.evaluate_javascript(
                    f"JSON.stringify((() => {{ {script} }})())",
                    -1,
                    None,
                    None,
                    None,
                    lambda wv, res: _on_js(wv, res, callback),
                )

            def _on_js(wv, res, callback) -> None:
                try:
                    val = wv.evaluate_javascript_finish(res)
                    text = val.to_string() if val else "null"
                    parsed = json.loads(text) if text and text != "undefined" else None
                    callback(parsed, None)
                except Exception as exc:
                    callback(None, exc)

            def fail(msg: str) -> None:
                result_box["error"] = msg
                result_box["done"] = True
                Gtk.main_quit()

            def succeed() -> None:
                result_box["done"] = True
                Gtk.main_quit()

            step_state = {"phase": "connect", "ticks": 0}

            def tick() -> bool:
                if result_box["done"]:
                    return False
                step_state["ticks"] += 1
                if step_state["ticks"] > 120:
                    eval_js(
                        "return {href: location.href, body: (document.body.innerText||'').slice(0,300), inputs: document.querySelectorAll('input.grid-input').length};",
                        lambda v, e: fail(f"Timeout in phase {step_state['phase']}: {v} / {e}"),
                    )
                    return False

                phase = step_state["phase"]
                if phase == "connect":
                    eval_js(
                        """
                        const inputs = document.querySelectorAll('input.grid-input').length;
                        if (inputs >= 2) return 'ready';
                        const btns = [...document.querySelectorAll('button')];
                        const connect = btns.find(b => b.textContent && b.textContent.includes('接続'));
                        if (connect) { connect.click(); return 'clicked_connect'; }
                        const sys = [...document.querySelectorAll('button, [role="button"], .card, .sys-card')].find(el => el.textContent && el.textContent.includes('E2E 5250'));
                        if (sys) { sys.click(); return 'clicked_sys'; }
                        return 'waiting';
                        """,
                        lambda v, e: _after_connect(v, e),
                    )
                elif phase == "check_dom":
                    step_state["phase"] = "checking_dom"
                    eval_js(
                        """
                        // 1. Attribute cell at row 2 col 1 must NOT have underline
                        const rows = document.querySelectorAll('.grid-row');
                        const row2 = rows[1];
                        const firstCell = row2 ? row2.querySelector('.grid-span, span') : null;
                        const style = firstCell ? getComputedStyle(firstCell) : null;
                        const attrOk = !!(firstCell && style
                            && !firstCell.classList.contains('underline')
                            && !firstCell.classList.contains('u')
                            && !(style.textDecorationLine || '').includes('underline')
                            && !(parseFloat(style.borderBottomWidth || '0') > 0 && style.borderBottomStyle !== 'none'));

                        // 2. DBCS Open input field copy must contain 'あ' and NO NUL (\\u0000)
                        const input = document.querySelector('input.grid-input');
                        let copied = null;
                        if (input) {
                            input.focus();
                            input.setSelectionRange(0, input.value.length);
                            const dt = { setData(type, val) { if (type === 'text/plain') copied = val; } };
                            const ev = new Event('copy', {bubbles: true, cancelable: true});
                            Object.defineProperty(ev, 'clipboardData', {value: dt});
                            input.dispatchEvent(ev);
                        }
                        const copyText = copied !== null ? copied : (input ? input.value : '');
                        const dbcsCopyOk = copyText.includes('あ') && !copyText.includes('\\u0000');

                        // 3. Submit Enter over live WebSocket
                        const inputs = document.querySelectorAll('input.grid-input');
                        const target = inputs[1] || inputs[0];
                        if (target) {
                            target.focus();
                            target.dispatchEvent(new KeyboardEvent('keydown', {key: 'Enter', code: 'Enter', bubbles: true, cancelable: true}));
                        }
                        return {attrOk, dbcsCopyOk, copyText, copied, attrCls: firstCell ? firstCell.className : null};
                        """,
                        lambda v, e: _after_check_dom(v, e),
                    )
                elif phase == "wait_window":
                    eval_js(
                        """
                        const bodyText = document.body.innerText || '';
                        const hasFalseNotice = bodyText.includes('画面が更新されたため、未送信の入力を取り消しました');
                        const winCount = document.querySelectorAll('.gui-window, .gui-window-border').length;
                        return {hasFalseNotice, winCount};
                        """,
                        lambda v, e: _after_wait_window(v, e),
                    )
                return True

            def _after_connect(v, e):
                if e:
                    fail(f"JS error during connect: {e}")
                elif v == "ready":
                    step_state["phase"] = "check_dom"

            def _after_check_dom(v, e):
                if e:
                    fail(f"JS error during check_dom: {e}")
                elif not v or not v.get("attrOk"):
                    fail(f"Attribute cell underline check failed: {v}")
                elif not v.get("dbcsCopyOk"):
                    fail(f"DBCS copy check failed: {v}")
                else:
                    step_state["phase"] = "wait_window"

            def _after_wait_window(v, e):
                if e:
                    fail(f"JS error during wait_window: {e}")
                elif v and v.get("hasFalseNotice"):
                    fail("False draft-cancelled notice appeared after Enter over WebSocket!")
                elif v and v.get("winCount", 0) > 0:
                    succeed()

            webview.load_uri(f"{origin}/")
            GLib.timeout_add(150, tick)
            Gtk.main()
            win.destroy()

            if result_box["error"]:
                raise AssertionError(result_box["error"])
            print("PASS: Real-WebView (WebKit2) DOM E2E (WebSocket, attr cell, DBCS copy, Enter->WINDOW, no false notice)")
            return 0
        finally:
            stop_host.set()
            server_proc.terminate()
            server_proc.wait(timeout=5)


if __name__ == "__main__":
    raise SystemExit(main())
