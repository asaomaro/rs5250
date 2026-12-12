#!/usr/bin/env python3
"""Clean-environment end-to-end smoke for Linux x86_64 distribution (T14.install-linux, T14.update-linux).

Verifies:
  1. Tarball build (v0.1.0 and v0.1.1) via scripts/package-linux.py without Node.js.
  2. Clean install outside the repository under a Node-free minimal PATH, first-run
     ts5250-server + synthetic TN5250 host connection & Enter (0xF1) round-trip,
     first-run ts5250-desktop on Xvfb (DISPLAY=:98, Node-free PATH), and clean uninstall
     while preserving --state-dir byte-for-byte.
  3. Upgrade (v0.1.0 -> v0.1.1) with account/system/session/appearance/encrypted-macro
     persistence, fail-closed preservation on tampered archive (Step 1), read-only
     prefix root (Step 2), and mid-swap read-only bin/ rollback (Step 3), followed by
     clean v0.1.1 upgrade and full data verification after restart.
"""

from __future__ import annotations

import hashlib
import http.client
import json
import os
import select
import shutil
import signal
import socket
import struct
import subprocess
import sys
import tarfile
import tempfile
import threading
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
STATE_KEY_HEX = "0102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f20"
ADMIN_USER = "admin01"
ADMIN_PASS = "DistSmokePass!2026"
POSIX_TOOLS = ("sh", "sha256sum", "mkdir", "cp", "mv", "rm", "rmdir", "chmod", "dirname", "sort")


