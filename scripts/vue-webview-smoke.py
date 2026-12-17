#!/usr/bin/env python3
"""Cross-platform (Linux WebKitGTK 4.1 / Windows Edge WebView2 CDP) E2E smoke for reused Vue (ui/dist).

Drives unmodified `ts5250-server` (Node-free PATH) serving unmodified `ui/dist/` against synthetic
loopback 5250/3270/VT/Printer peers covering all acceptance paths migrated from `web/`.
"""
from __future__ import annotations

import argparse
import importlib.util
import json
import os
from pathlib import Path
import queue
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
import time
import urllib.error
import urllib.request

ROOT = Path(__file__).resolve().parents[1]
ADMIN_USER = "testadmin"
ADMIN_PASS = "SyntheticVuePass-98765"
LIMIT = 20.0
HPT_PAYLOAD = b"\x1bE\x1b&l0OHELLO-HPT-VUE-PAYLOAD\x0c"
SCS_PAYLOAD = b"\x2b\xd2\x04\x40\x00\x00" + "VUE SCS REPORT".encode("cp037") + b"\x0c"


def load_module(name: str, rel: str):
    spec = importlib.util.spec_from_file_location(name, ROOT / rel)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def read_exact(sock: socket.socket, n: int) -> bytes:
    buf = bytearray()
    while len(buf) < n:
        chunk = sock.recv(n - len(buf))
        if not chunk:
            raise EOFError(f"expected {n} bytes, got {len(buf)}")
        buf.extend(chunk)
    return bytes(buf)


def send_eor(sock: socket.socket, body: bytes) -> None:
    out = bytearray()
    for b in body:
        out.append(b)
        if b == 0xFF:
            out.append(0xFF)
    out.extend(b"\xff\xef")
    sock.sendall(out)


def recv_eor(sock: socket.socket) -> bytes:
    buf = bytearray()
    while True:
        b = read_exact(sock, 1)[0]
        if b == 0xFF:
            nxt = read_exact(sock, 1)[0]
            if nxt == 0xEF:
                return bytes(buf)
            if nxt == 0xFF:
                buf.append(0xFF)
        else:
            buf.append(b)


def host_write_5250(sock: socket.socket, payload: bytes) -> None:
    length = len(payload) + 10
    hdr = bytes([(length >> 8) & 0xFF, length & 0xFF, 0x12, 0xA0, 0x00, 0x00, 0x04, 0x00, 0x00, 0x02])
    send_eor(sock, hdr + payload)


def host_read_5250(sock: socket.socket) -> bytes:
    rec = recv_eor(sock)
    assert len(rec) >= 10 and rec[2:4] == b"\x12\xa0", f"bad 5250 record {rec[:10].hex()}"
    return rec[10:]


def printer_record(opcode: int, flags: int, payload: bytes = b"", diagnostic: int = 0) -> bytes:
    size = (len(payload) + 10).to_bytes(2, "big")
    rec = size + bytes([0x12, 0xA0, diagnostic, 0, 4, flags, 0, opcode]) + payload
    return rec.replace(b"\xff", b"\xff\xff") + b"\xff\xef"


def peer_5250_keyboard(listener: socket.socket, events: queue.Queue) -> None:
    try:
        with listener.accept()[0] as peer:
            peer.settimeout(LIMIT)
            peer.sendall(bytes.fromhex("fffd00fffb00"))
            assert read_exact(peer, 6) == bytes.fromhex("fffb00fffd00")
            host_write_5250(peer, bytes.fromhex("04f30005d97000"))
            cap = host_read_5250(peer)
            assert len(cap) == 71 and cap[:8] == bytes.fromhex("0000880044d97080")
            setup = bytes.fromhex("04110008110101") + "KEYTEST".encode("cp037")
            setup += bytes.fromhex("1104091d48002000061106091d4800270006")
            setup += "HIDDEN".encode("cp037") + bytes.fromhex("13040a")
            host_write_5250(peer, setup + bytes.fromhex("04520008"))
            events.put("5250-screen")
            reply1 = host_read_5250(peer)
            assert reply1[2] == 0xF1, f"expected Enter AID 0xf1, got {reply1[:3].hex()}"
            assert bytes.fromhex("11040a") + "AB".encode("cp037") in reply1
            assert bytes.fromhex("11060a") + "HIDDEN".encode("cp037") in reply1
            # Re-unlock keyboard with second screen for F3 AID verification
            host_write_5250(peer, setup + bytes.fromhex("04520008"))
            events.put("5250-enter-ok")
            reply2 = host_read_5250(peer)
            assert reply2[2] == 0x33, f"expected F3 AID 0x33, got {reply2[:3].hex()}"
            events.put("5250-f3-ok")
            assert peer.recv(1) == b""
            events.put("5250-closed")
    except Exception as exc:
        events.put(exc)


