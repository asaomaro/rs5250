#!/usr/bin/env python3
"""Measure full Linux process-tree resources (RSS, PSS, FDs, threads, startup) for ts5250-desktop across idle, active, and multi-connection long-run scenarios."""
import argparse
import importlib.util
import json
import os
from pathlib import Path
import platform
import queue
import shutil
import socket
import statistics
import subprocess
import sys
import tempfile
import threading
import time
from urllib.parse import urlsplit
import urllib.request

ROOT = Path(__file__).resolve().parents[1]
LIMIT = 20
SYNTHETIC_PASSWORD = 'testbenchmarksample'
INITIAL_5250_SCREEN = bytes.fromhex('0440041100081101021d40002000041101081d400027000413010304420000')
TN3270_SCREEN = bytes([
    0x7e, 0xc2, 0x1d, 0xe0, 0x28, 0x42, 0xf6, 0xc1, 0x11, 0x40, 0x4a, 0x1d, 0xc0, 0x13,
    0x11, 0x40, 0x50, 0x1d, 0xcc, 0xe2, 0xc5, 0xc3, 0xd9, 0xc5, 0xe3, 0x11, 0x40, 0x5e,
    0x1d, 0xe0,
])
PRINTER_ACK = bytes.fromhex('000a12a0010204000001')


def load_module(name, filename):
    spec = importlib.util.spec_from_file_location(name, ROOT / 'scripts' / filename)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def endpoint(url):
    parsed = urlsplit(url)
    assert parsed.scheme == 'http' and parsed.hostname == '127.0.0.1' and parsed.port
    return parsed.hostname, parsed.port


def assert_closed(url):
    deadline = time.monotonic() + 5
    while time.monotonic() < deadline:
        with socket.socket() as conn:
            conn.settimeout(0.3)
            if conn.connect_ex(endpoint(url)) != 0:
                return
        time.sleep(0.05)
    raise AssertionError(f'HTTP listener stayed open: {url}')


def proc_stat(pid):
    try:
        raw = Path(f'/proc/{pid}/stat').read_text(encoding='utf-8', errors='replace')
    except OSError:
        return None
    right = raw.rsplit(')', 1)
    if len(right) != 2:
        return None
    fields = right[1].split()
    if len(fields) <= 19:
        return None
    try:
        return {
            'state': fields[0],
            'ppid': int(fields[1]),
            'pgrp': int(fields[2]),
            'starttime': int(fields[19]),
        }
    except ValueError:
        return None


def sample_process_tree(root_pid, observed):
    children = {}
    stats = {}
    for entry in os.listdir('/proc'):
        if not entry.isdigit():
            continue
        pid = int(entry)
        st = proc_stat(pid)
        if st is None:
            continue
        stats[pid] = st
        children.setdefault(st['ppid'], []).append(pid)

    if root_pid not in stats:
        return {'process_count': 0, 'rss_kb': 0, 'pss_kb': 0, 'fd_count': 0, 'thread_count': 0, 'by_comm': {}}

    tree = []
    stack = [root_pid]
    seen = set()
    while stack:
        pid = stack.pop()
        if pid in seen:
            continue
        seen.add(pid)
        tree.append(pid)
        observed.add((pid, stats[pid]['starttime']))
        for child in children.get(pid, ()):
            if child not in seen:
                stack.append(child)

    rss_total = 0
    pss_total = 0
    pss_complete = True
    fd_total = 0
    thread_total = 0
    by_comm = {}

    for pid in tree:
        try:
            comm = Path(f'/proc/{pid}/comm').read_text(encoding='utf-8', errors='replace').strip()
            status_text = Path(f'/proc/{pid}/status').read_text(encoding='utf-8', errors='replace')
            fd_count = len(os.listdir(f'/proc/{pid}/fd'))
        except OSError:
            continue
        rss_kb = 0
        threads = 0
        for line in status_text.splitlines():
            if line.startswith('VmRSS:'):
                parts = line.split()
                if len(parts) >= 2 and parts[1].isdigit():
                    rss_kb = int(parts[1])
            elif line.startswith('Threads:'):
                parts = line.split()
                if len(parts) >= 2 and parts[1].isdigit():
                    threads = int(parts[1])
        pss_kb = None
        try:
            for line in Path(f'/proc/{pid}/smaps_rollup').read_text(encoding='utf-8', errors='replace').splitlines():
                if line.startswith('Pss:'):
                    parts = line.split()
                    if len(parts) >= 2 and parts[1].isdigit():
                        pss_kb = int(parts[1])
                    break
        except OSError:
            pss_kb = None
        if pss_kb is None:
            pss_complete = False
        else:
            pss_total += pss_kb
        rss_total += rss_kb
        fd_total += fd_count
        thread_total += threads
        bucket = by_comm.setdefault(comm, {'count': 0, 'rss_kb': 0, 'fd_count': 0})
        bucket['count'] += 1
        bucket['rss_kb'] += rss_kb
        bucket['fd_count'] += fd_count

    return {
        'process_count': len(tree),
        'rss_kb': rss_total,
        'pss_kb': pss_total if pss_complete else None,
        'fd_count': fd_total,
        'thread_count': thread_total,
        'by_comm': by_comm,
    }


