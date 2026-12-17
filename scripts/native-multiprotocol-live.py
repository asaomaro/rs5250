#!/usr/bin/env python3
"""Check anonymous 3270 and VT sign-on screens through the native saved-session API."""

import argparse
from contextlib import contextmanager
import json
import os
from pathlib import Path
import queue
import re
import shutil
import subprocess
import sys
import tempfile
import threading
import time
import urllib.request

ROOT = Path(__file__).resolve().parents[1]
READY = re.compile(rb'listen (http://127\.0\.0\.1:[0-9]{1,5}/)\r?\n')
LIMIT = 15
HIDDEN = 1 << 8
PROTECTED = 1 << 7
FIELD = 1 << 9


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *args, **kwargs):
        return None


HTTP = urllib.request.build_opener(urllib.request.ProxyHandler({}), NoRedirect())


@contextmanager
def server(binary, root):
    env = {key: value for key, value in os.environ.items()
           if not any(word in key.upper() for word in ('AS400', 'PUB400', 'SECRET', 'TS5250_STATE_KEY'))}
    env['PATH'] = str(Path(env['SYSTEMROOT']) / 'System32') if sys.platform == 'win32' else str(root)
    assert all(shutil.which(tool, path=env['PATH']) is None for tool in ('node', 'npm', 'npx'))
    command = [str(binary), '--web-root', str(ROOT / 'ui/dist'), '--state-dir', str(root / 'state')]
    with subprocess.Popen(command, env=env, stdin=subprocess.DEVNULL,
                          stdout=subprocess.DEVNULL, stderr=subprocess.PIPE) as process:
        receipt = queue.Queue()

        def read_startup():
            ready = False
            for line in iter(lambda: process.stderr.readline(256), b''):
                match = None if ready else READY.fullmatch(line)
                if match:
                    receipt.put(match[1].decode('ascii'))
                    ready = True
            if not ready:
                receipt.put(None)

        reader = threading.Thread(target=read_startup, daemon=True)
        reader.start()
        try:
            origin = receipt.get(timeout=LIMIT)
            assert origin and process.poll() is None, 'native startup failed'
            yield origin
        finally:
            if process.poll() is None:
                process.terminate()
                try:
                    process.wait(timeout=LIMIT)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait(timeout=LIMIT)
            reader.join(timeout=LIMIT)


def request(origin, method, path, value=None):
    body = None if value is None else json.dumps(value).encode('ascii')
    headers = {'Origin': origin.rstrip('/')}
    if body is not None:
        headers['Content-Type'] = 'application/json'
    req = urllib.request.Request(origin + 'api/' + path, method=method, headers=headers, data=body)
    with HTTP.open(req, timeout=LIMIT) as response:
        return json.load(response)


def install(origin, host):
    settings = request(origin, 'GET', 'settings')
    configuration = {
        'systems': [{'id': 'terminal', 'label': 'Verification host', 'endpoint': {
            'host': host, 'port': 23, 'security': 'plaintext',
        }}],
        'sessions': [
            {'id': protocol, 'label': protocol, 'system': 'terminal', 'kind': protocol,
             'display_options': {'protocol': protocol, 'host_profile': 'ibm_i'}}
            for protocol in ('tn3270', 'vt')
        ],
    }
    request(origin, 'PUT', 'settings', {'version': settings['version'], 'configuration': configuration})