def peer_5250_extended(listener: socket.socket, events: queue.Queue) -> None:
    try:
        with listener.accept()[0] as peer:
            peer.settimeout(LIMIT)
            peer.sendall(bytes.fromhex("fffd00fffb00"))
            assert read_exact(peer, 6) == bytes.fromhex("fffb00fffd00")
            host_write_5250(peer, bytes.fromhex("04f30005d97000"))
            cap = host_read_5250(peer)
            assert len(cap) == 71 and cap[53:55] == bytes.fromhex("0fc8")
            push = bytes.fromhex("11100e15001cd950000000412000000000050101000000000810000080c1c2c3")
            bar = bytes.fromhex("11051415000fd95300000000012c0000006408")
            button = bytes.fromhex("15000bd95500000040020031")
            window = bytes.fromhex("110a25150011d9510000000514081080000000e6c9")
            grid = bytes.fromhex("150016d960012000200004000b000005050101ffff0101")
            setup = bytes.fromhex("04110008110101") + "EXT5250".encode("cp037")
            setup += bytes.fromhex("1104091d48002000061106091d4800270006")
            setup += "HIDDEN".encode("cp037") + bytes.fromhex("13040a")
            host_write_5250(peer, setup + push + bar + button + window + grid + bytes.fromhex("04520008"))
            events.put("ext-screen")
            # 1. Receive pointer AID (left click on row 9 col 18 -> 1-based 9,18 -> AID 0x31)
            ptr = host_read_5250(peer)
            assert ptr[2] == 0x31, f"expected pointer AID 0x31, got {ptr[:6].hex()}"
            events.put("ext-pointer-ok")
            # 2. Send standalone scrollbar screen & expect scrollbar click/drag reply (0xD9 / 0xF5 / 0xF4)
            host_write_5250(peer, bytes.fromhex("044004110008110101") + "SCROLL".encode("cp037")
                            + bar + bytes.fromhex("13010304520008"))
            events.put("ext-scroll-screen")
            sb = host_read_5250(peer)
            assert sb[2] in (0xD9, 0xF4, 0xF5), f"expected scrollbar AID, got {sb[:6].hex()}"
            events.put("ext-scrollbar-ok")
            # 3. Partial save/restore round-trip
            host_write_5250(peer, bytes.fromhex("041160000403140500010a"))
            saved = host_read_5250(peer)
            assert saved.startswith(bytes.fromhex("041300000413")), f"missing partial save {saved[:8].hex()}"
            host_write_5250(peer, bytes.fromhex("0440") + saved + bytes.fromhex("0411000804520008"))
            events.put("ext-restore-ok")
            assert peer.recv(1) == b""
            events.put("ext-closed")
    except Exception as exc:
        events.put(exc)


def peer_tn3270(listener: socket.socket, events: queue.Queue) -> None:
    try:
        with listener.accept()[0] as peer:
            peer.settimeout(LIMIT)
            peer.sendall(bytes.fromhex("fffd19fffb19fffd00fffb00"))
            assert read_exact(peer, 12) == bytes.fromhex("fffb19fffd19fffb00fffd00")
            setup = bytes.fromhex("7ec21de0c1c2c311404a1dc0131140501dcc")
            setup += "HIDDEN".encode("cp037") + bytes.fromhex("11405e1de0")
            peer.sendall(setup + b"\xff\xef")
            events.put("3270-ready")
            aid = recv_eor(peer)
            assert aid[0] == 0x7D, f"expected 3270 Enter 0x7d, got {aid[:4].hex()}"
            assert bytes.fromhex("11404bd8") in aid
            events.put("3270-reply-ok")
            assert peer.recv(1) == b""
            events.put("3270-closed")
    except Exception as exc:
        events.put(exc)


def peer_vt(listener: socket.socket, events: queue.Queue) -> None:
    try:
        with listener.accept()[0] as peer:
            peer.settimeout(LIMIT)
            peer.sendall(bytes.fromhex("fffd1f"))
            assert read_exact(peer, 3) == bytes.fromhex("fffb1f")
            # Initial NAWS subnegotiation
            naws = read_exact(peer, 9)
            assert naws[:3] == b"\xff\xfa\x1f" and naws[7:9] == b"\xff\xf0"
            peer.sendall(b"\x1b[48;2;20;44;69mVT OK\x1b[0m\x1b[?2004h")
            events.put("vt-ready")
            received = bytearray()
            deadline = time.monotonic() + LIMIT
            got_keys = False
            got_paste = False
            got_resize = False
            while time.monotonic() < deadline and not (got_keys and got_paste and got_resize):
                chunk = peer.recv(4096)
                if not chunk:
                    break
                received.extend(chunk)
                if not got_keys and b"hi" in received:
                    got_keys = True
                    events.put("vt-typed")
                if not got_paste and b"\x1b[200~PASTE\x1b[201~" in received:
                    got_paste = True
                    events.put("vt-pasted")
                if not got_resize and b"\xff\xfa\x1f" in received:
                    got_resize = True
                    events.put("vt-resized")
            assert got_keys and got_paste and got_resize, f"vt incomplete: {received!r}"
            # Wait for close
            while True:
                if peer.recv(1024) == b"":
                    break
            events.put("vt-closed")
    except Exception as exc:
        events.put(exc)