def assert_no_residual_processes(root_pid, observed):
    deadline = time.monotonic() + 5
    while time.monotonic() < deadline:
        alive = False
        for pid, starttime in observed:
            st = proc_stat(pid)
            if st is not None and st['starttime'] == starttime and st['state'] != 'Z':
                alive = True
                break
        if not alive:
            for entry in os.listdir('/proc'):
                if not entry.isdigit():
                    continue
                st = proc_stat(int(entry))
                if st is not None and st['pgrp'] == root_pid and st['state'] != 'Z':
                    alive = True
                    break
        if not alive:
            return
        time.sleep(0.05)
    raise AssertionError(f'residual desktop/WebKit process remained after exit of root {root_pid}')


def http_raw(origin, method, path, body=None, cookie=None):
    headers = {'Origin': origin.rstrip('/')}
    if body is not None:
        headers['Content-Type'] = 'application/json'
    if cookie:
        headers['Cookie'] = cookie
    data = json.dumps(body).encode('utf-8') if body is not None else None
    req = urllib.request.Request(origin.rstrip('/') + path, data=data, headers=headers, method=method)
    with urllib.request.urlopen(req, timeout=LIMIT) as res:
        set_cookie = res.headers.get('Set-Cookie', '').split(';', 1)[0]
        return res.status, res.read(), set_cookie


def http_json(origin, method, path, body=None, cookie=None):
    status, raw, set_cookie = http_raw(origin, method, path, body, cookie)
    return status, json.loads(raw.decode('utf-8')) if raw else None, set_cookie


def eventually(predicate, label, timeout=LIMIT):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        value = predicate()
        if value:
            return value
        time.sleep(0.03)
    raise AssertionError(f'timeout waiting for: {label}')


class DesktopProcess:
    def __init__(self, binary, args, env):
        self.started_at = time.monotonic()
        self.process = subprocess.Popen(
            [str(binary), *map(str, args)],
            env=env,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
            text=True,
            encoding='utf-8',
            start_new_session=True,
        )
        self.events = queue.Queue()
        self.reader = threading.Thread(target=self._read, daemon=True)
        self.reader.start()

    def _read(self):
        for line in iter(lambda: self.process.stdout.readline(8192), ''):
            line = line.strip()
            if not line.startswith('{'):
                continue
            try:
                item = json.loads(line)
            except ValueError:
                continue
            if isinstance(item, dict) and isinstance(item.get('event'), str):
                item['_ts'] = time.monotonic()
                self.events.put(item)
        self.events.put({'event': 'eof', '_ts': time.monotonic()})

    def wait_event(self, predicate, label, timeout=LIMIT):
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            try:
                item = self.events.get(timeout=max(0.05, deadline - time.monotonic()))
            except queue.Empty:
                continue
            if predicate(item):
                return item
            if item.get('event') == 'eof':
                raise AssertionError(f'desktop exited before {label}')
        raise AssertionError(f'timeout waiting for: {label}')

    def terminate_clean(self):
        if self.process.poll() is None:
            self.process.terminate()
        code = self.process.wait(timeout=10)
        assert code == 0, f'expected clean exit 0, got {code}'
        self.reader.join(timeout=3)
        assert not self.reader.is_alive()

    def close(self):
        if self.process.poll() is None:
            self.process.terminate()
            try:
                self.process.wait(timeout=5)
            except subprocess.TimeoutExpired:
                self.process.kill()
                self.process.wait(timeout=5)
        self.reader.join(timeout=2)
        if self.process.stdout:
            self.process.stdout.close()


