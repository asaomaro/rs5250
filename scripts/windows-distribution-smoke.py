#!/usr/bin/env python3
"""Clean-environment end-to-end smoke for Windows x86_64 distribution (T14.install-windows, T14.update-windows).

Run directly with native Windows Python (`py -3 -I scripts\\windows-distribution-smoke.py`).

Verifies:
  1. Zip archive build (v0.1.0 and v0.1.1) via scripts/package-windows.py under a Node-free PATH.
  2. Clean install outside the repository under Node-free PATH, first-run account-init,
     ts5250-server.exe (--accounts) login, settings registration, synthetic TN5250 host
     connect + Enter (0xF1) round-trip + explicit disconnect + stop, first-run
     ts5250-desktop.exe (--smoke-test --smoke-close) under Node-free PATH, and clean
     uninstall while preserving --state-dir byte-for-byte.
  3. Upgrade (v0.1.0 -> v0.1.1) with account/system/session/appearance/encrypted-macro
     persistence, fail-closed preservation on tampered archive (Step 1), write-denied
     prefix ACL (Step 2), and mid-swap locked server.exe rollback (Step 3), post-failure
     restart of v0.1.0 confirming full usability, followed by clean v0.1.1 upgrade and
     full data verification after restart.
"""

from __future__ import annotations

import argparse
import hashlib
import http.client
import json
import os
import queue
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
import threading
import time
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
STATE_KEY_HEX = "0102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f20"
ADMIN_USER = "admin01"
ADMIN_PASS = "DistSmokePass!2026"
POWERSHELL_EXE = r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe"
ICACLS_EXE = r"C:\Windows\System32\icacls.exe"
NO_NODE_PATH = r"C:\Windows\System32;C:\Windows"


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


def make_win_env(*, extra: dict[str, str] | None = None, desktop: bool = False) -> dict[str, str]:
    keep = ("SYSTEMROOT", "WINDIR", "COMSPEC", "TEMP", "TMP", "USERNAME", "USERDOMAIN")
    if desktop:
        keep += ("USERPROFILE", "LOCALAPPDATA", "APPDATA", "PROGRAMDATA", "HOMEDRIVE", "HOMEPATH")
    env = {k: os.environ[k] for k in keep if k in os.environ}
    env["PATH"] = NO_NODE_PATH
    if extra:
        env.update(extra)
    return env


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


def verify_manifest_python(base_dir: Path) -> None:
    manifest = base_dir / "MANIFEST.sha256"
    lines = manifest.read_text(encoding="utf-8").splitlines()
    if not lines:
        raise RuntimeError(f"empty MANIFEST.sha256 in {base_dir}")
    for line in lines:
        expected, rel = line.split("  ", 1)
        fp = base_dir / Path(rel)
        actual = hashlib.sha256(fp.read_bytes()).hexdigest()
        if actual != expected:
            raise RuntimeError(f"manifest hash mismatch for {rel}: {actual} != {expected}")


def run_ps_script(script: Path, prefix: Path) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [
            POWERSHELL_EXE,
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
            str(script),
            "-Prefix",
            str(prefix),
        ],
        env=make_win_env(),
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        encoding="utf-8",
        errors="replace",
        timeout=60,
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
    extra = {"TS5250_STATE_KEY": STATE_KEY_HEX} if with_key else None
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
        env=make_win_env(extra=extra),
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        encoding="utf-8",
        errors="replace",
    )
    assert proc.stderr is not None
    q: queue.Queue[str | None] = queue.Queue()

    def _reader() -> None:
        assert proc.stderr is not None
        try:
            for line in proc.stderr:
                q.put(line)
        finally:
            q.put(None)

    threading.Thread(target=_reader, daemon=True).start()
    deadline = time.monotonic() + 15.0
    port = None
    lines: list[str] = []
    while time.monotonic() < deadline:
        remaining = max(0.05, deadline - time.monotonic())
        try:
            line = q.get(timeout=min(0.2, remaining))
        except queue.Empty:
            if proc.poll() is not None:
                break
            continue
        if line is None:
            break
        stripped = line.strip()
        if stripped:
            lines.append(stripped)
        if stripped.startswith("listen http://127.0.0.1:"):
            port = int(stripped.rstrip("/").rsplit(":", 1)[1])
            break
    if port is None:
        proc.terminate()
        try:
            proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait(timeout=5)
        raise RuntimeError(f"ts5250-server.exe did not report listen port; stderr={lines!r}")
    return proc, port