def build_gds_record(opcode: int, payload: bytes) -> bytes:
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
    """Minimal loopback TN5250 host that sends an initial WTD screen and records incoming AIDs."""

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

    def _send_screen(self, conn: socket.socket, marker: int) -> None:
        # WTD: marker byte at (1,1), editable field at (4,10) len 6 (0x20), IC at (4,10)
        wtd = bytes([
            4, 0x11, 0, 8,
            0x11, 1, 1, marker,
            0x11, 4, 9, 0x1D, 0x48, 0, 0x20, 0, 6,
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
                # Initial screen: EBCDIC 'A' (0xC1)
                self._send_screen(conn, 0xC1)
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
                        # Response screen after AID: EBCDIC 'B' (0xC2)
                        self._send_screen(conn, 0xC2)
            except OSError:
                pass

    def get_records(self) -> list[bytes]:
        with self.lock:
            return list(self.records)

    def close(self) -> None:
        self.stop_event.set()
        try:
            self.sock.close()
        except OSError:
            pass


def make_no_node_bin_dir(parent: Path) -> Path:
    bin_dir = parent / "bin-no-node"
    bin_dir.mkdir(parents=True, exist_ok=True)
    for tool in POSIX_TOOLS:
        resolved = shutil.which(tool, path="/usr/bin:/bin")
        if not resolved:
            raise RuntimeError(f"required POSIX tool not found in /usr/bin:/bin: {tool}")
        (bin_dir / tool).symlink_to(resolved)
    return bin_dir


def snapshot_tree(root: Path) -> dict[str, str]:
    snap: dict[str, str] = {}
    if not root.exists():
        return snap
    for dirpath, dirnames, filenames in os.walk(root, followlinks=False):
        dirnames.sort()
        filenames.sort()
        dp = Path(dirpath)
        for name in filenames:
            fp = dp / name
            rel = fp.relative_to(root).as_posix()
            snap[rel] = hashlib.sha256(fp.read_bytes()).hexdigest()
    return snap


def run_posix_sh(script: Path, args: list[str], no_node_bin: Path) -> subprocess.CompletedProcess[str]:
    env = {"PATH": str(no_node_bin), "LC_ALL": "C"}
    return subprocess.run(
        [str(no_node_bin / "sh"), str(script), *args],
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        timeout=30,
    )


def http_json(
    port: int,
    method: str,
    path: str,
    body: dict | None = None,
    cookie: str | None = None,
) -> tuple[int, dict, list[tuple[str, str]]]:
    conn = http.client.HTTPConnection("127.0.0.1", port, timeout=10)
    headers: dict[str, str] = {"Origin": f"http://127.0.0.1:{port}"}
    payload = None
    if body is not None:
        payload = json.dumps(body).encode("utf-8")
        headers["Content-Type"] = "application/json"
    if cookie:
        headers["Cookie"] = cookie
    try:
        conn.request(method, path, body=payload, headers=headers)
        resp = conn.getresponse()
        raw = resp.read()
        resp_headers = resp.getheaders()
        parsed = json.loads(raw.decode("utf-8")) if raw else {}
        return resp.status, parsed, resp_headers
    finally:
        conn.close()


def http_raw(port: int, path: str) -> tuple[int, bytes]:
    conn = http.client.HTTPConnection("127.0.0.1", port, timeout=10)
    try:
        conn.request("GET", path)
        resp = conn.getresponse()
        return resp.status, resp.read()
    finally:
        conn.close()


def extract_cookie(headers: list[tuple[str, str]]) -> str:
    for k, v in headers:
        if k.lower() == "set-cookie":
            return v.split(";", 1)[0]
    raise RuntimeError("Set-Cookie header not found in sign-in response")


def start_installed_server(
    server_bin: Path,
    web_root: Path,
    state_dir: Path,
    *,
    accounts: bool = False,
    with_key: bool = False,
) -> tuple[subprocess.Popen[str], int]:
    env = {"PATH": "/no-node-runtime"}
    if with_key:
        env["TS5250_STATE_KEY"] = STATE_KEY_HEX
    cmd = [
        str(server_bin),
        "--port",
        "0",
        "--web-root",
        str(web_root),
        "--state-dir",
        str(state_dir),
    ]
    if accounts:
        cmd.append("--accounts")
    proc = subprocess.Popen(
        cmd,
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )
    assert proc.stderr is not None
    deadline = time.monotonic() + 10.0
    port = None
    lines: list[str] = []
    stderr_fd = proc.stderr.fileno()
    buf = ""
    while time.monotonic() < deadline:
        remaining = max(0.0, deadline - time.monotonic())
        ready, _, _ = select.select([stderr_fd], [], [], min(0.1, remaining))
        if not ready:
            if proc.poll() is not None:
                break
            continue
        chunk = os.read(stderr_fd, 4096)
        if not chunk:
            if proc.poll() is not None:
                break
            continue
        buf += chunk.decode("utf-8", errors="replace")
        while "\n" in buf:
            line, buf = buf.split("\n", 1)
            stripped = line.strip()
            if stripped:
                lines.append(stripped)
            if stripped.startswith("listen http://127.0.0.1:"):
                port = int(stripped.rstrip("/").rsplit(":", 1)[1])
                break
        if port is not None:
            break
    if port is None:
        proc.terminate()
        try:
            proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait(timeout=5)
        raise RuntimeError(f"ts5250-server did not report listen port; stderr={lines!r}")
    return proc, port


def stop_server(proc: subprocess.Popen[str]) -> None:
    if proc.poll() is None:
        proc.send_signal(signal.SIGTERM)
        try:
            rc = proc.wait(timeout=10)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait(timeout=5)
            raise RuntimeError("ts5250-server did not exit cleanly on SIGTERM")
        if rc != 0:
            raise RuntimeError(f"ts5250-server exited non-zero on SIGTERM: {rc}")


def verify_desktop_first_run(desktop_bin: Path, web_root: Path, state_dir: Path) -> dict:
    allowed = (
        "HOME",
        "USER",
        "LOGNAME",
        "LANG",
        "LC_ALL",
        "DISPLAY",
        "XDG_RUNTIME_DIR",
        "DBUS_SESSION_BUS_ADDRESS",
        "XAUTHORITY",
    )
    env = {k: os.environ[k] for k in allowed if k in os.environ}
    env.update({
        "PATH": "/no-node-runtime",
        "DISPLAY": os.environ.get("DISPLAY", ":98"),
        "GDK_BACKEND": "x11",
        "GTK_USE_PORTAL": "0",
    })
    proc = subprocess.run(
        [
            str(desktop_bin),
            "--web-root",
            str(web_root),
            "--state-dir",
            str(state_dir),
            "--smoke-test",
            "--smoke-close",
        ],
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        timeout=30,
    )
    if proc.returncode != 0:
        raise RuntimeError(
            f"installed ts5250-desktop failed (rc={proc.returncode}): stderr={proc.stderr!r}"
        )
    events: list[dict] = []
    for line in proc.stdout.splitlines():
        line = line.strip()
        if not line:
            continue
        try:
            events.append(json.loads(line))
        except json.JSONDecodeError:
            pass
    has_window = any(ev.get("event") == "window-ready" for ev in events)
    has_vue = any(
        ev.get("event") == "vue-ready" and ev.get("vue") is True and ev.get("health") is True
        for ev in events
    )
    if not (has_window and has_vue):
        raise RuntimeError(f"desktop missing window-ready/vue-ready events: {events!r}")
    return {"window_ready": has_window, "vue_ready": has_vue}


def package_version(version: str, output: Path) -> dict:
    proc = subprocess.run(
        [
            sys.executable,
            "-I",
            str(ROOT / "scripts/package-linux.py"),
            "--version",
            version,
            "--server-bin",
            str(ROOT / "target/debug/ts5250-server"),
            "--desktop-bin",
            str(ROOT / "target/debug/ts5250-desktop"),
            "--web-root",
            str(ROOT / "ui/dist"),
            "--requirements-doc",
            str(ROOT / "docs/reference/linux-distribution.md"),
            "--output",
            str(output),
        ],
        env={"PATH": "/no-node-runtime"},
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        timeout=60,
    )
    if proc.returncode != 0:
        raise RuntimeError(f"package-linux.py failed for {version}: {proc.stderr}")
    return json.loads(proc.stdout.strip())


def extract_tarball(archive: Path, dest: Path) -> Path:
    dest.mkdir(parents=True, exist_ok=True)
    with tarfile.open(archive, mode="r:gz") as tf:
        names = tf.getnames()
        for name in names:
            if "node_modules" in name or name.endswith("/node"):
                raise RuntimeError(f"unexpected Node.js artifact in tarball: {name}")
        tf.extractall(dest, filter="data")
    roots = [p for p in dest.iterdir() if p.is_dir()]
    if len(roots) != 1:
        raise RuntimeError(f"expected single top-level dir in tarball, got {roots!r}")
    return roots[0]


def main() -> int:
    work = Path(tempfile.mkdtemp(prefix="rs5250-dist-smoke-"))
    peer: SyntheticTn5250Peer | None = None
    try:
        peer = SyntheticTn5250Peer()
        no_node_bin = make_no_node_bin_dir(work)

        # 1. Build v1 (0.1.0) and v2 (0.1.1) tarballs
        tar_v1 = work / "rs5250-0.1.0-linux-x86_64.tar.gz"
        tar_v2 = work / "rs5250-0.1.1-linux-x86_64.tar.gz"
        pkg_v1 = package_version("0.1.0", tar_v1)
        pkg_v2 = package_version("0.1.1", tar_v2)

        unpacked_v1 = extract_tarball(tar_v1, work / "unpacked-v1")
        unpacked_v2 = extract_tarball(tar_v2, work / "unpacked-v2")

        # ------------------------------------------------------------------
        # 2. Clean install, first-run server + TN5250 input, desktop, uninstall
        # ------------------------------------------------------------------
        clean_prefix = work / "clean-prefix"
        clean_state = work / "clean-state"
        clean_state.mkdir(mode=0o700)

        res = run_posix_sh(unpacked_v1 / "install.sh", ["--prefix", str(clean_prefix)], no_node_bin)
        if res.returncode != 0:
            raise RuntimeError(f"clean install failed: {res.stderr}")

        # Verify installed MANIFEST.sha256
        chk = subprocess.run(
            [str(no_node_bin / "sha256sum"), "-c", "MANIFEST.sha256"],
            cwd=str(clean_prefix),
            env={"PATH": str(no_node_bin)},
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
        )
        if chk.returncode != 0:
            raise RuntimeError(f"post-install manifest check failed: {chk.stderr}")

        # First-run installed ts5250-server + synthetic TN5250 host connect & Enter (0xF1)
        srv, port = start_installed_server(
            clean_prefix / "bin/ts5250-server",
            clean_prefix / "share/web",
            clean_state,
        )
        try:
            st, health, _ = http_json(port, "GET", "/healthz")
            if st != 200 or health != {"status": "ok"}:
                raise RuntimeError(f"unexpected /healthz: {st} {health!r}")
            st_idx, idx_bytes = http_raw(port, "/")
            if st_idx != 200 or b"<div id=\"app\">" not in idx_bytes:
                raise RuntimeError(f"unexpected / index.html: status={st_idx}")

            st, cfg_get, _ = http_json(port, "GET", "/api/settings")
            if st != 200:
                raise RuntimeError(f"GET /api/settings failed: {st} {cfg_get!r}")
            st, cfg_put, _ = http_json(
                port,
                "PUT",
                "/api/settings",
                {
                    "version": cfg_get["version"],
                    "configuration": {
                        "systems": [
                            {
                                "id": "smoke-sys",
                                "label": "SmokeSys",
                                "endpoint": {
                                    "host": "127.0.0.1",
                                    "port": peer.port,
                                    "security": "plaintext",
                                },
                            }
                        ],
                        "sessions": [
                            {
                                "id": "smoke-sess",
                                "label": "SmokeSess",
                                "system": "smoke-sys",
                                "kind": "display",
                                "ccsid": None,
                                "device": None,
                            }
                        ],
                    },
                },
            )
            if st != 200:
                raise RuntimeError(f"PUT /api/settings failed: {st} {cfg_put!r}")

            st, term_resp, _ = http_json(
                port,
                "POST",
                "/api/terminals",
                {"session": "smoke-sess"},
            )
            if st != 202:
                raise RuntimeError(f"connect terminal failed: {st} {term_resp!r}")
            handle = term_resp["handle"]

            # Wait for initial screen 'A' at cell 0 (row 1, col 1)
            deadline = time.monotonic() + 5.0
            screen_ver = None
            while time.monotonic() < deadline:
                st, snap, _ = http_json(port, "GET", f"/api/terminals/{handle}")
                view = snap.get("view") if st == 200 else None
                cells = view.get("cells", []) if isinstance(view, dict) else []
                first_char = cells[0][0] if cells and isinstance(cells[0], list) else None
                if (
                    st == 200
                    and snap.get("state") == "open"
                    and first_char == "A"
                ):
                    screen_ver = view["version"]
                    break
                time.sleep(0.05)
            if not screen_ver:
                raise RuntimeError("did not receive initial TN5250 screen 'A'")

            # Send Enter (0xF1)
            st, act_resp, _ = http_json(
                port,
                "POST",
                f"/api/terminals/{handle}/input",
                {"version": screen_ver, "action": {"type": "aid", "key": "Enter"}},
            )
            if st != 200:
                raise RuntimeError(f"send Enter failed: {st} {act_resp!r}")

            # Verify host received 0xF1 and screen updated to 'B'
            deadline = time.monotonic() + 5.0
            reply_ok = False
            while time.monotonic() < deadline:
                recs = peer.get_records()
                st, snap, _ = http_json(port, "GET", f"/api/terminals/{handle}")
                view = snap.get("view") if st == 200 else None
                cells = view.get("cells", []) if isinstance(view, dict) else []
                first_char = cells[0][0] if cells and isinstance(cells[0], list) else None
                if (
                    recs
                    and any(0xF1 in r for r in recs)
                    and st == 200
                    and first_char == "B"
                ):
                    reply_ok = True
                    break
                time.sleep(0.05)
            if not reply_ok:
                raise RuntimeError(f"did not verify Enter 0xF1 round-trip; records={len(peer.get_records())}")
        finally:
            stop_server(srv)

        # First-run installed ts5250-desktop on Xvfb :98 under Node-free PATH
        desktop_res = verify_desktop_first_run(
            clean_prefix / "bin/ts5250-desktop",
            clean_prefix / "share/web",
            clean_state,
        )

        # Uninstall clean_prefix and verify clean_state is preserved byte-for-byte
        clean_state_before = snapshot_tree(clean_state)
        if not clean_state_before:
            raise RuntimeError("expected non-empty clean_state before uninstall")
        un_res = run_posix_sh(clean_prefix / "uninstall.sh", ["--prefix", str(clean_prefix)], no_node_bin)
        if un_res.returncode != 0:
            raise RuntimeError(f"uninstall failed: {un_res.stderr}")
        if clean_prefix.exists():
            raise RuntimeError(f"clean_prefix still exists after uninstall: {list(clean_prefix.rglob('*'))}")
        if snapshot_tree(clean_state) != clean_state_before:
            raise RuntimeError("clean_state changed during uninstall")

        # ------------------------------------------------------------------
        # 3. Upgrade (v1 -> v2), failure preservation (Step 1/2/3), restart data check
        # ------------------------------------------------------------------
        upd_prefix = work / "upd-prefix"
        upd_state = work / "upd-state"
        upd_state.mkdir(mode=0o700)

        res = run_posix_sh(unpacked_v1 / "install.sh", ["--prefix", str(upd_prefix)], no_node_bin)
        if res.returncode != 0:
            raise RuntimeError(f"v1 install for upgrade scenario failed: {res.stderr}")

        # Initialize admin account using installed v1 binary under Node-free PATH
        init_res = subprocess.run(
            [
                str(upd_prefix / "bin/ts5250-server"),
                "account-init",
                "--state-dir",
                str(upd_state),
                "--user",
                ADMIN_USER,
            ],
            input=f"{ADMIN_PASS}\n",
            env={"PATH": "/no-node-runtime"},
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            timeout=15,
        )
        if init_res.returncode != 0:
            raise RuntimeError(f"account-init failed: {init_res.stderr}")

        # Save product data under v1: system, session, appearance, encrypted macro
        srv_v1, port_v1 = start_installed_server(
            upd_prefix / "bin/ts5250-server",
            upd_prefix / "share/web",
            upd_state,
            accounts=True,
            with_key=True,
        )
        try:
            st, _, hdrs = http_json(
                port_v1,
                "POST",
                "/api/access/sessions",
                {"id": ADMIN_USER, "password": ADMIN_PASS},
            )
            if st != 201:
                raise RuntimeError(f"v1 sign-in failed: {st}")
            cookie = extract_cookie(hdrs)

            st, cfg_get, _ = http_json(port_v1, "GET", "/api/settings?scope=shared", cookie=cookie)
            if st != 200:
                raise RuntimeError(f"v1 GET /api/settings failed: {st} {cfg_get!r}")
            st, cfg_put, _ = http_json(
                port_v1,
                "PUT",
                "/api/settings?scope=shared",
                {
                    "version": cfg_get["version"],
                    "configuration": {
                        "systems": [
                            {
                                "id": "prod-ibmi",
                                "label": "ProdIBMi",
                                "endpoint": {
                                    "host": "127.0.0.1",
                                    "port": peer.port,
                                    "security": "plaintext",
                                },
                            }
                        ],
                        "sessions": [
                            {
                                "id": "prod-dsp",
                                "label": "ProdDsp",
                                "system": "prod-ibmi",
                                "kind": "display",
                                "ccsid": None,
                                "device": None,
                            }
                        ],
                    },
                },
                cookie=cookie,
            )
            if st != 200:
                raise RuntimeError(f"v1 PUT /api/settings failed: {st} {cfg_put!r}")

            st, app_resp, _ = http_json(
                port_v1,
                "PUT",
                "/api/settings/appearance",
                {"theme": "dark", "font_points": 16},
                cookie=cookie,
            )
            if st != 200:
                raise RuntimeError(f"v1 save appearance failed: {st} {app_resp!r}")

            st, mac_resp, _ = http_json(
                port_v1,
                "POST",
                "/api/macros",
                {
                    "name": "login-macro",
                    "steps": [
                        {
                            "screen": {
                                "rows": 24,
                                "cols": 80,
                                "targets": [
                                    {"field": 0, "row": 4, "col": 10, "len": 6},
                                    {"field": 1, "row": 6, "col": 10, "len": 6},
                                ],
                            },
                            "fields": [{"field": 0, "value": "USER01"}],
                            "plainSecrets": [{"field": 1, "value": "TOPSECRET"}],
                            "key": "Enter",
                            "cursor": {"row": 4, "col": 10},
                        }
                    ],
                },
                cookie=cookie,
            )
            if st != 201:
                raise RuntimeError(f"v1 create macro failed: {st} {mac_resp!r}")
            saved_macro_id = mac_resp["macro"]["id"]
        finally:
            stop_server(srv_v1)

        prefix_v1_snap = snapshot_tree(upd_prefix)
        state_v1_snap = snapshot_tree(upd_state)

        # Failure 1: Tampered v2 archive (Step 1 fail-closed)
        tampered_v2 = work / "tampered-v2"
        shutil.copytree(unpacked_v2, tampered_v2)
        idx_file = tampered_v2 / "share/web/index.html"
        idx_file.write_bytes(idx_file.read_bytes() + b"\n<!--tamper-->")
        fail1 = run_posix_sh(tampered_v2 / "install.sh", ["--prefix", str(upd_prefix)], no_node_bin)
        if fail1.returncode != 1 or "SHA-256 verification failed" not in fail1.stderr:
            raise RuntimeError(
                f"tampered archive did not fail at Step 1: rc={fail1.returncode} stderr={fail1.stderr!r}"
            )
        if snapshot_tree(upd_prefix) != prefix_v1_snap or snapshot_tree(upd_state) != state_v1_snap:
            raise RuntimeError("tampered archive install modified prefix or state-dir")

        # Failure 2: Read-only prefix root 0555 (Step 2 fail-closed)
        os.chmod(upd_prefix, 0o555)
        try:
            fail2 = run_posix_sh(unpacked_v2 / "install.sh", ["--prefix", str(upd_prefix)], no_node_bin)
        finally:
            os.chmod(upd_prefix, 0o755)
        if fail2.returncode != 1 or "not writable" not in fail2.stderr:
            raise RuntimeError(
                f"read-only prefix did not fail at Step 2: rc={fail2.returncode} stderr={fail2.stderr!r}"
            )
        if snapshot_tree(upd_prefix) != prefix_v1_snap or snapshot_tree(upd_state) != state_v1_snap:
            raise RuntimeError("read-only prefix install modified prefix or state-dir")

        # Failure 3: Read-only prefix/bin 0555 (Step 3 mid-swap rollback)
        os.chmod(upd_prefix / "bin", 0o555)
        try:
            fail3 = run_posix_sh(unpacked_v2 / "install.sh", ["--prefix", str(upd_prefix)], no_node_bin)
        finally:
            os.chmod(upd_prefix / "bin", 0o755)
        if fail3.returncode != 1 or "rolled back previous version" not in fail3.stderr:
            raise RuntimeError(
                f"mid-swap read-only bin/ did not trigger Step 3 rollback: rc={fail3.returncode} stderr={fail3.stderr!r}"
            )
        if snapshot_tree(upd_prefix) != prefix_v1_snap or snapshot_tree(upd_state) != state_v1_snap:
            raise RuntimeError("mid-swap rollback did not restore v1 prefix/state byte-for-byte")
        leftovers = [p.name for p in upd_prefix.iterdir() if p.name.startswith(".rs5250-")]
        if leftovers:
            raise RuntimeError(f"rollback left temporary directories behind: {leftovers!r}")

        # Successful upgrade v1 -> v2
        ok_upd = run_posix_sh(unpacked_v2 / "install.sh", ["--prefix", str(upd_prefix)], no_node_bin)
        if ok_upd.returncode != 0:
            raise RuntimeError(f"v2 upgrade failed: {ok_upd.stderr}")
        if (upd_prefix / "VERSION").read_text(encoding="utf-8") != "0.1.1\n":
            raise RuntimeError("VERSION was not updated to 0.1.1")
        chk_v2 = subprocess.run(
            [str(no_node_bin / "sha256sum"), "-c", "MANIFEST.sha256"],
            cwd=str(upd_prefix),
            env={"PATH": str(no_node_bin)},
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
        )
        if chk_v2.returncode != 0:
            raise RuntimeError(f"post-upgrade manifest check failed: {chk_v2.stderr}")
        upd_leftovers = [p.name for p in upd_prefix.iterdir() if p.name.startswith(".rs5250-")]
        if upd_leftovers:
            raise RuntimeError(f"upgrade left temporary directories behind: {upd_leftovers!r}")
        if snapshot_tree(upd_state) != state_v1_snap:
            raise RuntimeError("v2 install.sh modified --state-dir before server restart")

        # Restart v2 server and verify all v1 product data survived intact
        srv_v2, port_v2 = start_installed_server(
            upd_prefix / "bin/ts5250-server",
            upd_prefix / "share/web",
            upd_state,
            accounts=True,
            with_key=True,
        )
        try:
            st, _, hdrs = http_json(
                port_v2,
                "POST",
                "/api/access/sessions",
                {"id": ADMIN_USER, "password": ADMIN_PASS},
            )
            if st != 201:
                raise RuntimeError(f"v2 sign-in with v1 account failed: {st}")
            cookie = extract_cookie(hdrs)

            st, cfg_after, _ = http_json(port_v2, "GET", "/api/settings?scope=shared", cookie=cookie)
            if st != 200:
                raise RuntimeError(f"v2 GET /api/settings failed: {st} {cfg_after!r}")
            systems = cfg_after.get("configuration", {}).get("systems", [])
            sessions = cfg_after.get("configuration", {}).get("sessions", [])
            if not any(s["id"] == "prod-ibmi" for s in systems):
                raise RuntimeError(f"v1 system lost after v2 upgrade: {systems!r}")
            if not any(s["id"] == "prod-dsp" for s in sessions):
                raise RuntimeError(f"v1 session lost after v2 upgrade: {sessions!r}")

            st, app_get, _ = http_json(port_v2, "GET", "/api/settings/appearance", cookie=cookie)
            if st != 200 or app_get.get("theme") != "dark" or app_get.get("font_points") != 16:
                raise RuntimeError(f"v1 appearance lost after v2 upgrade: {app_get!r}")

            st, mac_list, _ = http_json(port_v2, "GET", "/api/macros", cookie=cookie)
            if st != 200 or not any(
                m["id"] == saved_macro_id and m["name"] == "login-macro"
                for m in mac_list.get("macros", [])
            ):
                raise RuntimeError(f"v1 encrypted macro lost after v2 upgrade: {mac_list!r}")
        finally:
            stop_server(srv_v2)

        print(
            json.dumps(
                {
                    "ok": True,
                    "v1_payload_count": pkg_v1["payload_count"],
                    "v2_payload_count": pkg_v2["payload_count"],
                    "clean_install": {
                        "server_tn5250_enter_0xf1": True,
                        "desktop": desktop_res,
                        "uninstall_clean_and_state_preserved": True,
                    },
                    "upgrade": {
                        "fail_tampered_preserved": True,
                        "fail_readonly_prefix_preserved": True,
                        "fail_midswap_bin_rollback_preserved": True,
                        "v2_version": "0.1.1",
                        "persisted_data_verified": [
                            "account",
                            "system",
                            "session",
                            "appearance",
                            "encrypted_macro",
                        ],
                    },
                },
                sort_keys=True,
            )
        )
        return 0
    finally:
        if peer is not None:
            peer.close()
        shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    raise SystemExit(main())