def send_eor_frame(conn, body):
    escaped = bytearray()
    for byte in body:
        escaped.append(byte)
        if byte == 0xff:
            escaped.append(0xff)
    escaped.extend(b'\xff\xef')
    conn.sendall(escaped)


def send_printer_record(conn, opcode, flags, body):
    length = len(body) + 10
    header = bytes([
        (length >> 8) & 0xff, length & 0xff, 0x12, 0xa0,
        0x90 if opcode == 0 else 0x00, 0x00, 0x04, flags, 0x00, opcode,
    ])
    send_eor_frame(conn, header + body)


def read_eor_frame(conn):
    frame = bytearray()
    while True:
        chunk = conn.recv(1)
        if not chunk:
            raise AssertionError('unexpected EOF before IAC EOR')
        byte = chunk[0]
        if byte == 0xff:
            nxt = conn.recv(1)
            if not nxt:
                raise AssertionError('truncated IAC sequence')
            if nxt[0] == 0xff:
                frame.append(0xff)
            elif nxt[0] == 0xef:
                return bytes(frame)
            else:
                raise AssertionError(f'unexpected IAC byte {nxt[0]:#x}')
        else:
            frame.append(byte)


def peer_5250(listener, wire, cycles, results):
    try:
        for _ in range(cycles):
            with listener.accept()[0] as conn:
                conn.settimeout(LIMIT)
                conn.sendall(bytes.fromhex('fffd00fffb00'))
                assert wire.read_exact(conn, 6) == bytes.fromhex('fffb00fffd00')
                wire.host_write(conn, INITIAL_5250_SCREEN)
                reply = wire.host_read(conn)
                assert reply[:3] == bytes([1, 3, 0xf1])
                assert bytes.fromhex('c1c2') in reply and bytes.fromhex('e7e8') in reply
                assert conn.recv(1) == b'', '5250 peer did not close cleanly'
        results.put(('5250', True))
    except BaseException as err:
        results.put(('5250', err))


def peer_3270(listener, wire, cycles, results):
    try:
        for _ in range(cycles):
            with listener.accept()[0] as conn:
                conn.settimeout(LIMIT)
                conn.sendall(bytes([255, 253, 25, 255, 251, 25, 255, 253, 0, 255, 251, 0]))
                assert wire.read_exact(conn, 12) == bytes([255, 251, 25, 255, 253, 25, 255, 251, 0, 255, 253, 0])
                send_eor_frame(conn, TN3270_SCREEN)
                reply = read_eor_frame(conn)
                assert reply[0] == 0x7d
                assert conn.recv(1) == b'', '3270 peer did not close cleanly'
        results.put(('3270', True))
    except BaseException as err:
        results.put(('3270', err))


def peer_vt(listener, cycles, results):
    try:
        for _ in range(cycles):
            with listener.accept()[0] as conn:
                conn.settimeout(LIMIT)
                conn.sendall(b'\x1b[31mX\x1b[0m\r\nB')
                buf = bytearray()
                while b'hi' not in buf:
                    chunk = conn.recv(64)
                    assert chunk, 'VT closed before receiving hi'
                    buf.extend(chunk)
                conn.sendall(b'OK')
                assert conn.recv(1) == b'', 'VT peer did not close cleanly'
        results.put(('vt', True))
    except BaseException as err:
        results.put(('vt', err))