def initial_prompt(snapshot, protocol):
    if snapshot.get('state') == 'failed':
        raise AssertionError('native connection failed')
    view = snapshot.get('view')
    if snapshot.get('protocol') != protocol or not view:
        return False
    if (view['rows'], view['cols']) != (24, 80) or view['cursor'] is None:
        return False
    cells = view['cells']
    assert len(cells) == view['rows'] * view['cols']
    lines = [''.join(cell[0] or ' ' for cell in cells[start:start+80])
             for start in range(0, len(cells), 80)]
    if protocol == 'tn3270':
        masked = [cell for cell in cells if cell[4] & HIDDEN]
        return (not view['locked'] and label_has_field(lines, cells, 'USER', False)
                and label_has_field(lines, cells, 'PASSWORD', True) and bool(masked)
                and all(cell[0] is None for cell in masked))
    row = view['cursor'] // 80
    if row + 1 >= len(lines):
        return False
    user, user_separator, user_value = lines[row].upper().partition(':')
    password, password_separator, password_value = lines[row + 1].upper().partition(':')
    return (bool(user_separator and password_separator)
            and user.strip() == 'YOUR USER NAME' and not user_value.strip()
            and password.strip().startswith('PASSWORD') and not password_value.strip())


def label_has_field(lines, cells, label, hidden):
    for row, line in enumerate(lines):
        field_row = cells[row * 80:(row + 1) * 80]
        for match in re.finditer(r'\b' + re.escape(label) + r'\b', line,
                                 flags=re.ASCII | re.IGNORECASE):
            delimiter = next((col for col in range(match.end(), 79)
                              if field_row[col][4] & FIELD and not field_row[col + 1][4] & (PROTECTED | FIELD)),
                             None)
            if delimiter is None:
                continue
            gutter = line[match.end():delimiter].split(':', 1)[-1]
            if not gutter.strip(' .') and bool(field_row[delimiter + 1][4] & HIDDEN) == hidden:
                return True
    return False


def self_check():
    cells = [[None, 1, None, None, 0] for _ in range(24 * 80)]
    for row, label in enumerate(('USER :', 'PASSWORD :')):
        for column, character in enumerate(label):
            cells[row * 80 + column][0] = character
    snapshot = {'state': 'open', 'protocol': 'tn3270',
                'view': {'rows': 24, 'cols': 80, 'cursor': 15, 'locked': False, 'cells': cells}}
    cells[160][4] = FIELD
    cells[161][4] = HIDDEN
    assert not initial_prompt(snapshot, 'tn3270'), 'an unrelated hidden field passed'
    cells[14][4] = cells[94][4] = FIELD
    assert not initial_prompt(snapshot, 'tn3270'), 'visible password field passed'
    cells[95][4] = HIDDEN
    assert initial_prompt(snapshot, 'tn3270'), 'matching fields did not pass'
    cells[14][4] = 0
    cells[6][4] = FIELD
    for column, character in enumerate('ß User'):
        cells[column][0] = character
    assert initial_prompt(snapshot, 'tn3270'), 'case conversion shifted physical columns'
    print(json.dumps({'anonymous_prompt_classifier': True, 'network_used': False}))


def verify_prompt(origin, protocol):
    result = request(origin, 'POST', 'terminals', {'session': protocol})
    path = 'terminals/' + result['handle']
    try:
        deadline = time.monotonic() + LIMIT
        while time.monotonic() < deadline:
            if initial_prompt(request(origin, 'GET', path), protocol):
                break
            time.sleep(0.08)
        else:
            raise AssertionError('anonymous initial display was not recognized')
    finally:
        assert request(origin, 'DELETE', path)['state'] == 'closed'


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument('--binary', type=Path)
    mode.add_argument('--self-check', action='store_true')
    args = parser.parse_args()
    if args.self_check:
        self_check()
        return
    host = os.environ.get('PUB400_HOST')
    if not host:
        parser.error('PUB400_HOST is required')
    with tempfile.TemporaryDirectory(prefix='ts5250-saved-live-') as temp:
        with server(args.binary.resolve(), Path(temp)) as origin:
            install(origin, host)
            for protocol in ('tn3270', 'vt'):
                for attempt in (1, 2):
                    verify_prompt(origin, protocol)
                    print(json.dumps({'os': sys.platform, 'protocol': protocol, 'attempt': attempt,
                                      'initial_screen': True, 'application_input': False,
                                      'configured_security': 'plaintext', 'local_close': True,
                                      'node_tools_removed_from_path': True}), flush=True)


if __name__ == '__main__':
    main()
