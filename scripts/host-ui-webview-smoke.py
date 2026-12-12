#!/usr/bin/env python3
"""Real Linux WebKitGTK WebView end-to-end smoke for reused Vue host service panes (T13.host-ui-linux).

Runs unmodified `ts5250-server` (Node-free PATH) serving unmodified `ui/dist/` against synthetic
loopback IBM i Hostserver peers via a test-only port-injecting reverse proxy.
"""
import argparse
import base64
import hashlib
import http.client
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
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
import urllib.parse
import urllib.request

if sys.platform != "win32":
    import gi

    gi.require_version("Gtk", "3.0")
    gi.require_version("WebKit2", "4.1")
    from gi.repository import GLib, Gtk, WebKit2  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
SYNTHETIC_HOST_PASS = "SYNTHETIC_HOST_UI_SECRET_88"
ADMIN_PASS = "AdminPass-12345678"

LEGACY_URL_PREFIXES = (
    "/api/host/list/",
    "/api/host/action",
    "/api/host/sql/warm",
    "/api/host/sql/explain",
    "/api/host/ifs/limits",
    "/api/host/spools",
    "/api/host/spool/content",
    "/api/host/spool/pdf",
    "/api/host/spool/html",
    "/api/host/command/template",
    "/api/host/command/build",
    "/api/host/command/run",
)


# ---------------------------------------------------------------------------
# Synthetic IBM i Hostserver wire helpers
# ---------------------------------------------------------------------------

def ebcdic37_padded(text: str, length: int) -> bytes:
    out = bytearray(b"\x40" * length)
    for i, ch in enumerate(text[:length]):
        b = ord(ch)
        if ord("A") <= b <= ord("I"):
            out[i] = 0xC1 + (b - ord("A"))
        elif ord("J") <= b <= ord("R"):
            out[i] = 0xD1 + (b - ord("J"))
        elif ord("S") <= b <= ord("Z"):
            out[i] = 0xE2 + (b - ord("S"))
        elif ord("0") <= b <= ord("9"):
            out[i] = 0xF0 + (b - ord("0"))
        elif ch == "*":
            out[i] = 0x5C
        elif ch == "-":
            out[i] = 0x60
        else:
            out[i] = 0x40
    return bytes(out)


def ebcdic37_nul(text: str) -> bytes:
    return ebcdic37_padded(text, len(text)) + b"\x00"


def wire_frame(server_id: int, req_rep_id: int, corr: int, template: bytes, params: list) -> bytes:
    body = bytearray(template)
    for cp, payload in params:
        body.extend(struct.pack(">IH", len(payload) + 6, cp))
        body.extend(payload)
    total = 20 + len(body)
    hdr = struct.pack(">IHHIIHH", total, 0, server_id, 0, corr, len(template), req_rep_id)
    return hdr + bytes(body)


def read_exact(sock: socket.socket, n: int) -> bytes:
    buf = bytearray()
    while len(buf) < n:
        chunk = sock.recv(n - len(buf))
        if not chunk:
            raise EOFError("unexpected EOF")
        buf.extend(chunk)
    return bytes(buf)


def read_frame(sock: socket.socket) -> bytes:
    hdr = read_exact(sock, 20)
    total = struct.unpack(">I", hdr[:4])[0]
    return hdr + read_exact(sock, total - 20)


def frame_corr(frame: bytes) -> int:
    return struct.unpack(">I", frame[12:16])[0]


def frame_id(frame: bytes) -> int:
    return struct.unpack(">H", frame[18:20])[0]


def serve_bootstrap(sock: socket.socket, server_id: int) -> None:
    r1 = read_frame(sock)
    seed_tpl = b"\x00\x00\x00\x00" + bytes([8, 7, 6, 5, 4, 3, 2, 1])
    sock.sendall(wire_frame(server_id, 0xF001, frame_corr(r1), seed_tpl, []))
    r2 = read_frame(sock)
    sock.sendall(wire_frame(server_id, 0xF002, frame_corr(r2), b"\x00\x00\x00\x00", []))


def db_reply(corr: int, cls: int, code: int, params: list) -> bytes:
    buf = bytearray(40)
    buf[6:8] = b"\xe0\x04"
    buf[12:16] = struct.pack(">I", corr)
    buf[16:20] = bytes([0, 20, 0x28, 0])
    buf[20:22] = struct.pack(">H", 0x4000)
    buf[34:36] = struct.pack(">H", cls)
    buf[36:40] = struct.pack(">i", code)
    for cp, payload in params:
        buf.extend(struct.pack(">IH", len(payload) + 6, cp))
        buf.extend(payload)
    buf[0:4] = struct.pack(">I", len(buf))
    return bytes(buf)


def print_values(entries: list) -> bytes:
    table_end = 4 + len(entries) * 12
    out = bytearray(table_end)
    out[0:2] = struct.pack(">H", len(entries))
    out[2:4] = struct.pack(">H", 12)
    for idx, (attr_id, kind, data) in enumerate(entries):
        at = 4 + idx * 12
        offset = len(out) + 6
        out[at : at + 12] = struct.pack(">HHII", attr_id, kind, len(data), offset)
        out.extend(data)
    return bytes(out)


def print_reply(corr: int, role: int, verb: int, flags: int, rc: int, params: list) -> bytes:
    tpl = struct.pack(">HIHI", verb, flags, rc, 0)
    return wire_frame(0xE003, role | 0x8000, corr, tpl, params)