def peer_printer(listener, wire, cycles, results):
    try:
        for _ in range(cycles):
            with listener.accept()[0] as conn:
                conn.settimeout(LIMIT)
                conn.sendall(bytes([255, 253, 0, 255, 251, 0]))
                assert wire.read_exact(conn, 6) == bytes([255, 251, 0, 255, 253, 0])
                status = bytearray([0x40] * 62)
                status[6:10] = bytes([0xc9, 0xf9, 0xf0, 0xf2])
                send_printer_record(conn, 0, 0, bytes(status))
                send_printer_record(conn, 1, 0, bytes([0x4c, 0x0e, 0x45, 0x41, 0x0f, 0x0c, 0xc2]))
                assert read_eor_frame(conn) == PRINTER_ACK
                send_printer_record(conn, 1, 8, b'')
                assert read_eor_frame(conn) == PRINTER_ACK
                assert conn.recv(1) == b'', 'printer peer did not close cleanly'
        results.put(('printer', True))
    except BaseException as err:
        results.put(('printer', err))


def prepare_env(temp, display_name):
    empty_path = temp / 'no-node'
    empty_path.mkdir()
    env = {k: v for k, v in os.environ.items()
           if not any(w in k.upper() for w in ('TS5250_STATE_KEY', 'AS400', 'PUB400', 'SECRET'))}
    env['PATH'] = str(empty_path)
    assert all(shutil.which(tool, path=env['PATH']) is None for tool in ('node', 'npm', 'npx'))
    env.update(
        DISPLAY=display_name,
        GDK_BACKEND='x11',
        LIBGL_ALWAYS_SOFTWARE='1',
        WEBKIT_DISABLE_DMABUF_RENDERER='1',
    )
    env.pop('WAYLAND_DISPLAY', None)
    return env


def init_state(server_bin, state_dir, env):
    init = subprocess.run(
        [str(server_bin), 'account-init', '--state-dir', str(state_dir), '--user', 'testadmin'],
        input=(SYNTHETIC_PASSWORD + '\n').encode('ascii'),
        capture_output=True,
        env=env,
        timeout=LIMIT,
    )
    assert init.returncode == 0 and not init.stdout


def sign_in(origin):
    st, _, cookie = http_json(origin, 'POST', '/api/access/sessions',
                              {'id': 'testadmin', 'password': SYNTHETIC_PASSWORD})
    assert st in (200, 201) and cookie
    return cookie


def exercise_5250(origin, cookie, session_id):
    st, opened, _ = http_json(origin, 'POST', '/api/terminals',
                              {'session': session_id, 'selection': {'scope': 'personal'}}, cookie)
    assert st == 202
    handle = opened['handle']
    snap = eventually(lambda: (
        (r := http_json(origin, 'GET', f'/api/terminals/{handle}', cookie=cookie)[1])
        if http_json(origin, 'GET', f'/api/terminals/{handle}', cookie=cookie)[1].get('state') == 'open'
        and not (http_json(origin, 'GET', f'/api/terminals/{handle}', cookie=cookie)[1].get('view') or {}).get('locked')
        and len((http_json(origin, 'GET', f'/api/terminals/{handle}', cookie=cookie)[1].get('view') or {}).get('fields') or []) == 2
        else None
    ), f'5250 {session_id} ready')
    f1, f2 = snap['view']['fields'][0], snap['view']['fields'][1]

    def field_edits(field, text):
        edits = [{'offset': i, 'value': {'kind': 'character', 'character': ch}} for i, ch in enumerate(text)]
        for i in range(len(text), field['input_length']):
            edits.append({'offset': i, 'value': {'kind': 'null'}})
        return {'start': field['start'], 'length': field['length'], 'edits': edits}

    action = {'type': 'commit_draft', 'fields': [field_edits(f1, 'AB'), field_edits(f2, 'XY')],
              'cursor': f1['start'], 'aid': 'Enter'}
    st, res, _ = http_json(origin, 'POST', f'/api/terminals/{handle}/input',
                           {'version': snap['view']['version'], 'action': action}, cookie)
    assert st == 200 and res.get('outcome') == 'accepted'
    return handle