def peer_printer_scs(listener: socket.socket, events: queue.Queue, device_name: bytes = b"PRT01", confirm: bool = True) -> None:
    try:
        with listener.accept()[0] as peer:
            peer.settimeout(LIMIT)
            peer.sendall(bytes.fromhex("fffd00fffb00"))
            assert read_exact(peer, 6) == bytes.fromhex("fffb00fffd00")
            startup = bytearray(b"\x40" * 62)
            startup[6:10] = "I902".encode("cp037")
            dev = device_name.decode("ascii").encode("cp037")
            startup[18:18 + len(dev)] = dev
            peer.sendall(printer_record(0, 0, bytes(startup), 0x90))
            peer.sendall(printer_record(1, 0, SCS_PAYLOAD))
            expected = bytes.fromhex("000a12a0010204000001")
            assert recv_eor(peer) == expected
            peer.sendall(printer_record(1, 8))
            if confirm:
                events.put("printer-scs-sent")
                assert recv_eor(peer) == expected
                events.put("printer-scs-eoj-ok")
            else:
                assert recv_eor(peer) == expected
                events.put("printer-scs-sent")
            while peer.recv(1024):
                pass
            events.put("printer-scs-closed")
    except Exception as exc:
        events.put(exc)


def peer_printer_hpt(listener: socket.socket, events: queue.Queue) -> None:
    try:
        with listener.accept()[0] as peer:
            peer.settimeout(LIMIT)
            peer.sendall(bytes.fromhex("fffd00fffb00"))
            assert read_exact(peer, 6) == bytes.fromhex("fffb00fffd00")
            startup = bytearray(b"\x40" * 62)
            startup[6:10] = "I902".encode("cp037")
            startup[18:23] = "HPT01".encode("cp037")
            peer.sendall(printer_record(0, 0, bytes(startup), 0x90))
            peer.sendall(printer_record(1, 0, HPT_PAYLOAD))
            expected = bytes.fromhex("000a12a0010204000001")
            assert recv_eor(peer) == expected
            peer.sendall(printer_record(1, 8))
            events.put("printer-hpt-sent")
            reply = recv_eor(peer)
            assert len(reply) >= 10, f"bad HPT reply {reply.hex()}"
            events.put("printer-hpt-eoj-ok")
            while peer.recv(1024):
                pass
            events.put("printer-hpt-closed")
    except Exception as exc:
        events.put(exc)


def peer_associated_display(listener: socket.socket, events: queue.Queue, expected_assoc: bytes) -> None:
    try:
        with listener.accept()[0] as peer:
            peer.settimeout(LIMIT)
            peer.sendall(b"\xff\xfd\x27")
            assert read_exact(peer, 3) == b"\xff\xfb\x27"
            peer.sendall(b"\xff\xfa\x27\x01\x03IBMASSOCPRT\xff\xf0")
            if expected_assoc == b"":
                expected = b"\xff\xfa\x27\x00\x03IBMASSOCPRT\xff\xf0"
            else:
                expected = b"\xff\xfa\x27\x00\x03IBMASSOCPRT\x01" + expected_assoc + b"\xff\xf0"
            got = read_exact(peer, len(expected))
            assert got == expected, f"IBMASSOCPRT mismatch: got {got!r} want {expected!r}"
            peer.sendall(bytes.fromhex("fffd00fffb00"))
            assert read_exact(peer, 6) == bytes.fromhex("fffb00fffd00")
            host_write_5250(peer, bytes.fromhex("04f30005d97000"))
            _ = host_read_5250(peer)
            setup = bytes.fromhex("04110008110101") + "ASSOCOK".encode("cp037")
            setup += bytes.fromhex("1104091d480020000613040a")
            host_write_5250(peer, setup + bytes.fromhex("04520008"))
            events.put("assoc-display-ready")
            while peer.recv(1024):
                pass
            events.put("assoc-display-closed")
    except Exception as exc:
        events.put(exc)


def peer_printer_fail(listener: socket.socket, events: queue.Queue) -> None:
    try:
        with listener.accept()[0] as peer:
            peer.close()
        events.put("assoc-fail-peer-closed")
    except Exception as exc:
        events.put(exc)


def expect_event(q: queue.Queue, name: str) -> None:
    val = q.get(timeout=LIMIT)
    if isinstance(val, Exception):
        raise val
    assert val == name, f"expected event {name!r}, got {val!r}"