def start_listener(handler):
    sock = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    sock.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    sock.bind(("127.0.0.1", 0))
    sock.listen(16)
    port = sock.getsockname()[1]

    def loop():
        while True:
            try:
                conn, _ = sock.accept()
            except OSError:
                break
            threading.Thread(target=_safe_handle, args=(handler, conn), daemon=True).start()

    threading.Thread(target=loop, daemon=True).start()
    return port, sock


def _safe_handle(handler, conn):
    try:
        conn.settimeout(10)
        with conn:
            handler(conn)
    except Exception:
        pass


def handle_signon(conn: socket.socket):
    req = read_frame(conn)
    if frame_id(req) != 0x7003:
        return
    conn.sendall(
        wire_frame(
            0xE009,
            0xF003,
            0,
            struct.pack(">I", 0),
            [
                (0x1101, struct.pack(">I", 0x00070501)),
                (0x1102, struct.pack(">H", 18)),
                (0x1103, bytes([8, 7, 6, 5, 4, 3, 2, 1])),
                (0x1119, bytes([2])),
            ],
        )
    )
    try:
        read_frame(conn)
    except EOFError:
        pass


def wrap_qgy_param(payload: bytes) -> bytes:
    used = len(payload)
    while used > 0 and payload[used - 1] == 0:
        used -= 1
    return struct.pack(">IH", len(payload), 12) + payload[:used]


def serve_qgy_single_page(conn: socket.socket, row: bytes, row_len: int, include_first: bool):
    def info(first: int, ret: int) -> bytes:
        o = bytearray(80)
        o[0:4] = struct.pack(">i", 1)
        o[4:8] = struct.pack(">i", ret)
        o[8:12] = bytes([0, 0xFF, 0x55, 0xAA])
        o[12:16] = struct.pack(">i", row_len)
        o[16] = 0xC3
        o[30] = 0xF2
        o[32:36] = struct.pack(">i", ret * row_len)
        o[36:40] = struct.pack(">i", first)
        return bytes(o)

    api_ok = b"\x00" * 8
    open_req = read_frame(conn)
    conn.sendall(
        wire_frame(
            0xE008,
            0x8003,
            frame_corr(open_req),
            bytes([0, 0, 0, 2]),
            [(0x1103, wrap_qgy_param(info(0, 0))), (0x1103, wrap_qgy_param(api_ok))],
        )
    )
    get_req = read_frame(conn)
    conn.sendall(
        wire_frame(
            0xE008,
            0x8003,
            frame_corr(get_req),
            bytes([0, 0, 0, 3]),
            [
                (0x1103, wrap_qgy_param(row)),
                (0x1103, wrap_qgy_param(info(1, 1))),
                (0x1103, wrap_qgy_param(api_ok)),
            ],
        )
    )
    close_req = read_frame(conn)
    conn.sendall(
        wire_frame(
            0xE008,
            0x8003,
            frame_corr(close_req),
            bytes([0, 0, 0, 1]),
            [(0x1103, wrap_qgy_param(api_ok))],
        )
    )
    try:
        read_frame(conn)
    except EOFError:
        pass


def handle_cmd_or_list(mode: str):
    cmd_calls = {"n": 0}

    def _h(conn: socket.socket):
        if mode == "command":
            cmd_calls["n"] += 1
            if cmd_calls["n"] == 2:
                # Simulate host authentication/request refusal -> HTTP 422 HOST_REJECTED
                r1 = read_frame(conn)
                seed_tpl = b"\x00\x00\x00\x00" + bytes([8, 7, 6, 5, 4, 3, 2, 1])
                conn.sendall(wire_frame(0xE008, 0xF001, frame_corr(r1), seed_tpl, []))
                r2 = read_frame(conn)
                conn.sendall(wire_frame(0xE008, 0xF002, frame_corr(r2), struct.pack(">I", 0x00020001), []))
                return
        serve_bootstrap(conn, 0xE008)
        a = read_frame(conn)
        tpl = bytearray(16)
        tpl[2:6] = struct.pack(">I", 37)
        tpl[14:16] = struct.pack(">H", 11)
        conn.sendall(wire_frame(0xE008, 0x8001, frame_corr(a), bytes(tpl), []))
        if mode == "command":
            c = read_frame(conn)
            conn.sendall(wire_frame(0xE008, 0x8002, frame_corr(c), b"\x00\x00\x00\x00", []))
            try:
                read_frame(conn)
            except EOFError:
                pass
        elif mode == "objects":
            row = (
                ebcdic37_padded("QGYCLST", 10)
                + ebcdic37_padded("QSYS", 10)
                + ebcdic37_padded("*PGM", 10)
                + bytes([0xF0, 0, 0, 0, 0, 0])
            )
            serve_qgy_single_page(conn, row, 36, True)
        elif mode == "spools":
            row = bytearray(136)
            for start, end, text in [
                (0, 10, "SPOOLJOB"),
                (10, 20, "USER"),
                (20, 26, "000123"),
                (26, 36, "QSYSPRT"),
                (44, 51, "1261101"),
                (51, 57, "012345"),
                (58, 68, "TESTSYS"),
                (68, 78, "REPORT"),
                (78, 88, "*STD"),
                (88, 98, "QPRINT"),
                (98, 108, "QUSRSYS"),
                (128, 129, "5"),
            ]:
                row[start:end] = ebcdic37_padded(text, end - start)
            for start, val in [(36, 7), (40, 1), (112, 4), (116, 1024), (120, 2), (124, 1)]:
                row[start : start + 4] = struct.pack(">i", val)
            serve_qgy_single_page(conn, bytes(row), 136, False)

    return _h