def exercise_3270(origin, cookie, session_id):
    st, opened, _ = http_json(origin, 'POST', '/api/terminals',
                              {'session': session_id, 'selection': {'scope': 'personal'}}, cookie)
    assert st == 202
    handle = opened['handle']

    def ready():
        _, s, _ = http_json(origin, 'GET', f'/api/terminals/{handle}', cookie=cookie)
        view = s.get('view') or {}
        return s if s.get('state') == 'open' and not view.get('locked') and view.get('rows') == 24 else None

    snap = eventually(ready, '3270 ready')
    st, res, _ = http_json(origin, 'POST', f'/api/terminals/{handle}/input',
                           {'version': snap['view']['version'], 'action': {'type': 'text', 'text': 'B'}}, cookie)
    assert st == 200
    st, res, _ = http_json(origin, 'POST', f'/api/terminals/{handle}/input',
                           {'version': res['next']['view']['version'], 'action': {'type': 'aid', 'key': 'Enter'}}, cookie)
    assert st == 200
    return handle


def exercise_vt(origin, cookie, session_id):
    st, opened, _ = http_json(origin, 'POST', '/api/terminals',
                              {'session': session_id, 'selection': {'scope': 'personal'}}, cookie)
    assert st == 202
    handle = opened['handle']

    def ready():
        _, s, _ = http_json(origin, 'GET', f'/api/terminals/{handle}', cookie=cookie)
        view = s.get('view') or {}
        cells = view.get('cells') or []
        return s if s.get('state') == 'open' and cells and cells[0][0] == 'X' else None

    snap = eventually(ready, 'VT ready')
    st, res, _ = http_json(origin, 'POST', f'/api/terminals/{handle}/input',
                           {'version': snap['view']['input_version'], 'action': {'type': 'text', 'text': 'hi'}}, cookie)
    assert st == 200
    st, res, _ = http_json(origin, 'POST', f'/api/terminals/{handle}/input',
                           {'version': res['next']['view']['version'], 'action': {'type': 'resize', 'rows': 26, 'columns': 82}}, cookie)
    assert st == 200
    return handle


def exercise_printer(origin, cookie, session_id):
    st, opened, _ = http_json(origin, 'POST', '/api/printers',
                              {'session': session_id, 'selection': {'scope': 'personal'}}, cookie)
    assert st == 202
    handle = opened['handle']

    def awaiting():
        _, s, _ = http_json(origin, 'GET', f'/api/printers/{handle}', cookie=cookie)
        jobs = s.get('jobs') or []
        return s if s.get('state') == 'waiting_for_output' and jobs and jobs[0].get('judgment') == 'awaiting' else None

    eventually(awaiting, 'printer awaiting')
    st, prev, _ = http_raw(origin, 'GET', f'/api/printers/{handle}/jobs/1/preview', cookie=cookie)
    assert st == 200 and '一'.encode('utf-8') in prev
    st, file_body, _ = http_raw(origin, 'GET', f'/api/printers/{handle}/jobs/1/file', cookie=cookie)
    assert st == 200 and file_body == prev
    st, dec, _ = http_json(origin, 'POST', f'/api/printers/{handle}/jobs/1/decision', {'decision': 'written'}, cookie)
    assert st == 200 and dec.get('accepted') is True
    return handle


def run_idle_round(desktop_bin, server_bin, web_root, display_name):
    with tempfile.TemporaryDirectory(prefix='ts5250-bench-idle-') as temp_dir:
        temp = Path(temp_dir)
        env = prepare_env(temp, display_name)
        state = temp / 'state'
        init_state(server_bin, state, env)
        observed = set()
        d = DesktopProcess(desktop_bin, ['--web-root', web_root, '--accounts', '--state-dir', state, '--smoke-test'], env)
        try:
            srv = d.wait_event(lambda e: e.get('event') == 'server-ready', 'server-ready')
            origin = srv['url']
            d.wait_event(lambda e: e.get('event') == 'vue-ready' and e.get('vue') is True and e.get('health') is True, 'vue-ready')
            ui = d.wait_event(lambda e: e.get('event') == 'vue-ui' and e.get('role') == 'guest', 'guest ui')
            server_ready_ms = round((srv['_ts'] - d.started_at) * 1000)
            ui_ready_ms = round((ui['_ts'] - d.started_at) * 1000)
            after_ready = sample_process_tree(d.process.pid, observed)
            time.sleep(5)
            after_idle_5s = sample_process_tree(d.process.pid, observed)
            d.terminate_clean()
            assert_closed(origin)
            assert_no_residual_processes(d.process.pid, observed)
            return {
                'server_ready_ms': server_ready_ms,
                'ui_ready_ms': ui_ready_ms,
                'after_ready': after_ready,
                'after_idle_5s': after_idle_5s,
                'residual_processes': 0,
            }
        finally:
            d.close()