def stop_server(proc: subprocess.Popen[str]) -> None:
    if proc.poll() is None:
        proc.terminate()
        try:
            proc.wait(timeout=10)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait(timeout=5)
            raise RuntimeError("ts5250-server.exe did not exit on terminate")


def verify_desktop_first_run(desktop_bin: Path, web_root: Path, state_dir: Path) -> dict:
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
        env=make_win_env(desktop=True),
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        encoding="utf-8",
        errors="replace",
        timeout=45,
    )
    if proc.returncode != 0:
        raise RuntimeError(
            f"installed ts5250-desktop.exe failed (rc={proc.returncode}): stderr={proc.stderr!r}"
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


def package_version(version: str, target_dir: Path, output: Path) -> dict:
    proc = subprocess.run(
        [
            sys.executable,
            "-I",
            str(ROOT / "scripts" / "package-windows.py"),
            "--version",
            version,
            "--server-bin",
            str(target_dir / "debug" / "ts5250-server.exe"),
            "--desktop-bin",
            str(target_dir / "debug" / "ts5250-desktop.exe"),
            "--web-root",
            str(ROOT / "ui" / "dist"),
            "--requirements-doc",
            str(ROOT / "docs" / "reference" / "windows-distribution.md"),
            "--output",
            str(output),
        ],
        env=make_win_env(),
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        encoding="utf-8",
        errors="replace",
        timeout=60,
    )
    if proc.returncode != 0:
        raise RuntimeError(f"package-windows.py failed for {version}: {proc.stderr}")
    return json.loads(proc.stdout.strip())


def extract_zip(archive: Path, dest: Path) -> Path:
    dest.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(archive, mode="r") as zf:
        for name in zf.namelist():
            low = name.lower()
            if "node_modules" in low or low.endswith("/node.exe") or low.endswith("/node"):
                raise RuntimeError(f"unexpected Node.js artifact in zip: {name}")
        zf.extractall(dest)
    roots = [p for p in dest.iterdir() if p.is_dir()]
    if len(roots) != 1:
        raise RuntimeError(f"expected single top-level dir in zip, got {roots!r}")
    return roots[0]


def verify_persisted_data(prefix: Path, state_dir: Path, expected_macro_id: str) -> None:
    srv, port = start_installed_server(
        prefix / "bin" / "ts5250-server.exe",
        prefix / "share" / "web",
        state_dir,
        accounts=True,
        with_key=True,
    )
    try:
        st, _, hdrs = http_json(
            port,
            "POST",
            "/api/access/sessions",
            {"id": ADMIN_USER, "password": ADMIN_PASS},
        )
        if st != 201:
            raise RuntimeError(f"sign-in with persisted account failed: {st}")
        cookie = extract_cookie(hdrs)

        st, cfg_after, _ = http_json(port, "GET", "/api/settings?scope=shared", cookie=cookie)
        if st != 200:
            raise RuntimeError(f"GET /api/settings failed: {st} {cfg_after!r}")
        systems = cfg_after.get("configuration", {}).get("systems", [])
        sessions = cfg_after.get("configuration", {}).get("sessions", [])
        if not any(s["id"] == "prod-ibmi" for s in systems):
            raise RuntimeError(f"system lost after restart: {systems!r}")
        if not any(s["id"] == "prod-dsp" for s in sessions):
            raise RuntimeError(f"session lost after restart: {sessions!r}")

        st, app_after, _ = http_json(port, "GET", "/api/settings/appearance", cookie=cookie)
        if st != 200 or app_after.get("theme") != "dark" or app_after.get("font_points") != 16:
            raise RuntimeError(f"appearance lost after restart: {st} {app_after!r}")

        st, mac_list, _ = http_json(port, "GET", "/api/macros", cookie=cookie)
        macros = mac_list.get("macros", []) if st == 200 else []
        if not any(m.get("id") == expected_macro_id and m.get("name") == "login-macro" for m in macros):
            raise RuntimeError(f"encrypted macro lost after restart: {st} {mac_list!r}")
    finally:
        stop_server(srv)


def main(argv: list[str] | None = None) -> int:
    if sys.platform != "win32":
        print("error: windows-distribution-smoke.py must run on native Windows Python", file=sys.stderr)
        return 2

    parser = argparse.ArgumentParser(description="Windows x86_64 distribution clean install/upgrade smoke.")
    parser.add_argument(
        "--target-dir",
        default=str(Path(tempfile.gettempdir()) / "rs5250-win-target"),
        help="Windows Cargo target directory containing debug\\ts5250-server.exe and debug\\ts5250-desktop.exe",
    )
    args = parser.parse_args(argv)
    target_dir = Path(args.target_dir)

    work = Path(tempfile.mkdtemp(prefix="rs5250-win-dist-smoke-"))
    peer: SyntheticTn5250Peer | None = None
    try:
        peer = SyntheticTn5250Peer()

        # 1. Build v0.1.0 and v0.1.1 zip archives under Node-free PATH
        zip_v1 = work / "rs5250-0.1.0-windows-x86_64.zip"
        zip_v2 = work / "rs5250-0.1.1-windows-x86_64.zip"
        pkg_v1 = package_version("0.1.0", target_dir, zip_v1)
        pkg_v2 = package_version("0.1.1", target_dir, zip_v2)

        unpacked_v1 = extract_zip(zip_v1, work / "unpacked-v1")
        unpacked_v2 = extract_zip(zip_v2, work / "unpacked-v2")

        # ------------------------------------------------------------------
        # 2. Clean install, account-init, login, TN5250 input/disconnect, desktop, uninstall (AC3)
        # ------------------------------------------------------------------
        clean_prefix = work / "clean-prefix"
        clean_state = work / "clean-state"
        clean_state.mkdir()

        res = run_ps_script(unpacked_v1 / "install.ps1", clean_prefix)
        if res.returncode != 0:
            raise RuntimeError(f"clean install failed: rc={res.returncode} stderr={res.stderr!r}")
        verify_manifest_python(clean_prefix)

        init_clean = subprocess.run(
            [
                str(clean_prefix / "bin" / "ts5250-server.exe"),
                "account-init",
                "--state-dir",
                str(clean_state),
                "--user",
                ADMIN_USER,
            ],
            input=f"{ADMIN_PASS}\n",
            env=make_win_env(),
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            encoding="utf-8",
        errors="replace",
            timeout=20,
        )
        if init_clean.returncode != 0:
            raise RuntimeError(f"clean account-init failed: {init_clean.stderr}")

        srv, port = start_installed_server(
            clean_prefix / "bin" / "ts5250-server.exe",
            clean_prefix / "share" / "web",
            clean_state,
            accounts=True,
        )
        try:
            st, health, _ = http_json(port, "GET", "/healthz")
            if st != 200 or health != {"status": "ok"}:
                raise RuntimeError(f"unexpected /healthz: {st} {health!r}")
            st_idx, idx_bytes = http_raw(port, "/")
            if st_idx != 200 or b"<div id=\"app\">" not in idx_bytes:
                raise RuntimeError(f"unexpected / index.html: status={st_idx}")

            st, _, hdrs = http_json(
                port,
                "POST",
                "/api/access/sessions",
                {"id": ADMIN_USER, "password": ADMIN_PASS},
            )
            if st != 201:
                raise RuntimeError(f"clean sign-in failed: {st}")
            cookie = extract_cookie(hdrs)

            st, cfg_get, _ = http_json(port, "GET", "/api/settings?scope=shared", cookie=cookie)
            if st != 200:
                raise RuntimeError(f"GET /api/settings failed: {st} {cfg_get!r}")
            st, cfg_put, _ = http_json(
                port,
                "PUT",
                "/api/settings?scope=shared",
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
                cookie=cookie,
            )
            if st != 200:
                raise RuntimeError(f"PUT /api/settings failed: {st} {cfg_put!r}")

            st, term_resp, _ = http_json(
                port,
                "POST",
                "/api/terminals",
                {"session": "smoke-sess", "selection": {"scope": "shared"}},
                cookie=cookie,
            )
            if st != 202:
                raise RuntimeError(f"connect terminal failed: {st} {term_resp!r}")
            handle = term_resp["handle"]

            deadline = time.monotonic() + 5.0
            screen_ver = None
            while time.monotonic() < deadline:
                st, snap, _ = http_json(port, "GET", f"/api/terminals/{handle}", cookie=cookie)
                view = snap.get("view") if st == 200 else None
                cells = view.get("cells", []) if isinstance(view, dict) else []
                first_char = cells[0][0] if cells and isinstance(cells[0], list) else None
                if st == 200 and snap.get("state") == "open" and first_char == "A":
                    screen_ver = view["version"]
                    break
                time.sleep(0.05)
            if not screen_ver:
                raise RuntimeError("did not receive initial TN5250 screen 'A'")

            st, act_resp, _ = http_json(
                port,
                "POST",
                f"/api/terminals/{handle}/input",
                {"version": screen_ver, "action": {"type": "aid", "key": "Enter"}},
                cookie=cookie,
            )
            if st != 200:
                raise RuntimeError(f"send Enter failed: {st} {act_resp!r}")

            deadline = time.monotonic() + 5.0
            reply_ok = False
            while time.monotonic() < deadline:
                recs = peer.get_records()
                st, snap, _ = http_json(port, "GET", f"/api/terminals/{handle}", cookie=cookie)
                view = snap.get("view") if st == 200 else None
                cells = view.get("cells", []) if isinstance(view, dict) else []
                first_char = cells[0][0] if cells and isinstance(cells[0], list) else None
                if recs and any(0xF1 in r for r in recs) and st == 200 and first_char == "B":
                    reply_ok = True
                    break
                time.sleep(0.05)
            if not reply_ok:
                raise RuntimeError(f"did not verify Enter 0xF1 round-trip; records={len(peer.get_records())}")

            st, disc_resp, _ = http_json(port, "DELETE", f"/api/terminals/{handle}", cookie=cookie)
            if st not in (200, 202, 204):
                raise RuntimeError(f"explicit terminal disconnect failed: {st} {disc_resp!r}")
        finally:
            stop_server(srv)

        desktop_res = verify_desktop_first_run(
            clean_prefix / "bin" / "ts5250-desktop.exe",
            clean_prefix / "share" / "web",
            clean_state,
        )

        clean_state_before = snapshot_tree(clean_state)
        if not clean_state_before:
            raise RuntimeError("expected non-empty clean_state before uninstall")
        un_res = run_ps_script(clean_prefix / "uninstall.ps1", clean_prefix)
        if un_res.returncode != 0:
            raise RuntimeError(f"uninstall failed: rc={un_res.returncode} stderr={un_res.stderr!r}")
        if clean_prefix.exists():
            raise RuntimeError(f"clean_prefix still exists after uninstall: {list(clean_prefix.rglob('*'))}")
        if snapshot_tree(clean_state) != clean_state_before:
            raise RuntimeError("clean_state changed during uninstall")

        # ------------------------------------------------------------------
        # 3. Upgrade (v1 -> v2), failure preservation (Step 1/2/3), v1 restart check, v2 restart check (AC4)
        # ------------------------------------------------------------------
        upd_prefix = work / "upd-prefix"
        upd_state = work / "upd-state"
        upd_state.mkdir()

        res = run_ps_script(unpacked_v1 / "install.ps1", upd_prefix)
        if res.returncode != 0:
            raise RuntimeError(f"v1 install for upgrade scenario failed: {res.stderr}")

        init_res = subprocess.run(
            [
                str(upd_prefix / "bin" / "ts5250-server.exe"),
                "account-init",
                "--state-dir",
                str(upd_state),
                "--user",
                ADMIN_USER,
            ],
            input=f"{ADMIN_PASS}\n",
            env=make_win_env(),
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            encoding="utf-8",
        errors="replace",
            timeout=20,
        )
        if init_res.returncode != 0:
            raise RuntimeError(f"account-init failed: {init_res.stderr}")

        srv_v1, port_v1 = start_installed_server(
            upd_prefix / "bin" / "ts5250-server.exe",
            upd_prefix / "share" / "web",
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
        idx_file = tampered_v2 / "share" / "web" / "index.html"
        idx_file.write_bytes(idx_file.read_bytes() + b"\n<!--tamper-->")
        fail1 = run_ps_script(tampered_v2 / "install.ps1", upd_prefix)
        if fail1.returncode != 1 or "SHA-256 verification failed" not in fail1.stderr:
            raise RuntimeError(
                f"tampered archive did not fail at Step 1: rc={fail1.returncode} stderr={fail1.stderr!r}"
            )
        if snapshot_tree(upd_prefix) != prefix_v1_snap or snapshot_tree(upd_state) != state_v1_snap:
            raise RuntimeError("tampered archive install modified prefix or state-dir")

        # Failure 2: Write-denied prefix ACL (Step 2 fail-closed)
        username = os.environ["USERNAME"]
        deny_res = subprocess.run(
            [ICACLS_EXE, str(upd_prefix), "/deny", f"{username}:(W,AD,WD)"],
            env=make_win_env(),
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            encoding="utf-8",
        errors="replace",
            timeout=20,
        )
        if deny_res.returncode != 0:
            raise RuntimeError(f"icacls deny failed: {deny_res.stderr}")
        try:
            fail2 = run_ps_script(unpacked_v2 / "install.ps1", upd_prefix)
        finally:
            subprocess.run(
                [ICACLS_EXE, str(upd_prefix), "/remove:d", username],
                env=make_win_env(),
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                encoding="utf-8",
        errors="replace",
                timeout=20,
            )
        if fail2.returncode != 1 or "not writable" not in fail2.stderr:
            raise RuntimeError(
                f"write-denied prefix did not fail at Step 2: rc={fail2.returncode} stderr={fail2.stderr!r}"
            )
        if snapshot_tree(upd_prefix) != prefix_v1_snap or snapshot_tree(upd_state) != state_v1_snap:
            raise RuntimeError("write-denied prefix install modified prefix or state-dir")

        # Failure 3: Mid-swap rollback via locked bin\ts5250-server.exe (Step 3)
        with open(upd_prefix / "bin" / "ts5250-server.exe", "rb"):
            fail3 = run_ps_script(unpacked_v2 / "install.ps1", upd_prefix)
        if fail3.returncode != 1 or "rolled back previous version" not in fail3.stderr:
            raise RuntimeError(
                f"locked server.exe did not trigger Step 3 rollback: rc={fail3.returncode} stderr={fail3.stderr!r}"
            )
        if snapshot_tree(upd_prefix) != prefix_v1_snap or snapshot_tree(upd_state) != state_v1_snap:
            raise RuntimeError("mid-swap rollback did not restore v1 prefix/state byte-for-byte")
        leftovers = [p.name for p in upd_prefix.iterdir() if p.name.startswith(".rs5250-")]
        if leftovers:
            raise RuntimeError(f"rollback left temporary directories behind: {leftovers!r}")

        # Verify existing v0.1.0 remains fully usable on restart after all 3 failures (AC4)
        verify_persisted_data(upd_prefix, upd_state, saved_macro_id)
        state_after_v1_restart = snapshot_tree(upd_state)

        # Successful upgrade v0.1.0 -> v0.1.1
        ok_upd = run_ps_script(unpacked_v2 / "install.ps1", upd_prefix)
        if ok_upd.returncode != 0:
            raise RuntimeError(f"v2 upgrade failed: rc={ok_upd.returncode} stderr={ok_upd.stderr!r}")
        if (upd_prefix / "VERSION").read_text(encoding="utf-8") != "0.1.1\n":
            raise RuntimeError("VERSION was not updated to 0.1.1")
        verify_manifest_python(upd_prefix)
        upd_leftovers = [p.name for p in upd_prefix.iterdir() if p.name.startswith(".rs5250-")]
        if upd_leftovers:
            raise RuntimeError(f"upgrade left temporary directories behind: {upd_leftovers!r}")
        if snapshot_tree(upd_state) != state_after_v1_restart:
            raise RuntimeError("v2 install.ps1 modified --state-dir before server restart")

        # Restart v0.1.1 server and verify all persisted product data survived intact (AC4)
        verify_persisted_data(upd_prefix, upd_state, saved_macro_id)

        summary = {
            "ok": True,
            "platform": sys.platform,
            "node_free_path": True,
            "v1_zip_sha256": pkg_v1["sha256"],
            "v2_zip_sha256": pkg_v2["sha256"],
            "server_exe_sha256": pkg_v1["server_sha256"],
            "desktop_exe_sha256": pkg_v1["desktop_sha256"],
            "clean_install": {
                "server_tn5250_enter_roundtrip": True,
                "explicit_disconnect": True,
                "desktop_first_run": desktop_res,
                "uninstall_clean_prefix_removed": True,
                "uninstall_state_preserved": True,
            },
            "upgrade": {
                "step1_tampered_fail_closed": True,
                "step2_acl_denied_fail_closed": True,
                "step3_locked_exe_rollback": True,
                "post_failure_v1_restart_usable": True,
                "v1_to_v2_upgrade_ok": True,
                "post_upgrade_v2_restart_data_intact": True,
            },
        }
        print(json.dumps(summary, sort_keys=True))
        return 0
    finally:
        if peer is not None:
            peer.close()
        shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    raise SystemExit(main())