def handle_database(conn: socket.socket):
    serve_bootstrap(conn, 0xE004)
    attrs = bytearray(118)
    attrs[2:4] = struct.pack(">h", 5)
    attrs[6:8] = struct.pack(">h", 2)
    attrs[21:23] = struct.pack(">H", 37)
    attrs[52:62] = ebcdic37_padded("V7R5M00005", 10)
    for _ in range(2):
        r = read_frame(conn)
        conn.sendall(db_reply(frame_corr(r), 0, 0, [(0x3804, bytes(attrs))]))
    rpb = read_frame(conn)
    conn.sendall(db_reply(frame_corr(rpb), 0, 0, []))
    prep = read_frame(conn)
    meta = bytearray(80)
    meta[4:8] = struct.pack(">i", 1)
    meta[12:16] = struct.pack(">i", 4)
    meta[18:20] = struct.pack(">H", 497)
    meta[20:24] = struct.pack(">i", 4)
    meta[30] = 0xF0
    conn.sendall(db_reply(frame_corr(prep), 0, 0, [(0x380D, b""), (0x380C, bytes(meta))]))
    ex = read_frame(conn)
    sqlca = bytearray(136)
    sqlca[131:136] = b"\xf0" * 5
    conn.sendall(db_reply(frame_corr(ex), 0, 0, [(0x3807, bytes(sqlca)), (0x380C, bytes(meta))]))
    fetch = read_frame(conn)
    end_sqlca = bytearray(sqlca)
    end_sqlca[12:16] = struct.pack(">i", 100)
    row = bytearray(26)
    row[0:4] = struct.pack(">i", 1)
    row[4:8] = struct.pack(">i", 1)
    row[8:10] = struct.pack(">h", 1)
    row[10:12] = struct.pack(">h", 2)
    row[16:20] = struct.pack(">i", 4)
    row[22:26] = struct.pack(">i", 42)
    conn.sendall(db_reply(frame_corr(fetch), 1, 100, [(0x3807, bytes(end_sqlca)), (0x380E, bytes(row))]))
    while True:
        try:
            f = read_frame(conn)
        except EOFError:
            break
        if frame_id(f) == 0x7006:
            break
        conn.sendall(db_reply(frame_corr(f), 0, 0, []))


def handle_ifs(conn: socket.socket):
    serve_bootstrap(conn, 0xE002)
    a = read_frame(conn)
    atpl = bytearray(10)
    atpl[2:4] = struct.pack(">H", 16)
    atpl[6:10] = struct.pack(">I", 65536)
    conn.sendall(wire_frame(0xE002, 0x8009, frame_corr(a), bytes(atpl), [(10, struct.pack(">H", 1200))]))
    req = read_frame(conn)
    rid = frame_id(req)
    if rid == 0x000A:  # list
        rtpl = bytearray(93)
        rtpl[0:2] = struct.pack(">H", 1)
        rtpl[34:36] = struct.pack(">H", 1)
        rtpl[57:61] = bytes([1, 2, 3, 4])
        rtpl[61:69] = struct.pack(">q", 16)
        name_u16 = "doc.txt".encode("utf-16-be")
        conn.sendall(wire_frame(0xE002, 0x8005, frame_corr(req), bytes(rtpl), [(2, name_u16)]))
        conn.sendall(wire_frame(0xE002, 0x8001, frame_corr(req), bytes([0, 0, 0, 18]), []))
    else:  # open -> OA2 content tag (0x000A) -> read -> eof -> close
        otpl = bytearray(77)
        otpl[2:6] = bytes([1, 2, 3, 4])
        payload = b"hello-ifs-native"
        otpl[69:77] = struct.pack(">Q", len(payload))
        conn.sendall(wire_frame(0xE002, 0x8002, frame_corr(req), bytes(otpl), []))
        nxt = read_frame(conn)
        if frame_id(nxt) == 0x000A:  # OA2 content CCSID query (level 16 -> offset 134)
            oa2 = bytearray(136)
            oa2[134:136] = struct.pack(">H", 1208)
            conn.sendall(wire_frame(0xE002, 0x8005, frame_corr(nxt), bytes(8), [(15, bytes(oa2))]))
            r1 = read_frame(conn)
        else:
            r1 = nxt
        conn.sendall(wire_frame(0xE002, 0x8003, frame_corr(r1), bytes([0, 0, 0, 0]), [(5, payload)]))
        r2 = read_frame(conn)
        conn.sendall(wire_frame(0xE002, 0x8001, frame_corr(r2), bytes([0, 0, 0, 22]), []))
        cl = read_frame(conn)
        conn.sendall(wire_frame(0xE002, 0x8004, frame_corr(cl), bytes(8), []))


