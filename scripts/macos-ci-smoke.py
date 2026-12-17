#!/usr/bin/env python3
"""macOS (and POSIX) CI smoke: package, install, Node-free server/Vue serving, synthetic 5250, upgrade, tamper-fail-closed, uninstall.

Uses Python 3 standard library only. Does not require a physical Mac GUI, Node.js, or live IBM i host.
"""
from __future__ import annotations

import argparse
from html.parser import HTMLParser
import json
import os
from pathlib import Path
import queue
import shutil
import socket
import subprocess
import sys
import tarfile
import tempfile
import threading
import time
import urllib.error
import urllib.request

ROOT = Path(__file__).resolve().parents[1]
ADMIN_USER = "macos-ci-admin"
ADMIN_PASS = "SyntheticMacosCiPass-4242"
LIMIT = 20.0


class AssetParser(HTMLParser):
    def __init__(self) -> None:
        super().__init__()
        self.paths: list[str] = []

    def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        d = dict(attrs)
        if tag == "script" and d.get("src"):
            self.paths.append(d["src"])
        elif tag == "link" and d.get("rel") == "stylesheet" and d.get("href"):
            self.paths.append(d["href"])


def read_exact(sock: socket.socket, n: int) -> bytes:
    buf = bytearray()
    while len(buf) < n:
        chunk = sock.recv(n - len(buf))
        if not chunk:
            raise EOFError(f"expected {n} bytes, got {len(buf)}")
        buf.extend(chunk)
    return bytes(buf)


def send_eor(sock: socket.socket, body: bytes) -> None:
    sock.sendall(body.replace(b"\xff", b"\xff\xff") + b"\xff\xef")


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
    assert len(rec) >= 10 and rec[2:4] == b"\x12\xa0"
    return rec[10:]


def peer_5250(listener: socket.socket, events: queue.Queue) -> None:
    try:
        with listener.accept()[0] as peer:
            peer.settimeout(LIMIT)
            peer.sendall(bytes.fromhex("fffd00fffb00"))
            assert read_exact(peer, 6) == bytes.fromhex("fffb00fffd00")
            host_write_5250(peer, bytes.fromhex("04f30005d97000"))
            cap = host_read_5250(peer)
            assert len(cap) == 71 and cap[:8] == bytes.fromhex("0000880044d97080")
            setup = bytes.fromhex("04110008110101") + "MACOSCI".encode("cp037")
            setup += bytes.fromhex("1104091d480020000613040a")
            host_write_5250(peer, setup + bytes.fromhex("04520008"))
            events.put("screen")
            reply = host_read_5250(peer)
            assert reply[2] == 0xF1, f"expected Enter AID 0xf1, got {reply[:3].hex()}"
            assert bytes.fromhex("11040a") + "OK".encode("cp037") in reply
            events.put("aid-ok")
            while peer.recv(1024):
                pass
            events.put("closed")
    except Exception as exc:
        events.put(exc)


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
            return resp.status, dict(resp.headers), raw, c.split(";", 1)[0] if c else None
    except urllib.error.HTTPError as err:
        return err.code, dict(err.headers), err.read(), None


def start_server(binary: Path, web_root: Path, state_dir: Path, env: dict):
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


def stop_server(proc: subprocess.Popen) -> None:
    if proc.poll() is None:
        proc.terminate()
        try:
            proc.wait(timeout=10)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait(timeout=5)


def package_tarball(version: str, server_bin: Path, desktop_bin: Path, web_root: Path, req_doc: Path, out: Path) -> None:
    res = subprocess.run(
        [
            sys.executable,
            str(ROOT / "scripts/package-linux.py"),
            "--version", version,
            "--server-bin", str(server_bin),
            "--desktop-bin", str(desktop_bin),
            "--web-root", str(web_root),
            "--requirements-doc", str(req_doc),
            "--output", str(out),
        ],
        capture_output=True,
        text=True,
        check=True,
    )
    meta = json.loads(res.stdout)
    assert meta["version"] == version


