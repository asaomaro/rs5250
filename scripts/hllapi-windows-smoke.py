#!/usr/bin/env python3
"""Real Windows native DLL (`ts5250hllapi.dll` via `ctypes.WinDLL`) E2E smoke (T13.hllapi).

Boots `ts5250-server.exe` under a Node-free PATH with `--accounts`, connects a TN5250
display session to a synthetic loopback host (visible field + non-display password field),
and drives `WinHLLAPI` / `hllapi` directly through the compiled Windows DLL.
"""
from __future__ import annotations

import argparse
import ctypes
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
from urllib.error import HTTPError
from urllib.request import Request, urlopen

if sys.platform != "win32":
    raise SystemExit("scripts/hllapi-windows-smoke.py must be run on native Windows Python")

sys.stdout.reconfigure(encoding="utf-8", errors="replace")
sys.stderr.reconfigure(encoding="utf-8", errors="replace")

TEST_STATE_KEY_HEX = "0102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f20"


def build_node_free_env() -> dict[str, str]:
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
    ):
        if key in os.environ:
            env[key] = os.environ[key]
    env["PATH"] = node_free_path
    env["TS5250_STATE_KEY"] = TEST_STATE_KEY_HEX
    return env


def http_json(
    origin: str,
    method: str,
    path: str,
    payload: dict | None = None,
    cookie: str | None = None,
) -> tuple[int, dict, str | None]:
    data = json.dumps(payload).encode("utf-8") if payload is not None else None
    headers = {"Origin": origin}
    if data is not None:
        headers["Content-Type"] = "application/json"
    if cookie:
        headers["Cookie"] = cookie
    req = Request(origin + path, data=data, headers=headers, method=method)
    try:
        with urlopen(req, timeout=10.0) as resp:
            raw = resp.read().decode("utf-8", errors="replace")
            set_cookie = resp.headers.get("Set-Cookie")
            cookie_val = set_cookie.split(";", 1)[0] if set_cookie else None
            return resp.status, (json.loads(raw) if raw.strip() else {}), cookie_val
    except HTTPError as err:
        raw = err.read().decode("utf-8", errors="replace")
        return err.code, (json.loads(raw) if raw.strip() else {}), None


def build_tn5250_gds_record(opcode: int, data: bytes) -> bytes:
    # 10-byte GDS header: length (2 BE), record_type (0x12A0), reserved (2), var_hdr_len (4), flags (2), opcode (1)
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


def start_synthetic_tn5250_host() -> tuple[int, queue.Queue[bytes], threading.Thread]:
    listener = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    listener.bind(("127.0.0.1", 0))
    listener.listen(1)
    port = listener.getsockname()[1]
    received: queue.Queue[bytes] = queue.Queue()

    def serve() -> None:
        try:
            listener.settimeout(15.0)
            conn, _ = listener.accept()
            with conn:
                conn.settimeout(10.0)
                conn.sendall(bytes([255, 253, 24]))
                conn.recv(256)
                conn.sendall(bytes([255, 250, 24, 1, 255, 240]))
                conn.recv(256)
                conn.sendall(bytes([255, 253, 19, 255, 251, 19, 255, 253, 0, 255, 251, 0]))
                conn.recv(256)

                wtd = bytes([
                    0x04, 0x40, 0x04, 0x11, 0x00, 0x08,
                    0x11, 2, 10, 0xE2, 0xC9, 0xC7, 0xD5, 0xD6, 0xD5,  # "SIGNON"
                    0x11, 5, 10, 0x1D, 0x40, 0x00, 0x20, 0x00, 0x06,  # visible field (5,11) len 6
                    0x11, 7, 10, 0x1D, 0x40, 0x00, 0x27, 0x00, 0x06,  # hidden field (7,11) len 6
                    0xE2, 0xC5, 0xC3, 0xD9, 0xC5, 0xE3,               # "SECRET"
                    0x13, 5, 11,                                      # IC (5,11)
                ])
                conn.sendall(build_tn5250_gds_record(2, wtd))
                conn.sendall(build_tn5250_gds_record(2, bytes([0x04, 0x52, 0x00, 0x00])))

                acc = bytearray()
                deadline = time.monotonic() + 10.0
                while time.monotonic() < deadline:
                    chunk = conn.recv(512)
                    if not chunk:
                        break
                    acc.extend(chunk)
                    if b"\xFF\xEF" in acc:
                        break
                received.put(bytes(acc))
        finally:
            listener.close()

    t = threading.Thread(target=serve, daemon=True)
    t.start()
    return port, received, t