def handle_print(conn: socket.socket):
    serve_bootstrap(conn, 0xE003)
    r1 = read_frame(conn)
    conn.sendall(print_reply(frame_corr(r1), 8, 15, 0, 0, [(8, print_values([(138, 3, struct.pack(">i", 37))]))]))
    r2 = read_frame(conn)
    conn.sendall(print_reply(frame_corr(r2), 8, 14, 0, 28, []))
    r3 = read_frame(conn)
    details = print_values(
        [
            (59, 5, ebcdic37_nul("QNPSERVS")),
            (60, 5, ebcdic37_nul("000001")),
            (62, 5, ebcdic37_nul("QUSER")),
            (141, 5, ebcdic37_nul("V7R5M0")),
        ]
    )
    conn.sendall(print_reply(frame_corr(r3), 8, 15, 0, 0, [(8, details)]))
    r4 = read_frame(conn)
    conn.sendall(print_reply(frame_corr(r4), 1, 2, 0, 0, [(12, b"HANDLE01")]))
    r5 = read_frame(conn)
    sattrs = print_values(
        [
            (90, 5, ebcdic37_nul("*SCS")),
            (125, 3, struct.pack(">i", 12)),
            (334, 3, struct.pack(">i", 37)),
        ]
    )
    conn.sendall(print_reply(frame_corr(r5), 1, 15, 0, 0, [(8, sattrs)]))
    r6 = read_frame(conn)
    conn.sendall(print_reply(frame_corr(r6), 1, 3, 0x40000000, 0, [(9, b"SPOOL-LINE-1")]))
    r7 = read_frame(conn)
    conn.sendall(print_reply(frame_corr(r7), 1, 3, 0x40000000, 19, []))
    r8 = read_frame(conn)
    conn.sendall(print_reply(frame_corr(r8), 1, 5, 0, 0, []))


# ---------------------------------------------------------------------------
# Test-only reverse proxy (records every URL and injects loopback ports for /api/host/*)
# ---------------------------------------------------------------------------

def start_proxy(backend_host: str, backend_port: int, route_ports: dict, seen_paths: list):
    backend_origin = f"http://{backend_host}:{backend_port}"

    class ProxyHandler(BaseHTTPRequestHandler):
        def log_message(self, format, *args):
            pass

        def _forward(self):
            seen_paths.append((self.command, self.path))
            length = int(self.headers.get("Content-Length", "0"))
            body = self.rfile.read(length) if length > 0 else b""
            if self.command == "POST" and self.path in route_ports and body:
                try:
                    data = json.loads(body.decode("utf-8"))
                    if isinstance(data, dict) and "ports" not in data:
                        data["ports"] = route_ports[self.path]
                        body = json.dumps(data).encode("utf-8")
                except Exception:
                    pass
            headers = {}
            for k, v in self.headers.items():
                lk = k.lower()
                if lk in ("host", "origin", "content-length", "connection"):
                    continue
                headers[k] = v
            headers["Host"] = f"{backend_host}:{backend_port}"
            if "Origin" in self.headers:
                headers["Origin"] = backend_origin
            if body:
                headers["Content-Length"] = str(len(body))
            conn = http.client.HTTPConnection(backend_host, backend_port, timeout=15)
            try:
                conn.request(self.command, self.path, body=body if body else None, headers=headers)
                resp = conn.getresponse()
                resp_body = resp.read()
                self.send_response(resp.status)
                for hk, hv in resp.getheaders():
                    if hk.lower() in ("transfer-encoding", "connection", "content-length"):
                        continue
                    self.send_header(hk, hv)
                self.send_header("Content-Length", str(len(resp_body)))
                self.end_headers()
                self.wfile.write(resp_body)
            finally:
                conn.close()

        do_GET = _forward
        do_POST = _forward
        do_PUT = _forward
        do_DELETE = _forward
        do_HEAD = _forward

    srv = ThreadingHTTPServer(("127.0.0.1", 0), ProxyHandler)
    port = srv.server_address[1]
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    return port, srv


# ---------------------------------------------------------------------------
# WebKitGTK runner
# ---------------------------------------------------------------------------

class _StdlibWebSocket:
    _GUID = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11"

    def __init__(self, url: str, timeout: float = 10.0) -> None:
        parsed = urllib.parse.urlsplit(url)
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


def _free_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


class _WindowsEdgeDriver:
    def __init__(self, url: str):
        self._url = url
        self._debug_port = _free_port()
        self._profile = Path(tempfile.mkdtemp(prefix="rs5250-edge-hostui-"))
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
        ws_url = self._wait_target(15.0)
        self._ws = _StdlibWebSocket(ws_url, timeout=10.0)
        self._seq = 0
        self._cdp("Page.enable")
        deadline = time.monotonic() + 10.0
        while time.monotonic() < deadline:
            try:
                if self.eval_js("return document.readyState === 'complete';"):
                    return
            except Exception:
                pass
            time.sleep(0.05)
        raise AssertionError("timeout waiting for initial page load")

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
        raise AssertionError("Edge CDP target page did not appear")

    def _cdp(self, method: str, **params) -> dict:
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

    def _pump(self, seconds: float = 0.02):
        time.sleep(seconds)

    def eval_js(self, script: str):
        wrapped = f"JSON.stringify((() => {{ {script} }})())"
        res = self._cdp("Runtime.evaluate", expression=wrapped, returnByValue=True)
        if "exceptionDetails" in res:
            raise AssertionError(f"JS error: {res['exceptionDetails']}")
        val = res.get("result", {}).get("value")
        return json.loads(val) if isinstance(val, str) else None

    def wait_js(self, expr: str, timeout: float = 10.0, label: str = "condition"):
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            if self.eval_js(f"return Boolean({expr});"):
                return
            time.sleep(0.05)
        body_text = self.eval_js("return document.body.innerText.slice(-800);")
        raise AssertionError(f"timeout waiting for {label}; body={body_text!r}")

    def close(self):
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