def http_req(origin: str, method: str, path: str, body=None, cookie: str | None = None):
    data = None if body is None else json.dumps(body).encode("utf-8")
    headers = {"Origin": origin.rstrip("/")}
    if data is not None:
        headers["Content-Type"] = "application/json"
    if cookie:
        headers["Cookie"] = cookie
    req = urllib.request.Request(origin.rstrip("/") + path, data=data, headers=headers, method=method)
    try:
        with urllib.request.urlopen(req, timeout=LIMIT) as resp:
            raw = resp.read()
            c = resp.headers.get("Set-Cookie")
            return resp.status, raw, c.split(";", 1)[0] if c else None
    except urllib.error.HTTPError as err:
        return err.code, err.read(), None


def eval_expr(driver, expr: str):
    return driver.eval_js(f"return ({expr});")


def wait_js(driver, expr: str, desc: str, timeout: float = LIMIT):
    deadline = time.monotonic() + timeout
    last = None
    while time.monotonic() < deadline:
        last = eval_expr(driver, expr)
        if last:
            return last
        driver.pump(0.05)
    raise AssertionError(f"timed out waiting for {desc}; last={last!r}")


def start_server(binary: Path, web_root: Path, state_dir: Path, env: dict):
    init = subprocess.run(
        [str(binary), "account-init", "--state-dir", str(state_dir), "--user", ADMIN_USER],
        input=(ADMIN_PASS + "\n").encode("ascii"),
        capture_output=True,
        env=env,
        timeout=LIMIT,
    )
    assert init.returncode == 0, f"account-init failed: {init.stderr.decode(errors='replace')}"
    proc = subprocess.Popen(
        [str(binary), "--web-root", str(web_root), "--state-dir", str(state_dir), "--accounts"],
        stdin=subprocess.DEVNULL,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.PIPE,
        env=env,
    )
    origin = None
    deadline = time.monotonic() + LIMIT
    while time.monotonic() < deadline:
        line = proc.stderr.readline().decode("utf-8", errors="replace").strip()
        if line.startswith("listen http://127.0.0.1:"):
            origin = line.split(" ", 1)[1]
            break
        if proc.poll() is not None:
            raise RuntimeError("ts5250-server exited early")
    assert origin is not None, "ts5250-server did not print listen URL"
    return proc, origin


def configure_all_sessions(origin: str, ports: dict[str, int]) -> str:
    st, _, cookie = http_req(origin, "POST", "/api/access/sessions", {"id": ADMIN_USER, "password": ADMIN_PASS})
    assert st == 201 and cookie, f"signin failed: {st}"
    st, raw, _ = http_req(origin, "GET", "/api/settings?scope=personal", cookie=cookie)
    assert st == 200
    ver = json.loads(raw)["version"]
    systems = [
        {"id": f"sys_{k}", "label": f"Sys-{k}", "endpoint": {"host": "127.0.0.1", "port": p, "security": "plaintext"}}
        for k, p in ports.items()
    ]
    sessions = [
        {"id": "s_5250_key", "label": "Vue5250Key", "system": "sys_key", "kind": "display", "ccsid": 37, "device": None},
        {"id": "s_5250_ext", "label": "Vue5250Ext", "system": "sys_ext", "kind": "display", "ccsid": 37, "device": None,
         "display_options": {"protocol": "tn5250", "enhanced": True}},
        {"id": "s_3270", "label": "Vue3270", "system": "sys_3270", "kind": "tn3270", "ccsid": 37, "device": None,
         "display_options": {"protocol": "tn3270", "model": 5}},
        {"id": "s_vt", "label": "VueVT", "system": "sys_vt", "kind": "vt", "ccsid": None, "device": None,
         "display_options": {"protocol": "vt", "rows": 25, "columns": 81}},
        {"id": "s_prt_scs", "label": "VuePrtSCS", "system": "sys_prt_scs", "kind": "printer", "ccsid": 37, "device": "PRT01",
         "printer_options": {"output_mode": "confirm"}},
        {"id": "s_prt_hpt", "label": "VuePrtHPT", "system": "sys_prt_hpt", "kind": "printer", "ccsid": 37, "device": "HPT01",
         "printer_options": {"output_mode": "confirm", "transform_to": "*HP4"}},
        {"id": "s_assoc_prt", "label": "VueAssocPrt", "system": "sys_assoc_prt", "kind": "printer", "ccsid": 37, "device": "ASSOCP1"},
        {"id": "s_assoc_disp", "label": "VueAssocDisp", "system": "sys_assoc_disp", "kind": "display", "ccsid": 37, "device": None,
         "display_options": {"protocol": "tn5250", "associated_printer": {"kind": "session", "session": "s_assoc_prt"}}},
        {"id": "s_fail_prt", "label": "VueFailPrt", "system": "sys_fail_prt", "kind": "printer", "ccsid": 37, "device": "FAILP1"},
        {"id": "s_fail_disp", "label": "VueFailDisp", "system": "sys_fail_disp", "kind": "display", "ccsid": 37, "device": None,
         "display_options": {"protocol": "tn5250", "associated_printer": {"kind": "session", "session": "s_fail_prt"}}},
    ]
    st, body, _ = http_req(
        origin, "PUT", "/api/settings?scope=personal",
        {"version": ver, "configuration": {"systems": systems, "sessions": sessions}},
        cookie=cookie,
    )
    assert st == 200, f"PUT settings failed: {st} {body.decode(errors='replace')}"
    return cookie


