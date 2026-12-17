#!/usr/bin/env python3
"""Exercise the installed standalone HTTP entry with a fresh synthetic account."""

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
import urllib.error
import urllib.request

ROOT = Path(__file__).resolve().parents[1]
PASSWORD = 'synthetic-native-authority'
LIMIT = 10


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *args, **kwargs):
        return None


HTTP = urllib.request.build_opener(urllib.request.ProxyHandler({}), NoRedirect())
LISTEN = re.compile(rb'listen (http://127\.0\.0\.1:([0-9]{1,5})/)\r?\n')


def drain(pipe, retain):
    result = bytearray()

    def read():
        for chunk in iter(lambda: pipe.read(4096), b''):
            available = max(0, retain + 1 - len(result))
            result.extend(chunk[:available])

    thread = threading.Thread(target=read, daemon=True)
    thread.start()
    return thread, result


def stop(process):
    if process.poll() is None:
        process.terminate()
        try:
            process.wait(timeout=LIMIT)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait(timeout=LIMIT)


@contextmanager
def server(binary, state, environment):
    with subprocess.Popen(
        [str(binary), '--web-root', str(ROOT / 'ui/dist'), '--state-dir', str(state), '--accounts'],
        stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
        env=environment,
    ) as process:
        started = queue.Queue()

        def receipt():
            ready = False
            continuation = False
            for line in iter(lambda: process.stderr.readline(256), b''):
                match = None if ready or continuation else LISTEN.fullmatch(line)
                if match and 1 <= int(match[2]) <= 65535:
                    started.put(match[1].decode('ascii'))
                    ready = True
                continuation = not line.endswith(b'\n')
            if not ready:
                started.put(None)

        reader = threading.Thread(target=receipt, daemon=True)
        reader.start()
        stdout, seen = drain(process.stdout, 0)
        try:
            origin = started.get(timeout=LIMIT)
            assert origin is not None and process.poll() is None, 'standalone account startup failed'
            yield origin
        finally:
            stop(process)
            reader.join(timeout=LIMIT)
            stdout.join(timeout=LIMIT)
            assert not reader.is_alive() and not stdout.is_alive()
            assert not seen, 'unexpected stdout from the standalone server'


def initialize(binary, state, environment):
    with subprocess.Popen(
        [str(binary), 'account-init', '--state-dir', str(state), '--user', 'fixture-admin'],
        stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=environment,
    ) as process:
        stdout, unexpected = drain(process.stdout, 0)
        stderr, message = drain(process.stderr, 1024)
        try:
            process.stdin.write((PASSWORD + '\n').encode('ascii'))
            process.stdin.close()
            assert process.wait(timeout=LIMIT) == 0
        finally:
            stop(process)
            stdout.join(timeout=LIMIT)
            stderr.join(timeout=LIMIT)
        assert not stdout.is_alive() and not stderr.is_alive()
        assert not unexpected and len(message) <= 1024 and PASSWORD.encode('ascii') not in message


def call(origin, method, route, status, body=None, cookie=None, bearer=None):
    headers = {}
    if bearer is not None:
        headers['Authorization'] = 'Bearer ' + bearer
    else:
        headers['Origin'] = origin.rstrip('/')
    if cookie:
        headers['Cookie'] = cookie
    payload = None
    if body is not None:
        headers['Content-Type'] = 'application/json'
        payload = json.dumps(body).encode('utf-8')
    request = urllib.request.Request(origin + 'api/' + route, data=payload, headers=headers, method=method)
    try:
        reply = HTTP.open(request, timeout=LIMIT)
    except urllib.error.HTTPError as response:
        reply = response
    with reply:
        assert reply.code == status, (method, route, reply.code)
        assert reply.headers['Cache-Control'] == 'no-store'
        assert reply.headers.get('Access-Control-Allow-Origin') is None
        view = json.load(reply) if status != 204 else None
        return view, reply.headers.get('Set-Cookie', '').split(';')[0]


def check(binary, scratch):
    environment = {key: value for key, value in os.environ.items()
                   if not any(marker in key.upper() for marker in ('AS400', 'PUB400', 'SECRET', 'TS5250_STATE_KEY'))}
    environment['PATH'] = str(Path(environment['SYSTEMROOT']) / 'System32') if sys.platform == 'win32' else str(scratch)
    assert all(shutil.which(name, path=environment['PATH']) is None for name in ('node', 'npm', 'npx'))
    state = scratch / 'state'
    initialize(binary, state, environment)
    with server(binary, state, environment) as origin:
        identity, _ = call(origin, 'GET', 'access', 200)
        assert identity == {'mode': 'accounts', 'user': None}
        call(origin, 'GET', 'settings', 401)
        _, cookie = call(origin, 'POST', 'access/sessions', 201, {'id': 'fixture-admin', 'password': PASSWORD})
        previous, _ = call(origin, 'GET', 'settings', 200, cookie=cookie)
        configuration = {'systems': [{'id': 'sample', 'label': 'Sample', 'endpoint': {
            'host': '127.0.0.1', 'port': 23, 'security': 'plaintext',
        }}], 'sessions': []}
        saved, _ = call(origin, 'PUT', 'settings', 200,
                        {'version': previous['version'], 'configuration': configuration}, cookie=cookie)
        issued, _ = call(origin, 'POST', 'accounts/fixture-admin/bearer', 200, cookie=cookie)
        bearer = issued['bearer']
        assert len(bearer) == 64
        call(origin, 'DELETE', 'access/sessions/current', 204, cookie=cookie)
        call(origin, 'GET', 'settings', 401, cookie=cookie)
        assert call(origin, 'GET', 'settings', 200, bearer=bearer)[0]['version'] == saved['version']
    with server(binary, state, environment) as origin:
        reopened, _ = call(origin, 'GET', 'settings', 200, bearer=bearer)
        assert reopened['configuration'] == configuration and reopened['version'] != saved['version']
        call(origin, 'PUT', 'settings', 409, {'version': saved['version'], 'configuration': configuration}, bearer=bearer)
        call(origin, 'DELETE', 'accounts/fixture-admin/bearer', 204, bearer=bearer)
        call(origin, 'GET', 'settings', 401, bearer=bearer)
    persisted = (state / 'accounts.json').read_bytes()
    assert PASSWORD.encode('ascii') not in persisted and bearer.encode('ascii') not in persisted
    return {'accounts': True, 'cookie_revocation': True, 'bearer_restart_and_revocation': True,
            'settings_restart_and_conflict': True, 'node_tools_removed_from_path': True}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', default=ROOT / 'target/debug/ts5250-server', type=Path)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix='ts5250-authority-smoke-') as scratch:
        print(json.dumps(check(args.binary.resolve(), Path(scratch))), flush=True)


if __name__ == '__main__':
    main()