class _LinuxWebKitDriver:
    def __init__(self, url: str):
        self.window = Gtk.Window()
        self.window.set_default_size(1200, 760)
        self.view = WebKit2.WebView()
        self.window.add(self.view)
        self.window.show_all()
        self.loaded = False
        self.view.connect("load-changed", self._on_load)
        self.view.load_uri(url)
        self._wait(lambda: self.loaded, 10.0, "initial page load")

    def _on_load(self, _view, event):
        if event == WebKit2.LoadEvent.FINISHED:
            self.loaded = True

    def _pump(self, seconds: float = 0.02):
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            while Gtk.events_pending():
                Gtk.main_iteration_do(False)
            time.sleep(0.005)

    def _wait(self, pred, timeout: float, label: str):
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            if pred():
                return
            self._pump(0.02)
        raise AssertionError(f"timeout waiting for {label}")

    def eval_js(self, script: str):
        done = {}

        def cb(view, task, *_unused):
            try:
                val = view.run_javascript_finish(task).get_js_value()
                done["value"] = json.loads(val.to_string()) if val.is_string() else None
            except Exception as e:
                done["error"] = e

        wrapped = f"JSON.stringify((() => {{ {script} }})())"
        self.view.run_javascript(wrapped, None, cb, None)
        self._wait(lambda: "value" in done or "error" in done, 10.0, "eval_js")
        if "error" in done:
            raise AssertionError(f"JS error: {done['error']}")
        return done["value"]

    def wait_js(self, expr: str, timeout: float = 10.0, label: str = "condition"):
        deadline = time.monotonic() + timeout
        last = None
        while time.monotonic() < deadline:
            last = self.eval_js(f"return Boolean({expr});")
            if last:
                return
            self._pump(0.05)
        body_text = self.eval_js("return document.body.innerText.slice(-800);")
        raise AssertionError(f"timeout waiting for {label}; body={body_text!r}")

    def close(self):
        self.window.destroy()
        self._pump(0.05)


WebViewDriver = _WindowsEdgeDriver if sys.platform == "win32" else _LinuxWebKitDriver