def extract_tarball(tar_path: Path, dest: Path) -> Path:
    dest.mkdir(parents=True, exist_ok=True)
    with tarfile.open(tar_path, "r:gz") as tf:
        tf.extractall(dest)
    roots = [p for p in dest.iterdir() if p.is_dir()]
    assert len(roots) == 1
    return roots[0]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--server", type=Path, default=ROOT / "target/debug/ts5250-server")
    parser.add_argument("--desktop", type=Path, default=ROOT / "target/debug/ts5250-desktop")
    parser.add_argument("--web-root", type=Path, default=ROOT / "ui/dist")
    args = parser.parse_args()

    req_doc = ROOT / "docs/reference/macos-distribution.md"
    assert args.server.is_file(), f"missing server binary: {args.server}"
    assert args.desktop.is_file(), f"missing desktop binary: {args.desktop}"
    assert (args.web_root / "index.html").is_file(), f"missing Vue dist: {args.web_root}"
    assert req_doc.is_file(), f"missing requirements doc: {req_doc}"

    with tempfile.TemporaryDirectory(prefix="ts5250-macos-ci-") as tmp:
        tmp_path = Path(tmp)
        empty_path = tmp_path / "no-node"
        empty_path.mkdir()
        no_node_env = {
            k: v for k, v in os.environ.items()
            if not any(w in k.upper() for w in ("AS400", "PUB400", "SECRET", "TS5250_STATE_KEY"))
        }
        no_node_env["PATH"] = str(empty_path)
        assert all(shutil.which(t, path=no_node_env["PATH"]) is None for t in ("node", "npm", "npx"))

        # 1. Build v1 and v2 distribution archives
        tar_v1 = tmp_path / "rs5250-0.1.0-macos.tar.gz"
        tar_v2 = tmp_path / "rs5250-0.2.0-macos.tar.gz"
        package_tarball("0.1.0-macos", args.server, args.desktop, args.web_root, req_doc, tar_v1)
        package_tarball("0.2.0-macos", args.server, args.desktop, args.web_root, req_doc, tar_v2)

        # 2. Fresh install v1 into isolated prefix
        prefix = tmp_path / "prefix"
        state_dir = tmp_path / "state"
        stage_v1 = extract_tarball(tar_v1, tmp_path / "extract-v1")
        subprocess.run(["/bin/sh", str(stage_v1 / "install.sh"), "--prefix", str(prefix)], check=True)
        assert (prefix / "VERSION").read_text(encoding="utf-8").strip() == "0.1.0-macos"
        installed_server = prefix / "bin/ts5250-server"
        installed_web = prefix / "share/web"

        # 3. Node-free account-init, server start, Vue static serving, settings save, synthetic 5250 E2E
        init = subprocess.run(
            [str(installed_server), "account-init", "--state-dir", str(state_dir), "--user", ADMIN_USER],
            input=(ADMIN_PASS + "\n").encode("ascii"),
            capture_output=True,
            env=no_node_env,
            timeout=LIMIT,
        )
        assert init.returncode == 0, init.stderr.decode(errors="replace")

        with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as listener:
            listener.bind(("127.0.0.1", 0))
            listener.listen(1)
            peer_port = listener.getsockname()[1]
            ev: queue.Queue = queue.Queue()
            t = threading.Thread(target=peer_5250, args=(listener, ev), daemon=True)
            t.start()

            proc, origin = start_server(installed_server, installed_web, state_dir, no_node_env)
            try:
                st, hdrs, raw, _ = http_req(origin, "GET", "/healthz")
                assert st == 200 and json.loads(raw) == {"status": "ok"}

                st, hdrs, html, _ = http_req(origin, "GET", "/")
                assert st == 200 and b'id="app"' in html
                parser_html = AssetParser()
                parser_html.feed(html.decode("utf-8"))
                assert parser_html.paths
                for asset in parser_html.paths:
                    ast, _, abody, _ = http_req(origin, "GET", asset)
                    assert ast == 200 and abody

                st, _, _, cookie = http_req(origin, "POST", "/api/access/sessions", {"id": ADMIN_USER, "password": ADMIN_PASS})
                assert st == 201 and cookie

                st, _, raw, _ = http_req(origin, "GET", "/api/settings?scope=personal", cookie=cookie)
                assert st == 200
                ver = json.loads(raw)["version"]
                cfg = {
                    "systems": [{"id": "macsys", "label": "MacSys", "endpoint": {"host": "127.0.0.1", "port": peer_port, "security": "plaintext"}}],
                    "sessions": [{"id": "mac5250", "label": "Mac5250", "system": "macsys", "kind": "display", "ccsid": 37, "device": None}],
                }
                st, _, raw, _ = http_req(origin, "PUT", "/api/settings?scope=personal", {"version": ver, "configuration": cfg}, cookie=cookie)
                assert st == 200, raw.decode(errors="replace")

                st, _, raw, _ = http_req(origin, "POST", "/api/terminals", {"session": "mac5250", "selection": {"scope": "personal"}}, cookie=cookie)
                assert st == 202
                handle = json.loads(raw)["handle"]
                assert ev.get(timeout=LIMIT) == "screen"

                deadline = time.monotonic() + LIMIT
                snap = None
                while time.monotonic() < deadline:
                    st, _, raw, _ = http_req(origin, "GET", f"/api/terminals/{handle}", cookie=cookie)
                    if st == 200:
                        cand = json.loads(raw)
                        if cand.get("view"):
                            snap = cand["view"]
                            break
                    time.sleep(0.05)
                assert snap is not None and snap["version"]

                f1 = snap["fields"][0]
                edits = [{"offset": i, "value": {"kind": "character", "character": ch}} for i, ch in enumerate("OK")]
                for i in range(2, f1["input_length"]):
                    edits.append({"offset": i, "value": {"kind": "null"}})
                draft = {
                    "version": snap["version"],
                    "action": {
                        "type": "commit_draft",
                        "cursor": f1["start"],
                        "aid": "Enter",
                        "fields": [{
                            "start": f1["start"],
                            "length": f1["length"],
                            "edits": edits,
                        }],
                    },
                }
                st, _, raw, _ = http_req(origin, "POST", f"/api/terminals/{handle}/input", draft, cookie=cookie)
                assert st == 200, raw.decode(errors="replace")
                assert ev.get(timeout=LIMIT) == "aid-ok"

                st, _, _, _ = http_req(origin, "DELETE", f"/api/terminals/{handle}", cookie=cookie)
                assert st in (200, 204)
                assert ev.get(timeout=LIMIT) == "closed"

                st, _, _, _ = http_req(origin, "DELETE", "/api/access/sessions/current", cookie=cookie)
                assert st in (200, 204)
            finally:
                stop_server(proc)

        # 4. Upgrade to v2 and verify --state-dir preserved
        stage_v2 = extract_tarball(tar_v2, tmp_path / "extract-v2")
        subprocess.run(["/bin/sh", str(stage_v2 / "install.sh"), "--prefix", str(prefix)], check=True)
        assert (prefix / "VERSION").read_text(encoding="utf-8").strip() == "0.2.0-macos"

        proc, origin = start_server(installed_server, installed_web, state_dir, no_node_env)
        try:
            st, _, _, cookie = http_req(origin, "POST", "/api/access/sessions", {"id": ADMIN_USER, "password": ADMIN_PASS})
            assert st == 201 and cookie
            st, _, raw, _ = http_req(origin, "GET", "/api/settings?scope=personal", cookie=cookie)
            assert st == 200
            saved = json.loads(raw)["configuration"]
            assert any(s["id"] == "mac5250" for s in saved["sessions"])
        finally:
            stop_server(proc)

        # 5. Tampered archive must fail-closed and preserve installed v2 + state
        tampered = extract_tarball(tar_v2, tmp_path / "extract-tampered")
        idx = tampered / "share/web/index.html"
        idx.write_bytes(idx.read_bytes() + b"<!--tamper-->")
        bad = subprocess.run(["/bin/sh", str(tampered / "install.sh"), "--prefix", str(prefix)], capture_output=True)
        assert bad.returncode != 0, "tampered install unexpectedly succeeded"
        assert (prefix / "VERSION").read_text(encoding="utf-8").strip() == "0.2.0-macos"
        assert (state_dir / "settings.lock").exists()

        # 6. Uninstall removes prefix payload only and preserves --state-dir
        subprocess.run(["/bin/sh", str(prefix / "uninstall.sh"), "--prefix", str(prefix)], check=True)
        assert not (prefix / "bin/ts5250-server").exists()
        assert (state_dir / "settings.lock").exists()

    print(json.dumps({
        "platform": sys.platform,
        "no_node_path": True,
        "package_v1_v2": True,
        "fresh_install": True,
        "vue_dist_served": True,
        "synthetic_5250_connect_input_close": True,
        "upgrade_preserves_state": True,
        "tampered_archive_rejected": True,
        "uninstall_preserves_state": True,
    }), flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