def run_active_round(desktop_bin, server_bin, web_root, display_name, wire):
    with tempfile.TemporaryDirectory(prefix='ts5250-bench-active-') as temp_dir, \
            socket.socket() as l5250, socket.socket() as lprt:
        temp = Path(temp_dir)
        env = prepare_env(temp, display_name)
        state = temp / 'state'
        init_state(server_bin, state, env)
        for sock in (l5250, lprt):
            sock.bind(('127.0.0.1', 0))
            sock.listen(2)
            sock.settimeout(LIMIT)
        results = queue.Queue()
        threads = [
            threading.Thread(target=peer_5250, args=(l5250, wire, 1, results), daemon=True),
            threading.Thread(target=peer_printer, args=(lprt, wire, 1, results), daemon=True),
        ]
        for t in threads:
            t.start()
        observed = set()
        d = DesktopProcess(desktop_bin, ['--web-root', web_root, '--accounts', '--state-dir', state, '--smoke-test'], env)
        try:
            origin = d.wait_event(lambda e: e.get('event') == 'server-ready', 'server-ready')['url']
            d.wait_event(lambda e: e.get('event') == 'vue-ready' and e.get('vue') is True and e.get('health') is True, 'vue-ready')
            d.wait_event(lambda e: e.get('event') == 'vue-ui' and e.get('role') == 'guest', 'guest ui')
            cookie = sign_in(origin)
            _, cur, _ = http_json(origin, 'GET', '/api/settings?scope=personal', cookie=cookie)
            cfg = {
                'systems': [
                    {'id': 's5250', 'label': '5250', 'endpoint': {'host': '127.0.0.1', 'port': l5250.getsockname()[1], 'security': 'plaintext'}},
                    {'id': 'sprt', 'label': 'Printer', 'endpoint': {'host': '127.0.0.1', 'port': lprt.getsockname()[1], 'security': 'plaintext'}},
                ],
                'sessions': [
                    {'id': 'd5250', 'label': '5250', 'system': 's5250', 'kind': 'display', 'ccsid': 37},
                    {'id': 'p5250', 'label': 'Printer', 'system': 'sprt', 'kind': 'printer', 'ccsid': 939,
                     'printer_options': {'output_mode': 'confirm'}},
                ],
            }
            st, _, _ = http_json(origin, 'PUT', '/api/settings?scope=personal',
                                 {'version': cur['version'], 'configuration': cfg}, cookie)
            assert st == 200
            h5250 = exercise_5250(origin, cookie, 'd5250')
            hprt = exercise_printer(origin, cookie, 'p5250')
            during_active = sample_process_tree(d.process.pid, observed)
            assert http_json(origin, 'DELETE', f'/api/terminals/{h5250}', cookie=cookie)[0] == 200
            assert http_json(origin, 'DELETE', f'/api/printers/{hprt}', cookie=cookie)[0] == 200
            assert http_raw(origin, 'DELETE', '/api/access/sessions/current', cookie=cookie)[0] == 204
            time.sleep(2)
            after_logout = sample_process_tree(d.process.pid, observed)
            for _ in range(2):
                name, outcome = results.get(timeout=LIMIT)
                if isinstance(outcome, BaseException):
                    raise RuntimeError(f'peer {name} failed: {outcome}') from outcome
            for t in threads:
                t.join(timeout=2)
                assert not t.is_alive()
            d.terminate_clean()
            assert_closed(origin)
            assert_no_residual_processes(d.process.pid, observed)
            return {
                'during_active': during_active,
                'after_logout': after_logout,
                'all_peers_eof': True,
                'residual_processes': 0,
            }
        finally:
            d.close()