def dll_call(fn, func_num: int, data: bytes = b"", buf_cap: int | None = None, pos: int = 0) -> tuple[int, int, bytes]:
    cap = len(data) if buf_cap is None else max(buf_cap, len(data))
    f = ctypes.c_int(func_num)
    l = ctypes.c_int(cap)
    r = ctypes.c_int(pos)
    if cap > 0:
        buf = ctypes.create_string_buffer(cap)
        if data:
            ctypes.memmove(buf, data, len(data))
        fn(ctypes.byref(f), buf, ctypes.byref(l), ctypes.byref(r))
        written = max(0, min(l.value, cap))
        return r.value, l.value, bytes(buf.raw[:written])
    else:
        fn(ctypes.byref(f), None, ctypes.byref(l), ctypes.byref(r))
        return r.value, l.value, b""


def main() -> int:
    parser = argparse.ArgumentParser(description="Windows native ts5250hllapi.dll E2E smoke")
    default_target = Path(os.environ.get("TEMP", r"C:\Temp")) / "rs5250-win-target" / "debug"
    parser.add_argument("--server-bin", type=Path, default=default_target / "ts5250-server.exe")
    parser.add_argument("--dll-path", type=Path, default=default_target / "ts5250hllapi.dll")
    args = parser.parse_args()

    if not args.server_bin.is_file():
        raise SystemExit(f"missing server binary: {args.server_bin}")
    if not args.dll_path.is_file():
        raise SystemExit(f"missing HLLAPI DLL: {args.dll_path}")

    base = Path(tempfile.mkdtemp(prefix="rs5250-hllapi-win-"))
    web_root = base / "web"
    state_dir = base / "state"
    web_root.mkdir()
    (web_root / "index.html").write_text("<!doctype html><main/>", encoding="utf-8")

    env = build_node_free_env()

    # Bootstrap administrator account
    init_proc = subprocess.run(
        [str(args.server_bin), "account-init", "--state-dir", str(state_dir), "--user", "testadmin"],
        input="AdminPassphrase123!\n",
        env=env,
        capture_output=True,
        encoding="utf-8",
        errors="replace",
        timeout=15,
    )
    assert init_proc.returncode == 0, f"account-init failed: {init_proc.stderr!r}"

    host_port, aid_q, host_thread = start_synthetic_tn5250_host()

    server = subprocess.Popen(
        [
            str(args.server_bin),
            "--web-root",
            str(web_root),
            "--state-dir",
            str(state_dir),
            "--accounts",
            "--port",
            "0",
        ],
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        encoding="utf-8",
        errors="replace",
        creationflags=subprocess.CREATE_NEW_PROCESS_GROUP,
    )

    try:
        # Read ready URL from stderr ("listen http://127.0.0.1:<port>/")
        origin = None
        assert server.stderr is not None
        deadline = time.monotonic() + 15.0
        while time.monotonic() < deadline:
            line = server.stderr.readline()
            if not line:
                break
            line = line.strip()
            if line.startswith("listen http://127.0.0.1:"):
                origin = line.split(" ", 1)[1].rstrip("/")
                break
        assert origin is not None, "ts5250-server.exe did not report ready URL"

        # Sign in admin, create alice & bob, mint bearer tokens
        st, _, admin_cookie = http_json(origin, "POST", "/api/access/sessions", {"id": "testadmin", "password": "AdminPassphrase123!"})
        assert st == 201 and admin_cookie
        for u, pw in (("alice", "AlicePassphrase123!"), ("bob", "BobPassphrase1234!")):
            st, _, _ = http_json(origin, "POST", "/api/accounts", {"id": u, "password": pw, "role": "user"}, cookie=admin_cookie)
            assert st == 200

        st, _, alice_cookie = http_json(origin, "POST", "/api/access/sessions", {"id": "alice", "password": "AlicePassphrase123!"})
        assert st == 201 and alice_cookie

        st, tok_a, _ = http_json(origin, "POST", "/api/accounts/alice/bearer", None, cookie=admin_cookie)
        assert st == 200
        alice_token = tok_a["bearer"]
        st, tok_b, _ = http_json(origin, "POST", "/api/accounts/bob/bearer", None, cookie=admin_cookie)
        assert st == 200
        bob_token = tok_b["bearer"]

        # Save personal display session & start terminal as alice
        st, settings_get, _ = http_json(origin, "GET", "/api/settings", None, cookie=alice_cookie)
        assert st == 200
        st, _, _ = http_json(
            origin,
            "PUT",
            "/api/settings",
            {
                "version": settings_get["version"],
                "configuration": {
                    "systems": [{
                        "id": "sys1",
                        "label": "Sys1",
                        "endpoint": {"host": "127.0.0.1", "port": host_port, "security": "plaintext"},
                    }],
                    "sessions": [{
                        "id": "disp1",
                        "label": "Disp1",
                        "system": "sys1",
                        "kind": "display",
                        "ccsid": None,
                        "device": None,
                    }],
                },
            },
            cookie=alice_cookie,
        )
        assert st == 200
        st, started, _ = http_json(origin, "POST", "/api/terminals", {"session": "disp1"}, cookie=alice_cookie)
        assert st == 202
        handle = started["handle"]

        # Wait until screen is published
        deadline = time.monotonic() + 10.0
        while time.monotonic() < deadline:
            st, snap, _ = http_json(origin, "GET", f"/api/terminals/{handle}", cookie=alice_cookie)
            if st == 200 and snap.get("view"):
                break
            time.sleep(0.05)
        else:
            raise RuntimeError("timed out waiting for TN5250 view")

        # Load real compiled Windows DLL via ctypes.WinDLL
        dll = ctypes.WinDLL(str(args.dll_path))
        win_hllapi = dll.WinHLLAPI
        win_hllapi.argtypes = [
            ctypes.POINTER(ctypes.c_int),
            ctypes.c_char_p,
            ctypes.POINTER(ctypes.c_int),
            ctypes.POINTER(ctypes.c_int),
        ]
        win_hllapi.restype = None

        os.environ["TS5250_HLLAPI_URL"] = f"{origin}/api/hllapi"

        # 1. Unauthenticated -> rc == 9 (HRC_SYSTEM_ERROR)
        os.environ.pop("TS5250_API_TOKEN", None)
        rc, _, _ = dll_call(win_hllapi, 10, buf_cap=64)
        assert rc == 9, f"expected rc=9 when unauthenticated, got {rc}"

        # 2. Bob cannot see or connect to Alice's session
        os.environ["TS5250_API_TOKEN"] = bob_token
        rc, length, data = dll_call(win_hllapi, 10, buf_cap=64)
        assert rc == 0 and length == 0 and data == b""
        rc, _, _ = dll_call(win_hllapi, 1, data=b"A", buf_cap=1)
        assert rc == 1, f"expected rc=1 for bob connecting to alice's session, got {rc}"

        # 3. Alice queries sessions, connects to 'A', checks status & masked screen
        os.environ["TS5250_API_TOKEN"] = alice_token
        rc, length, data = dll_call(win_hllapi, 10, buf_cap=64)
        assert rc == 0 and length == 12 and data[0:1] == b"A" and data[9:10] == b"H"

        rc, _, _ = dll_call(win_hllapi, 1, data=b"A", buf_cap=1)
        assert rc == 0

        rc, length, st_bytes = dll_call(win_hllapi, 22, buf_cap=18)
        assert rc == 0 and length == 18
        rows, cols = struct.unpack_from("<HH", st_bytes, 12)
        assert (rows, cols) == (24, 80)

        rc, length, ps_bytes = dll_call(win_hllapi, 5, buf_cap=1920)
        assert rc == 0 and length == 1920
        ps_text = ps_bytes.decode("utf-8")
        assert "SIGNON" in ps_text
        assert "SECRET" not in ps_text, "hidden password field leaked via HLLAPI COPY_PS"

        # COPY_PS_TO_STR
        rc, length, sub_bytes = dll_call(win_hllapi, 8, buf_cap=6, pos=90)
        assert rc == 0 and length == 6 and sub_bytes == b"SIGNON"

        # Buffer truncation -> rc == 6 (HRC_DATA_ERROR)
        rc, length, trunc = dll_call(win_hllapi, 5, buf_cap=10)
        assert rc == 6 and length == 10 and len(trunc) == 10

        # 4. SET_CURSOR -> QUERY_CURSOR_LOC -> SEND_KEY("USER01@E") -> host receives Enter + USER01
        rc, _, _ = dll_call(win_hllapi, 40, pos=331)
        assert rc == 0
        rc, cur_pos, _ = dll_call(win_hllapi, 7)
        assert rc == 0 and cur_pos == 331

        rc, _, _ = dll_call(win_hllapi, 3, data=b"USER01@E", buf_cap=8)
        assert rc == 0

        wire = aid_q.get(timeout=5.0)
        assert 0xF1 in wire, f"missing Enter AID 0xF1 in {wire.hex()}"
        assert bytes([0xE4, 0xE2, 0xC5, 0xD9, 0xF0, 0xF1]) in wire, f"missing EBCDIC USER01 in {wire.hex()}"

        # 5. Unknown function -> rc == 10
        rc, _, _ = dll_call(win_hllapi, 999)
        assert rc == 10

        # 6. DISCONNECT_PS -> rc == 0; subsequent COPY_PS -> rc == 1; RESET_SYSTEM -> rc == 0
        rc, _, _ = dll_call(win_hllapi, 2)
        assert rc == 0
        rc, _, _ = dll_call(win_hllapi, 5, buf_cap=64)
        assert rc == 1
        rc, _, _ = dll_call(win_hllapi, 21)
        assert rc == 0

        # Clean shutdown
        server.send_signal(signal.CTRL_BREAK_EVENT)
        exit_code = server.wait(timeout=15)
        assert exit_code == 0, f"expected server clean exit 0, got {exit_code}"
        host_thread.join(timeout=5.0)

        print(
            json.dumps(
                {
                    "ok": True,
                    "node_free_path": True,
                    "dll_loaded": args.dll_path.name,
                    "unauth_rc": 9,
                    "cross_user_rejected": True,
                    "hidden_field_masked": True,
                    "truncation_rc": 6,
                    "send_key_enter_wire": True,
                    "unknown_fn_rc": 10,
                    "disconnect_and_reset": True,
                    "server_exit_code": exit_code,
                },
                ensure_ascii=False,
            )
        )
        return 0
    finally:
        os.environ.pop("TS5250_HLLAPI_URL", None)
        os.environ.pop("TS5250_API_TOKEN", None)
        if server.poll() is None:
            server.terminate()
            try:
                server.wait(timeout=5)
            except subprocess.TimeoutExpired:
                server.kill()
        shutil.rmtree(base, ignore_errors=True)


if __name__ == "__main__":
    raise SystemExit(main())