def click_launcher_session(driver, system_label: str, session_label: str) -> None:
    wait_js(
        driver,
        f"""(() => {{
          const cards = [...document.querySelectorAll('.launcher .card')];
          const ses = cards.find(c => c.textContent && c.textContent.includes({json.dumps(session_label)}));
          if (ses) {{
            const btn = ses.querySelector('.actions .btn');
            if (btn) {{ btn.click(); return true; }}
          }}
          const sysCard = cards.find(c => c.textContent && c.textContent.includes({json.dumps(system_label)}));
          if (sysCard) {{
            const b = sysCard.querySelector('.actions .btn') || sysCard.querySelector('button');
            if (b) {{ b.click(); return false; }}
          }}
          const sysCrumb = document.querySelector('.crumbs .crumb');
          if (sysCrumb && !sysCrumb.disabled) sysCrumb.click();
          return false;
        }})()""",
        f"open session {session_label}",
    )


def close_active_tab(driver) -> None:
    wait_js(
        driver,
        """(() => {
          const btn = document.querySelector('.tab.active button.x, button.x[title="閉じる"]');
          if (!btn) return false;
          btn.click();
          return true;
        })()""",
        "close active tab",
    )


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--server", type=Path, default=ROOT / ("target/debug/ts5250-server.exe" if sys.platform == "win32" else "target/debug/ts5250-server"))
    parser.add_argument("--web-root", type=Path, default=ROOT / "ui/dist")
    args = parser.parse_args()

    custom = load_module("customization_smoke", "scripts/customization-webview-smoke.py")
    windows = sys.platform == "win32"

    # Allocate 10 loopback listeners for all scenarios
    keys = ["key", "ext", "3270", "vt", "prt_scs", "prt_hpt", "assoc_prt", "assoc_disp", "fail_prt", "fail_disp"]
    listeners: dict[str, socket.socket] = {}
    ports: dict[str, int] = {}
    for k in keys:
        s = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        s.bind(("127.0.0.1", 0))
        s.listen(2)
        listeners[k] = s
        ports[k] = s.getsockname()[1]

    ev = {k: queue.Queue() for k in keys}
    threads = [
        threading.Thread(target=peer_5250_keyboard, args=(listeners["key"], ev["key"]), daemon=True),
        threading.Thread(target=peer_5250_extended, args=(listeners["ext"], ev["ext"]), daemon=True),
        threading.Thread(target=peer_tn3270, args=(listeners["3270"], ev["3270"]), daemon=True),
        threading.Thread(target=peer_vt, args=(listeners["vt"], ev["vt"]), daemon=True),
        threading.Thread(target=peer_printer_scs, args=(listeners["prt_scs"], ev["prt_scs"], b"PRT01", True), daemon=True),
        threading.Thread(target=peer_printer_hpt, args=(listeners["prt_hpt"], ev["prt_hpt"]), daemon=True),
        threading.Thread(target=peer_printer_scs, args=(listeners["assoc_prt"], ev["assoc_prt"], b"ASSOCP1", False), daemon=True),
        threading.Thread(target=peer_associated_display, args=(listeners["assoc_disp"], ev["assoc_disp"], b"ASSOCP1"), daemon=True),
        threading.Thread(target=peer_printer_fail, args=(listeners["fail_prt"], ev["fail_prt"]), daemon=True),
        threading.Thread(target=peer_associated_display, args=(listeners["fail_disp"], ev["fail_disp"], b""), daemon=True),
    ]
    for t in threads:
        t.start()

    with tempfile.TemporaryDirectory(prefix="ts5250-vue-webview-smoke-") as tmp:
        tmp_path = Path(tmp)
        env = {k: v for k, v in os.environ.items() if not any(w in k.upper() for w in ("AS400", "PUB400", "SECRET", "TS5250_STATE_KEY"))}
        env["PATH"] = str(Path(env["SYSTEMROOT"]) / "System32") if windows else str(tmp_path / "empty-path")
        if not windows:
            (tmp_path / "empty-path").mkdir()
        assert all(shutil.which(t, path=env["PATH"]) is None for t in ("node", "npm", "npx"))

        proc, origin = start_server(args.server, args.web_root, tmp_path / "state", env)
        driver = None
        try:
            cookie = configure_all_sessions(origin, ports)
            driver = custom._WindowsEdgeHarness(origin) if windows else custom._LinuxWebKitHarness(origin)

            # 0. Sign in via Vue LoginView
            wait_js(driver, "Boolean(document.querySelector('.login form [autocomplete=username]'))", "login form")
            driver.eval_js(f"""(() => {{
              const u = document.querySelector('.login form [autocomplete=username]');
              const p = document.querySelector('.login form [autocomplete=current-password]');
              const set = (el, val) => {{
                el.value = val;
                el.dispatchEvent(new Event('input', {{bubbles: true}}));
              }};
              set(u, {json.dumps(ADMIN_USER)});
              set(p, {json.dumps(ADMIN_PASS)});
              document.querySelector('.login form button').click();
            }})()""")
            wait_js(driver, "Boolean(document.querySelector('.launcher'))", "launcher after signin")

            # 1. 5250 Keyboard (hidden mask, text, Enter, F3, disconnect)
            click_launcher_session(driver, "Sys-key", "Vue5250Key")
            expect_event(ev["key"], "5250-screen")
            wait_js(driver, "document.querySelectorAll('.grid .grid-input').length === 2", "5250 2 fields")
            hidden_ok = eval_expr(driver, """(() => {
              const inputs = [...document.querySelectorAll('.grid .grid-input')];
              return !inputs[1].value.includes('HIDDEN') && !document.querySelector('.grid').textContent.includes('HIDDEN');
            })()""")
            assert hidden_ok is True, "5250 hidden field was not masked"
            driver.eval_js("""(() => {
              const inp = document.querySelector('input.grid-input:not([readonly])');
              inp.focus();
              for (const ch of 'AB') {
                inp.dispatchEvent(new KeyboardEvent('keydown', {key: ch, bubbles: true, cancelable: true}));
              }
              inp.dispatchEvent(new KeyboardEvent('keydown', {key: 'Enter', code: 'Enter', bubbles: true, cancelable: true}));
            })()""")
            expect_event(ev["key"], "5250-enter-ok")
            driver.pump(0.2)
            driver.eval_js("""(() => {
              const pane = document.querySelector('.pane');
              pane.focus();
              pane.dispatchEvent(new KeyboardEvent('keydown', {key: 'F3', code: 'F3', bubbles: true, cancelable: true}));
            })()""")
            expect_event(ev["key"], "5250-f3-ok")
            close_active_tab(driver)
            expect_event(ev["key"], "5250-closed")

            # 2. 5250 Extended (selection, scrollbar, pointer, partial restore)
            click_launcher_session(driver, "Sys-ext", "Vue5250Ext")
            expect_event(ev["ext"], "ext-screen")
            wait_js(driver, "Boolean(document.querySelector('.gui-selection') && document.querySelector('.gui-scrollbar'))", "extended GUI controls")
            # Send pointer click at 1-based row 9 col 18 (button region)
            driver.eval_js("""(() => {
              const grid = document.querySelector('.grid');
              const rect = grid.getBoundingClientRect();
              const cs = getComputedStyle(grid);
              const padX = parseFloat(cs.paddingLeft) || 0;
              const padY = parseFloat(cs.paddingTop) || 0;
              const ruler = grid.querySelector('.grid-ruler');
              const ch = ruler ? ruler.getBoundingClientRect().width / 10 : parseFloat(cs.fontSize) * 0.6;
              const lh = parseFloat(cs.fontSize) * 1.25;
              const x = rect.left + padX + (18 - 0.5) * ch;
              const y = rect.top + padY + (9 - 0.5) * lh;
              grid.dispatchEvent(new MouseEvent('click', {bubbles: true, cancelable: true, clientX: x, clientY: y, button: 0, detail: 1}));
            })()""")
            expect_event(ev["ext"], "ext-pointer-ok")
            expect_event(ev["ext"], "ext-scroll-screen")
            wait_js(driver, "Boolean(document.querySelector('.grid')?.textContent.includes('SCROLL') && document.querySelector('.gui-scrollbar'))", "scrollbar screen")
            driver.eval_js("""(() => {
              const sb = document.querySelector('.gui-scrollbar');
              const r = sb.getBoundingClientRect();
              sb.dispatchEvent(new PointerEvent('pointerdown', {bubbles: true, cancelable: true, pointerId: 1, button: 0, clientX: r.left + 2, clientY: r.top + 2}));
              sb.dispatchEvent(new PointerEvent('pointerup', {bubbles: true, cancelable: true, pointerId: 1, button: 0, clientX: r.left + 2, clientY: r.top + 2}));
            })()""")
            expect_event(ev["ext"], "ext-scrollbar-ok")
            expect_event(ev["ext"], "ext-restore-ok")
            close_active_tab(driver)
            expect_event(ev["ext"], "ext-closed")

            # 3. TN3270
            click_launcher_session(driver, "Sys-3270", "Vue3270")
            expect_event(ev["3270"], "3270-ready")
            wait_js(driver, "document.querySelectorAll('.grid .grid-input').length >= 1", "3270 fields")
            masked_3270 = eval_expr(driver, "!document.querySelector('.grid').textContent.includes('HIDDEN')")
            assert masked_3270 is True, "3270 hidden field leaked"
            driver.eval_js("""(() => {
              const inp = document.querySelector('input.grid-input:not([readonly])');
              inp.focus();
              inp.dispatchEvent(new KeyboardEvent('keydown', {key: 'Q', bubbles: true, cancelable: true}));
              inp.dispatchEvent(new KeyboardEvent('keydown', {key: 'Enter', code: 'Enter', bubbles: true, cancelable: true}));
            })()""")
            expect_event(ev["3270"], "3270-reply-ok")
            close_active_tab(driver)
            expect_event(ev["3270"], "3270-closed")

            # 4. VT (keys, bracketed paste, ResizeObserver resize)
            click_launcher_session(driver, "Sys-vt", "VueVT")
            expect_event(ev["vt"], "vt-ready")
            wait_js(driver, "Boolean(document.querySelector('.vt-pane') && document.querySelector('.vt-body').textContent.includes('VT OK'))", "VT OK text")
            driver.pump(0.4)
            driver.eval_js("""(() => {
              const pane = document.querySelector('.vt-pane');
              pane.focus();
              pane.dispatchEvent(new KeyboardEvent('keydown', {key: 'h', bubbles: true, cancelable: true}));
            })()""")
            driver.pump(0.25)
            driver.eval_js("""(() => {
              const pane = document.querySelector('.vt-pane');
              pane.dispatchEvent(new KeyboardEvent('keydown', {key: 'i', bubbles: true, cancelable: true}));
            })()""")
            driver.pump(0.25)
            driver.eval_js("""(() => {
              const pane = document.querySelector('.vt-pane');
              const dt = new DataTransfer();
              dt.setData('text/plain', 'PASTE');
              pane.dispatchEvent(new ClipboardEvent('paste', {clipboardData: dt, bubbles: true, cancelable: true}));
            })()""")
            driver.pump(0.25)
            driver.eval_js("""(() => {
              const sc = document.querySelector('.vt-scroll');
              if (sc) { sc.style.width = '500px'; sc.style.height = '320px'; }
            })()""")
            vt_seen = set()
            deadline = time.monotonic() + LIMIT
            while len(vt_seen) < 3 and time.monotonic() < deadline:
                try:
                    val = ev["vt"].get_nowait()
                    if isinstance(val, Exception):
                        raise val
                    vt_seen.add(val)
                except queue.Empty:
                    driver.pump(0.05)
            assert vt_seen == {"vt-typed", "vt-pasted", "vt-resized"}, f"vt events mismatch: {vt_seen}"
            close_active_tab(driver)
            expect_event(ev["vt"], "vt-closed")

            # 5. Printer SCS (preview iframe, file download, print focus return, EOJ dialog Esc/confirm)
            click_launcher_session(driver, "Sys-prt_scs", "VuePrtSCS")
            expect_event(ev["prt_scs"], "printer-scs-sent")
            wait_js(driver, """(() => {
              const f = document.querySelector('iframe.native-preview');
              return Boolean(f && f.contentDocument && f.contentDocument.querySelector('.page .pg'));
            })()""", "SCS iframe preview")
            scs_href = wait_js(driver, "document.querySelector('[data-native-printer-download]')?.getAttribute('href') || ''", "SCS download href")
            st_dl, body_dl, _ = http_req(origin, "GET", scs_href, cookie=cookie)
            assert st_dl == 200 and b"VUE SCS REPORT" in body_dl, f"SCS file download mismatch: {st_dl}"
            # Verify print button triggers iframe print and returns focus without sending EOJ
            print_ok = eval_expr(driver, """(() => {
              const f = document.querySelector('iframe.native-preview');
              let printed = false;
              f.contentWindow.print = () => { printed = true; };
              const btn = document.querySelector('[data-native-printer-print]');
              btn.click();
              return printed && document.activeElement === btn;
            })()""")
            assert print_ok is True, "SCS print or focus return failed"
            assert ev["prt_scs"].empty(), "EOJ was sent on print!"
            # EOJ dialog cancel -> no EOJ sent, focus returns
            driver.eval_js("document.querySelector('[data-native-printer-written]').click()")
            wait_js(driver, "Boolean(document.querySelector('[data-native-printer-confirm]')?.open)", "EOJ dialog open")
            driver.eval_js("document.querySelector('[data-native-printer-dismiss]').click()")
            wait_js(driver, "!document.querySelector('[data-native-printer-confirm]')?.open", "EOJ dialog dismissed")
            assert ev["prt_scs"].empty(), "EOJ was sent on dialog dismiss!"
            # EOJ dialog confirm -> NO_ERROR sent & outcome displayed
            driver.eval_js("document.querySelector('[data-native-printer-written]').click()")
            wait_js(driver, "Boolean(document.querySelector('[data-native-printer-confirm]')?.open)", "EOJ dialog reopen")
            driver.eval_js("document.querySelector('[data-native-printer-accept]').click()")
            expect_event(ev["prt_scs"], "printer-scs-eoj-ok")
            wait_js(driver, "Boolean(document.querySelector('[data-native-printer-outcome]')?.textContent.includes('ホストに応答を送信しました'))", "SCS outcome")
            close_active_tab(driver)
            expect_event(ev["prt_scs"], "printer-scs-closed")

            # 6. Printer HPT (non-preview, exact .prn download, cancel EOJ)
            click_launcher_session(driver, "Sys-prt_hpt", "VuePrtHPT")
            expect_event(ev["prt_hpt"], "printer-hpt-sent")
            wait_js(driver, "Boolean(document.querySelector('.viewer-empty.raw')?.textContent.includes('ホスト変換済み'))", "HPT non-preview")
            hpt_href = wait_js(driver, "document.querySelector('[data-native-printer-download]')?.getAttribute('href') || ''", "HPT download href")
            st_hpt, body_hpt, _ = http_req(origin, "GET", hpt_href, cookie=cookie)
            assert st_hpt == 200 and body_hpt == HPT_PAYLOAD, f"HPT payload mismatch: {st_hpt} {body_hpt!r}"
            driver.eval_js("document.querySelector('[data-native-printer-cancel]').click()")
            wait_js(driver, "Boolean(document.querySelector('[data-native-printer-confirm]')?.open)", "HPT dialog open")
            driver.eval_js("document.querySelector('[data-native-printer-accept]').click()")
            expect_event(ev["prt_hpt"], "printer-hpt-eoj-ok")
            close_active_tab(driver)
            expect_event(ev["prt_hpt"], "printer-hpt-closed")

            # 7. Associated printer (display -> associated printer -> return to display -> close both)
            click_launcher_session(driver, "Sys-assoc_disp", "VueAssocDisp")
            expect_event(ev["assoc_disp"], "assoc-display-ready")
            expect_event(ev["assoc_prt"], "printer-scs-sent")
            wait_js(driver, "Boolean(document.querySelector('[data-native-associated-printer]'))", "associated printer button")
            driver.eval_js("document.querySelector('[data-native-associated-printer]').click()")
            wait_js(driver, """(() => {
              const f = document.querySelector('iframe.native-preview');
              return Boolean(f && f.contentDocument && f.contentDocument.querySelector('.page .pg'));
            })()""", "associated printer preview")
            driver.eval_js("document.querySelector('[data-native-return-display]').click()")
            wait_js(driver, "Boolean(document.querySelector('.grid') && document.querySelector('[data-native-associated-printer]'))", "returned to display")
            close_active_tab(driver)
            expect_event(ev["assoc_disp"], "assoc-display-closed")
            expect_event(ev["assoc_prt"], "printer-scs-closed")

            # 8. Associated printer failure fallback + notice
            click_launcher_session(driver, "Sys-fail_disp", "VueFailDisp")
            expect_event(ev["fail_prt"], "assoc-fail-peer-closed")
            expect_event(ev["fail_disp"], "assoc-display-ready")
            wait_js(driver, """(() => {
              const txt = document.body.textContent || '';
              return txt.includes('関連付けるプリンター') && txt.includes('関連付けなし');
            })()""", "associated printer failure notice")
            close_active_tab(driver)
            expect_event(ev["fail_disp"], "assoc-display-closed")

            # 9. Logout & unauthenticated /file check
            driver.eval_js("document.querySelector('.whoami button')?.click()")
            wait_js(driver, "Boolean(document.querySelector('.account .foot button'))", "logout button")
            driver.eval_js("document.querySelector('.account .foot button').click()")
            wait_js(driver, "Boolean(document.querySelector('.login form'))", "returned to login")
            st_after, _, _ = http_req(origin, "GET", hpt_href)
            assert st_after == 401, f"expected 401 after logout, got {st_after}"

            print(json.dumps({
                "os": "windows" if windows else "linux",
                "webview": "edge-cdp" if windows else "webkitgtk-4.1",
                "ui": "reused-vue-dist",
                "node_free_server": True,
                "5250_keyboard": True,
                "5250_extended": True,
                "tn3270": True,
                "vt_keys_paste_resize": True,
                "printer_scs_preview_download_print_eoj": True,
                "printer_hpt_nonpreview_download_eoj": True,
                "associated_printer_switch_return_close": True,
                "associated_printer_failure_fallback_notice": True,
                "logout_revokes_access": True,
            }), flush=True)
            return 0
        finally:
            if driver is not None:
                driver.close()
            if proc.poll() is None:
                proc.terminate()
                try:
                    proc.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    proc.kill()
            for s in listeners.values():
                s.close()


if __name__ == "__main__":
    raise SystemExit(main())