def run_long_run_round(desktop_bin, server_bin, web_root, display_name, wire, cycles=5):
    with tempfile.TemporaryDirectory(prefix='ts5250-bench-longrun-') as temp_dir, \
            socket.socket() as l5250, socket.socket() as l3270, socket.socket() as lvt, socket.socket() as lprt:
        temp = Path(temp_dir)
        env = prepare_env(temp, display_name)
        state = temp / 'state'
        init_state(server_bin, state, env)
        for sock in (l5250, l3270, lvt, lprt):
            sock.bind(('127.0.0.1', 0))
            sock.listen(4)
            sock.settimeout(LIMIT)
        results = queue.Queue()
        threads = [
            threading.Thread(target=peer_5250, args=(l5250, wire, cycles, results), daemon=True),
            threading.Thread(target=peer_3270, args=(l3270, wire, cycles, results), daemon=True),
            threading.Thread(target=peer_vt, args=(lvt, cycles, results), daemon=True),
            threading.Thread(target=peer_printer, args=(lprt, wire, cycles, results), daemon=True),
        ]
        for t in threads:
            t.start()
        observed = set()
        d = DesktopProcess(desktop_bin, ['--web-root', web_root, '--accounts', '--state-dir', state, '--smoke-test'], env)
        try:
            origin = d.wait_event(lambda e: e.get('event') == 'server-ready', 'server-ready')['url']
            d.wait_event(lambda e: e.get('event') == 'vue-ready' and e.get('vue') is True and e.get('health') is True, 'vue-ready')
            d.wait_event(lambda e: e.get('event') == 'vue-ui' and e.get('role') == 'guest', 'guest ui')
            cookie = sign_in(origin)
            _, cur, _ = http_json(origin, 'GET', '/api/settings?scope=personal', cookie=cookie)
            cfg = {
                'systems': [
                    {'id': 's5250', 'label': '5250', 'endpoint': {'host': '127.0.0.1', 'port': l5250.getsockname()[1], 'security': 'plaintext'}},
                    {'id': 's3270', 'label': '3270', 'endpoint': {'host': '127.0.0.1', 'port': l3270.getsockname()[1], 'security': 'plaintext'}},
                    {'id': 'svt', 'label': 'VT', 'endpoint': {'host': '127.0.0.1', 'port': lvt.getsockname()[1], 'security': 'plaintext'}},
                    {'id': 'sprt', 'label': 'Printer', 'endpoint': {'host': '127.0.0.1', 'port': lprt.getsockname()[1], 'security': 'plaintext'}},
                ],
                'sessions': [
                    {'id': 'd5250', 'label': '5250', 'system': 's5250', 'kind': 'display', 'ccsid': 37},
                    {'id': 'd3270', 'label': '3270', 'system': 's3270', 'kind': 'tn3270'},
                    {'id': 'dvt', 'label': 'VT', 'system': 'svt', 'kind': 'vt'},
                    {'id': 'p5250', 'label': 'Printer', 'system': 'sprt', 'kind': 'printer', 'ccsid': 939,
                     'printer_options': {'output_mode': 'confirm'}},
                ],
            }
            st, _, _ = http_json(origin, 'PUT', '/api/settings?scope=personal',
                                 {'version': cur['version'], 'configuration': cfg}, cookie)
            assert st == 200
            baseline = sample_process_tree(d.process.pid, observed)
            cycle_samples = []
            for _ in range(cycles):
                h5250 = exercise_5250(origin, cookie, 'd5250')
                h3270 = exercise_3270(origin, cookie, 'd3270')
                hvt = exercise_vt(origin, cookie, 'dvt')
                hprt = exercise_printer(origin, cookie, 'p5250')
                assert http_json(origin, 'DELETE', f'/api/terminals/{h5250}', cookie=cookie)[0] == 200
                assert http_json(origin, 'DELETE', f'/api/terminals/{h3270}', cookie=cookie)[0] == 200
                assert http_json(origin, 'DELETE', f'/api/terminals/{hvt}', cookie=cookie)[0] == 200
                assert http_json(origin, 'DELETE', f'/api/printers/{hprt}', cookie=cookie)[0] == 200
                cycle_samples.append(sample_process_tree(d.process.pid, observed))
            assert http_raw(origin, 'DELETE', '/api/access/sessions/current', cookie=cookie)[0] == 204
            time.sleep(5)
            after_settle_5s = sample_process_tree(d.process.pid, observed)
            assert after_settle_5s['fd_count'] <= baseline['fd_count'] + 16, \
                f"FD leak: baseline={baseline['fd_count']} settle={after_settle_5s['fd_count']}"
            assert cycle_samples[-1]['fd_count'] - cycle_samples[0]['fd_count'] <= 16, \
                f"FD growth across cycles: c1={cycle_samples[0]['fd_count']} cN={cycle_samples[-1]['fd_count']}"
            for _ in range(4):
                name, outcome = results.get(timeout=LIMIT)
                if isinstance(outcome, BaseException):
                    raise RuntimeError(f'peer {name} failed: {outcome}') from outcome
            for t in threads:
                t.join(timeout=2)
                assert not t.is_alive()
            d.terminate_clean()
            assert_closed(origin)
            assert_no_residual_processes(d.process.pid, observed)
            return {
                'sessions_completed': cycles * 4,
                'baseline': baseline,
                'cycle_1': cycle_samples[0],
                'cycle_last': cycle_samples[-1],
                'after_settle_5s': after_settle_5s,
                'fd_delta_settle_vs_baseline': after_settle_5s['fd_count'] - baseline['fd_count'],
                'all_peers_eof': True,
                'residual_processes': 0,
            }
        finally:
            d.close()