def main():
    default_server = (
        Path(tempfile.gettempdir()) / "rs5250-win-target" / "debug" / "ts5250-server.exe"
        if sys.platform == "win32"
        else ROOT / "target/debug/ts5250-server"
    )
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--server", type=Path, default=default_server)
    parser.add_argument("--web-root", type=Path, default=ROOT / "ui/dist")
    args = parser.parse_args()
    if sys.platform != "win32" and not os.environ.get("DISPLAY"):
        raise SystemExit("DISPLAY is required (use dedicated Xvfb)")
    if not (args.web_root / "index.html").is_file():
        raise SystemExit(f"missing built Vue dist: {args.web_root}")

    if sys.platform == "win32":
        env = {k: os.environ[k] for k in ("SYSTEMROOT", "WINDIR", "TEMP", "TMP") if k in os.environ}
        env["PATH"] = r"C:\Windows\System32;C:\Windows"
    else:
        env = {k: os.environ[k] for k in ("HOME", "LANG", "LC_ALL") if k in os.environ}
        env["PATH"] = "/no-node-runtime"

    signon_port, s_signon = start_listener(handle_signon)
    obj_port, s_obj = start_listener(handle_cmd_or_list("objects"))
    spool_list_port, s_spool_list = start_listener(handle_cmd_or_list("spools"))
    cmd_port, s_cmd = start_listener(handle_cmd_or_list("command"))
    db_port, s_db = start_listener(handle_database)
    ifs_port, s_ifs = start_listener(handle_ifs)
    print_port, s_print = start_listener(handle_print)

    route_ports = {
        "/api/host/lists/objects": {"signon_port": signon_port, "service_port": obj_port},
        "/api/host/lists/spools": {"signon_port": signon_port, "service_port": spool_list_port},
        "/api/host/spool/read": {"signon_port": signon_port, "service_port": print_port},
        "/api/host/sql/query": {"signon_port": signon_port, "service_port": db_port},
        "/api/host/ifs/list": {"signon_port": signon_port, "service_port": ifs_port},
        "/api/host/ifs/read": {"signon_port": signon_port, "service_port": ifs_port},
        "/api/host/command": {"signon_port": signon_port, "service_port": cmd_port},
    }
    seen_paths: list = []

    with tempfile.TemporaryDirectory(prefix="rs5250-host-ui-") as tmp:
        state = Path(tmp) / "state"
        init = subprocess.run(
            [str(args.server.resolve()), "account-init", "--state-dir", str(state), "--user", "admin"],
            input=ADMIN_PASS.encode("utf-8"),
            env=env,
            capture_output=True,
            check=True,
        )
        assert init.returncode == 0

        proc = subprocess.Popen(
            [
                str(args.server.resolve()),
                "--web-root",
                str(args.web_root.resolve()),
                "--port",
                "0",
                "--state-dir",
                str(state),
                "--accounts",
            ],
            env=env,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            encoding="utf-8",
            errors="replace",
        )
        try:
            listen_line = proc.stderr.readline().strip()
            assert listen_line.startswith("listen http://"), f"unexpected server output: {listen_line!r}"
            backend_url = listen_line.split(" ", 1)[1]
            parsed = urllib.parse.urlparse(backend_url)
            proxy_port, proxy = start_proxy(parsed.hostname, parsed.port, route_ports, seen_paths)
            url = f"http://127.0.0.1:{proxy_port}/"

            driver = WebViewDriver(url)
            try:
                # 1. Login via LoginView.vue
                driver.wait_js("document.querySelector('form input[type=\"password\"]') !== null", label="login form")
                driver.eval_js(
                    f"""
                    const inputs = document.querySelectorAll('form input');
                    inputs[0].value = 'admin';
                    inputs[0].dispatchEvent(new Event('input', {{ bubbles: true }}));
                    inputs[1].value = {json.dumps(ADMIN_PASS)};
                    inputs[1].dispatchEvent(new Event('input', {{ bubbles: true }}));
                    document.querySelector('form button[type="submit"]').click();
                    return true;
                    """
                )
                driver.wait_js("document.querySelector('.launcher') !== null", label="launcher after login")

                # 2. Seed shared systems (plain1 + tls1) using authenticated same-origin fetch
                driver.eval_js(
                    """
                    window.__seedDone = false;
                    (async () => {
                      const g = await fetch('/api/settings?scope=shared', { credentials: 'same-origin' });
                      const cur = await g.json();
                      await fetch('/api/settings?scope=shared', {
                        method: 'PUT',
                        credentials: 'same-origin',
                        headers: { 'content-type': 'application/json' },
                        body: JSON.stringify({
                          version: cur.version,
                          configuration: {
                            systems: [
                              { id: 'plain1', label: 'Plain System', endpoint: { host: '127.0.0.1', port: 23, security: 'plaintext' } },
                              { id: 'tls1', label: 'TLS System', endpoint: { host: '127.0.0.1', port: 992, security: 'tls' } }
                            ],
                            sessions: []
                          }
                        })
                      });
                      window.location.reload();
                    })();
                    return true;
                    """
                )
                driver.wait_js("document.body.innerText.includes('Plain System')", label="Plain System card")

                # 3. Select Plain System (click the '選択' button inside its card)
                driver.eval_js(
                    """
                    const card = [...document.querySelectorAll('.card')].find(el => el.innerText.includes('Plain System'));
                    const btn = [...card.querySelectorAll('button')].find(b => b.innerText.trim() === '選択');
                    btn.click();
                    return true;
                    """
                )
                driver.wait_js("document.body.innerText.includes('オブジェクト')", label="feature cards")

                # 4. Click unwired feature (実行計画) -> MSG_NATIVE_UNAVAILABLE
                driver.eval_js(
                    """
                    const card = [...document.querySelectorAll('.launcher .fn')].find(el => el.querySelector('.nm')?.innerText.trim() === '実行計画');
                    card.querySelector('button').click();
                    return true;
                    """
                )
                driver.wait_js("document.querySelector('.launcher .err') !== null", label="unwired feature refusal")

                def open_launcher_feature(label_text: str):
                    driver.eval_js(
                        """
                        const menuBtn = [...document.querySelectorAll('button')].find(el =>
                          el.innerText.includes('Plain System') || el.innerText.includes('メニュー')
                        );
                        if (menuBtn && !document.querySelector('.launcher')) menuBtn.click();
                        return true;
                        """
                    )
                    driver.wait_js("document.querySelector('.launcher') !== null", label="launcher visible")
                    driver.eval_js(
                        f"""
                        const card = [...document.querySelectorAll('.launcher .fn')].find(el => el.querySelector('.nm')?.innerText.trim() === {json.dumps(label_text)});
                        card.querySelector('button').click();
                        return true;
                        """
                    )

                # 5. HostListPane (オブジェクト)
                open_launcher_feature("オブジェクト")
                driver.wait_js("document.querySelector('.host-list input[data-host-user]') !== null", label="HostListPane")
                pw_type = driver.eval_js("return document.querySelector('.host-list input[data-host-password]').type;")
                assert pw_type == "password", f"password input must be masked, got {pw_type}"
                driver.eval_js(
                    f"""
                    const u = document.querySelector('.host-list input[data-host-user]');
                    u.value = 'USER';
                    u.dispatchEvent(new Event('input', {{ bubbles: true }}));
                    const p = document.querySelector('.host-list input[data-host-password]');
                    p.value = {json.dumps(SYNTHETIC_HOST_PASS)};
                    p.dispatchEvent(new Event('input', {{ bubbles: true }}));
                    const btn = [...document.querySelectorAll('.host-list header button')].find(b => b.innerText.includes('取得'));
                    btn.click();
                    return true;
                    """
                )
                driver.wait_js("document.querySelector('.host-list').innerText.includes('QGYCLST')", label="HostListPane QGYCLST")
                del_disabled = driver.eval_js("return document.querySelector('.host-list td.actions button').disabled;")
                assert del_disabled is True, "object delete button must be disabled"

                # Verify password is NEVER persisted in localStorage or sessionStorage
                leaked_storage = driver.eval_js(
                    f"return JSON.stringify(localStorage).includes({json.dumps(SYNTHETIC_HOST_PASS)}) || JSON.stringify(sessionStorage).includes({json.dumps(SYNTHETIC_HOST_PASS)});"
                )
                assert leaked_storage is False, "host password leaked into Web Storage"

                # 6. SqlPane (SQL)
                open_launcher_feature("SQL")
                driver.wait_js("document.querySelector('.sql-pane textarea.editor') !== null", label="SqlPane")
                driver.eval_js(
                    """
                    const ed = document.querySelector('.sql-pane textarea.editor');
                    ed.value = 'VALUES 42';
                    ed.dispatchEvent(new Event('input', { bubbles: true }));
                    return true;
                    """
                )
                driver.wait_js(
                    "![...document.querySelectorAll('.sql-pane header button')].find(b => b.innerText.trim() === '実行')?.disabled",
                    label="SqlPane run button enabled",
                )
                driver.eval_js(
                    """
                    const btn = [...document.querySelectorAll('.sql-pane header button')].find(b => b.innerText.trim() === '実行');
                    btn.click();
                    return true;
                    """
                )
                driver.wait_js("document.querySelector('.sql-pane').innerText.includes('42')", label="SqlPane result 42")

                # 7. IfsPane (IFS)
                open_launcher_feature("IFS")
                driver.wait_js("document.querySelector('.ifs header button') !== null", label="IfsPane")
                driver.eval_js(
                    """
                    const btn = [...document.querySelectorAll('.ifs header button')].find(b => b.innerText.includes('再読み込み'));
                    btn.click();
                    return true;
                    """
                )
                driver.wait_js("document.querySelector('.ifs').innerText.includes('doc.txt')", label="IfsPane doc.txt")
                driver.eval_js(
                    """
                    const row = [...document.querySelectorAll('.ifs ul.entries li')].find(el => el.innerText.includes('doc.txt'));
                    row.click();
                    return true;
                    """
                )
                driver.wait_js(
                    "(document.querySelector('.ifs textarea')?.value || '').includes('hello-ifs-native') || document.querySelector('.ifs').innerText.includes('hello-ifs-native')",
                    label="IfsPane preview",
                )

                # 8. SpoolPane (スプール)
                open_launcher_feature("スプール")
                driver.wait_js("document.querySelector('.spool-pane header button') !== null", label="SpoolPane")
                driver.eval_js(
                    """
                    const btn = [...document.querySelectorAll('.spool-pane header button')].find(b => b.innerText.includes('取得'));
                    btn.click();
                    return true;
                    """
                )
                driver.wait_js("document.querySelector('.spool-pane').innerText.includes('QSYSPRT')", label="SpoolPane QSYSPRT")
                driver.eval_js(
                    """
                    const row = [...document.querySelectorAll('.spool-pane tbody tr')].find(tr => tr.innerText.includes('QSYSPRT'));
                    row.click();
                    return true;
                    """
                )
                driver.wait_js("document.querySelector('.spool-pane').innerText.includes('SPOOL-LINE-1')", label="SpoolPane text")

                # 9. CommandPane (コマンド入力支援 -> CL コマンド実行)
                open_launcher_feature("コマンド入力支援")
                driver.wait_js("document.querySelector('input[data-cmd-direct]') !== null", label="CommandPane")
                driver.eval_js(
                    """
                    const inp = document.querySelector('input[data-cmd-direct]');
                    inp.value = 'DSPLIBL';
                    inp.dispatchEvent(new Event('input', { bubbles: true }));
                    return true;
                    """
                )
                driver.wait_js("!document.querySelector('button[data-cmd-run]')?.disabled", label="CommandPane run enabled")
                driver.eval_js(
                    """
                    document.querySelector('button[data-cmd-run]').click();
                    return true;
                    """
                )
                driver.wait_js("document.body.innerText.includes('戻りコード 0')", label="CommandPane return code 0")

                # 9b. Trigger 422 HOST_REJECTED through CommandPane UI (verify error rendered & password never leaked)
                driver.eval_js(
                    """
                    const inp = document.querySelector('input[data-cmd-direct]');
                    inp.value = 'REJECTME';
                    inp.dispatchEvent(new Event('input', { bubbles: true }));
                    return true;
                    """
                )
                driver.wait_js("!document.querySelector('button[data-cmd-run]')?.disabled", label="CommandPane reject run enabled")
                driver.eval_js("document.querySelector('button[data-cmd-run]').click(); return true;")
                driver.wait_js(
                    "document.body.innerText.includes('ホストが認証または要求を拒否しました')",
                    label="CommandPane 422 HOST_REJECTED rendered",
                )
                assert not driver.eval_js(
                    f"return document.body.innerText.includes({json.dumps(SYNTHETIC_HOST_PASS)});"
                ), "host password leaked in DOM error"

                # 10. TLS fail-closed check (409 CONFLICT rendered in real HostListPane DOM on TLS System)
                driver.eval_js(
                    """
                    const sysBtn = [...document.querySelectorAll('button')].find(b => b.innerText.includes('システム'));
                    sysBtn.click();
                    return true;
                    """
                )
                driver.wait_js("document.body.innerText.includes('TLS System')", label="system picker for TLS")
                driver.eval_js(
                    """
                    const card = [...document.querySelectorAll('.card')].find(el => el.innerText.includes('TLS System'));
                    const btn = [...card.querySelectorAll('button')].find(b => b.innerText.trim() === '選択');
                    btn.click();
                    return true;
                    """
                )
                driver.wait_js("document.querySelector('.launcher .fn') !== null", label="TLS launcher features")
                driver.eval_js(
                    """
                    const card = [...document.querySelectorAll('.launcher .fn')].find(el => el.querySelector('.nm')?.innerText.trim() === 'オブジェクト');
                    card.querySelector('button').click();
                    return true;
                    """
                )
                driver.wait_js(
                    "[...document.querySelectorAll('.host-list')].some(el => el.offsetParent !== null)",
                    label="TLS HostListPane visible",
                )
                driver.eval_js(
                    f"""
                    const pane = [...document.querySelectorAll('.host-list')].find(el => el.offsetParent !== null);
                    const u = pane.querySelector('input[data-host-user]');
                    u.value = 'USER';
                    u.dispatchEvent(new Event('input', {{ bubbles: true }}));
                    const p = pane.querySelector('input[data-host-password]');
                    p.value = {json.dumps(SYNTHETIC_HOST_PASS)};
                    p.dispatchEvent(new Event('input', {{ bubbles: true }}));
                    const btn = [...pane.querySelectorAll('header button')].find(b => b.innerText.includes('取得'));
                    btn.click();
                    return true;
                    """
                )
                driver.wait_js(
                    "[...document.querySelectorAll('.host-list')].some(el => el.offsetParent !== null && el.innerText.includes('平文への自動切替は行いません'))",
                    label="TLS 409 CONFLICT rendered in HostListPane DOM",
                )
                assert not driver.eval_js(
                    f"return document.body.innerText.includes({json.dumps(SYNTHETIC_HOST_PASS)});"
                ), "host password leaked in TLS error DOM"

                # 11. Logout -> clears credentials and closes all host tabs
                driver.eval_js(
                    """
                    const acct = [...document.querySelectorAll('header button, nav button, button')].find(b =>
                      b.innerText.includes('admin') || b.getAttribute('aria-label')?.includes('アカウント')
                    );
                    if (acct) acct.click();
                    return true;
                    """
                )
                driver._pump(0.1)
                driver.eval_js(
                    """
                    const lo = [...document.querySelectorAll('button')].find(b => b.innerText.includes('ログアウト'));
                    if (lo) lo.click();
                    return true;
                    """
                )
                driver.wait_js("document.querySelector('form input[type=\"password\"]') !== null", label="login view after logout")

                # Re-login and confirm all previous host tabs are closed AND credentials are empty in DOM
                driver._pump(0.1)
                driver.eval_js(
                    f"""
                    const inputs = document.querySelectorAll('form input');
                    inputs[0].value = 'admin';
                    inputs[0].dispatchEvent(new Event('input', {{ bubbles: true }}));
                    inputs[1].value = {json.dumps(ADMIN_PASS)};
                    inputs[1].dispatchEvent(new Event('input', {{ bubbles: true }}));
                    return true;
                    """
                )
                driver._pump(0.05)
                driver.eval_js("document.querySelector('form button[type=\"submit\"]').click(); return true;")
                driver.wait_js("document.querySelector('.launcher') !== null", label="launcher after re-login")
                leftover_tabs = driver.eval_js(
                    "return document.querySelectorAll('.host-list, .sql-pane, .ifs, .spool-pane, input[data-cmd-direct]').length;"
                )
                assert leftover_tabs == 0, f"host panes survived logout: {leftover_tabs}"

                # Re-open Plain System -> オブジェクト and verify credential inputs are empty
                driver.eval_js(
                    """
                    const card = [...document.querySelectorAll('.card')].find(el => el.innerText.includes('Plain System'));
                    const btn = [...card.querySelectorAll('button')].find(b => b.innerText.trim() === '選択');
                    btn.click();
                    return true;
                    """
                )
                driver.wait_js("document.querySelector('.launcher .fn') !== null", label="re-login launcher features")
                driver.eval_js(
                    """
                    const card = [...document.querySelectorAll('.launcher .fn')].find(el => el.querySelector('.nm')?.innerText.trim() === 'オブジェクト');
                    card.querySelector('button').click();
                    return true;
                    """
                )
                driver.wait_js("document.querySelector('.host-list input[data-host-user]') !== null", label="re-opened HostListPane")
                reopened_creds = driver.eval_js(
                    "return [document.querySelector('.host-list input[data-host-user]').value, document.querySelector('.host-list input[data-host-password]').value];"
                )
                assert reopened_creds == ["", ""], f"credentials survived logout in DOM: {reopened_creds}"

                # 12. Assert ZERO legacy URLs were ever requested
                legacy_hits = [
                    (m, p)
                    for m, p in seen_paths
                    if any(p.startswith(prefix) for prefix in LEGACY_URL_PREFIXES)
                    or p == "/api/host/sql"
                ]
                assert not legacy_hits, f"legacy URLs were called: {legacy_hits}"

                print(
                    json.dumps(
                        {
                            "ok": True,
                            "webview": "windows-edge-cdp" if sys.platform == "win32" else "webkit2gtk-4.1",
                            "display": os.environ.get("DISPLAY"),
                            "node_free_server": True,
                            "panes_verified": ["HostListPane", "SqlPane", "IfsPane", "SpoolPane", "CommandPane"],
                            "tls_fail_closed_409": True,
                            "logout_cleanup": True,
                            "legacy_url_hits": 0,
                        }
                    )
                )
            finally:
                driver.close()
                proxy.shutdown()
        finally:
            proc.terminate()
            proc.wait(timeout=5)
            for s in (s_signon, s_obj, s_spool_list, s_cmd, s_db, s_ifs, s_print):
                s.close()


if __name__ == "__main__":
    main()