def main():
    if not sys.platform.startswith('linux'):
        raise SystemExit('Linux only')
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--desktop', type=Path, default=ROOT / 'target/debug/ts5250-desktop')
    parser.add_argument('--server', type=Path, default=ROOT / 'target/debug/ts5250-server')
    parser.add_argument('--web-root', type=Path, default=ROOT / 'ui/dist')
    parser.add_argument('--xvfb', default=shutil.which('Xvfb'))
    parser.add_argument('--idle-rounds', type=int, default=3)
    parser.add_argument('--active-rounds', type=int, default=2)
    parser.add_argument('--long-run-rounds', type=int, default=2)
    parser.add_argument('--long-run-cycles', type=int, default=5)
    args = parser.parse_args()
    if not args.xvfb:
        parser.error('specify Xvfb with --xvfb')
    wire = load_module('terminal_webview_smoke', 'terminal-webview-smoke.py')
    with wire.display_server(args.xvfb) as display_name:
        idle = [run_idle_round(args.desktop.resolve(), args.server.resolve(), args.web_root.resolve(), display_name)
                for _ in range(args.idle_rounds)]
        active = [run_active_round(args.desktop.resolve(), args.server.resolve(), args.web_root.resolve(), display_name, wire)
                  for _ in range(args.active_rounds)]
        long_run = [run_long_run_round(args.desktop.resolve(), args.server.resolve(), args.web_root.resolve(), display_name, wire, args.long_run_cycles)
                    for _ in range(args.long_run_rounds)]

    report = {
        'environment': {
            'os': 'linux',
            'kernel': platform.release(),
            'arch': platform.machine(),
            'cpus': os.cpu_count(),
            'binary_profile': 'release' if 'release' in str(args.desktop) else 'debug',
            'no_node_path': True,
            'renderer': 'xvfb-software',
        },
        'idle': {
            'rounds': idle,
            'median_ui_ready_ms': statistics.median(r['ui_ready_ms'] for r in idle),
            'max_idle_rss_kb': max(r['after_idle_5s']['rss_kb'] for r in idle),
            'max_idle_pss_kb': max((r['after_idle_5s']['pss_kb'] for r in idle if r['after_idle_5s']['pss_kb'] is not None), default=None),
        },
        'active': {
            'rounds': active,
            'max_active_rss_kb': max(r['during_active']['rss_kb'] for r in active),
            'max_active_pss_kb': max((r['during_active']['pss_kb'] for r in active if r['during_active']['pss_kb'] is not None), default=None),
        },
        'long_run': {
            'rounds': long_run,
            'max_settle_rss_kb': max(r['after_settle_5s']['rss_kb'] for r in long_run),
            'max_settle_pss_kb': max((r['after_settle_5s']['pss_kb'] for r in long_run if r['after_settle_5s']['pss_kb'] is not None), default=None),
            'max_fd_delta_settle_vs_baseline': max(r['fd_delta_settle_vs_baseline'] for r in long_run),
        },
    }
    print(json.dumps(report, indent=2), flush=True)


if __name__ == '__main__':
    main()
