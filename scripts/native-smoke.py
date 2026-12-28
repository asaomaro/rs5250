#!/usr/bin/env python3
"""LinuxでRust単独サーバーとnative Tauriを、Nodeを呼べないPATHで検証する。"""
import argparse
from html.parser import HTMLParser
import http.client
import json
import os
from pathlib import Path
import queue
import socket
import subprocess
import tempfile
import threading
import time
from urllib.parse import urlsplit

ROOT = Path(__file__).resolve().parents[1]


class Process:
    """pipeを常時排出し、固定イベントだけを試験側へ渡す。生ログは表示しない。"""
    def __init__(self, binary, arguments):
        allowed = ('HOME', 'USER', 'LOGNAME', 'LANG', 'LC_ALL', 'DISPLAY',
                   'WAYLAND_DISPLAY', 'XDG_RUNTIME_DIR', 'XDG_SESSION_TYPE',
                   'DBUS_SESSION_BUS_ADDRESS', 'XAUTHORITY', 'GDK_BACKEND')
        environment = {key: os.environ[key] for key in allowed if key in os.environ}
        environment['PATH'] = '/no-node-runtime'
        self.process = subprocess.Popen([str(binary), *map(str, arguments)],
                                        env=environment, stdout=subprocess.PIPE,
                                        stderr=subprocess.PIPE, text=True)
        self.events = queue.Queue()
        self.records = []
        self.readers = [threading.Thread(target=self._read, args=(pipe,), daemon=True)
                        for pipe in (self.process.stdout, self.process.stderr)]
        for reader in self.readers:
            reader.start()

    def _read(self, pipe):
        """URLと既知probeだけを蓄積し、ログ量で試験が無制限にメモリを使わない。"""
        for line in iter(lambda: pipe.readline(8192), ''):
            record = None
            if line.startswith('listen http://127.0.0.1:'):
                record = {'event': 'server-ready', 'url': line.split(' ', 1)[1].strip()}
            elif line.startswith('{') and len(line) < 1024:
                try:
                    candidate = json.loads(line)
                    if isinstance(candidate, dict) and isinstance(candidate.get('event'), str):
                        event = candidate['event']
                        if event in {'window-ready', 'status-visible', 'webview-timeout'}:
                            record = {'event': event}
                        elif event == 'vue-ready':
                            record = {'event': event, **{key: candidate.get(key) is True
                                      for key in ('vue', 'health')}}
                        elif event == 'server-ready' and isinstance(candidate.get('url'), str):
                            endpoint(candidate['url'])
                            record = {'event': event, 'url': candidate['url']}
                except (ValueError, AttributeError):
                    pass
            if record is not None and len(self.records) < 64:
                self.records.append(record)
                self.events.put(record)
        self.events.put({'event': 'pipe-closed'})

    def event(self, expected, timeout=30):
        """1本のreaderを使い、timeout後に競合するreadlineを残さない。"""
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            record = self.events.get(timeout=max(.01, deadline - time.monotonic()))
            if record['event'] == expected:
                return record
            if record['event'] == 'webview-timeout':
                raise AssertionError('初期画面とAPIの描画が完了しませんでした')
        raise AssertionError('起動イベントの待機期限を超えました')

    def finish(self, terminate=True):
        """通常終了を検査し、読込threadを回収して最終ready記録も確定する。"""
        if terminate and self.process.poll() is None:
            self.process.terminate()
        assert self.process.wait(timeout=8) == 0, '正常終了しませんでした'
        for reader in self.readers:
            reader.join(timeout=2)
            assert not reader.is_alive(), '出力pipeが残っています'
        for record in self.records:
            if record['event'] == 'server-ready':
                assert_closed(record['url'])

    def close(self):
        """失敗時にもテストが起動したプロセスを回収する。"""
        if self.process.poll() is None:
            self.process.terminate()
            try:
                self.process.wait(timeout=5)
            except subprocess.TimeoutExpired:
                self.process.kill()
                self.process.wait(timeout=5)
        for reader in self.readers:
            reader.join(timeout=2)
        self.process.stdout.close()
        self.process.stderr.close()


def endpoint(url):
    parsed = urlsplit(url)
    assert parsed.scheme == 'http' and parsed.hostname == '127.0.0.1' and parsed.port
    assert not parsed.username and not parsed.password
    return parsed.hostname, parsed.port


def assert_closed(url):
    """終了ログに頼らず、所有listenerに実際に再接続できないことを確認する。"""
    with socket.socket() as connection:
        connection.settimeout(.3)
        assert connection.connect_ex(endpoint(url)) != 0, 'HTTP待受けが残っています'


def request(url, path, method='GET', *, same_origin=False):
    """pathを正規化せず実HTTPへ渡す。応答bodyは合成／空設定だけを扱う。"""
    connection = http.client.HTTPConnection(*endpoint(url), timeout=3)
    try:
        headers = {'Origin': url.rstrip('/')} if same_origin else {}
        connection.request(method, path, headers=headers)
        response = connection.getresponse()
        return response.status, dict(response.getheaders()), response.read()
    finally:
        connection.close()


class AssetReferences(HTMLParser):
    """HTMLが参照する実際のscriptとstylesheetも取り出す。"""
    def __init__(self):
        super().__init__()
        self.paths = []

    def handle_starttag(self, tag, attrs):
        attributes = dict(attrs)
        if tag == 'script' and attributes.get('src'):
            self.paths.append(attributes['src'])
        if tag == 'link' and attributes.get('rel') == 'stylesheet':
            self.paths.append(attributes['href'])


def verify_http(url):
    """新しいhealthと同梱資産、未知APIの境界を同じinstanceで検証する。"""
    status, headers, body = request(url, '/healthz')
    assert status == 200 and json.loads(body) == {'status': 'ok'}
    assert headers['content-type'] == 'application/json'
    status, headers, html = request(url, '/')
    assert status == 200 and b'id="app"' in html
    assert headers['cache-control'] == 'no-cache'
    parser = AssetReferences()
    parser.feed(html.decode('utf-8'))
    assert parser.paths, '参照資産がありません'
    for path in parser.paths:
        assert path.startswith('/assets/')
        status, headers, body = request(url, path)
        assert status == 200 and body and 'text/html' not in headers['content-type']
    status, headers, body = request(url, '/api/version')
    assert status == 200 and json.loads(body)['name'] == 'rs5250-server'
    assert headers['content-type'] == 'application/json'
    for method, path, expected in [
        ('GET', '/api/unknown', 404), ('POST', '/api/systems', 404),
        ('GET', '/api/me', 404), ('GET', '/api/systems', 404),
        ('GET', '/api/sessions-config', 404),
        ('GET', '/ws', 501), ('GET', '/assets/missing.js', 404),
        ('GET', '/assets/%2e%2e/.env', 400),
    ]:
        status, headers, body = request(url, path, method, same_origin=method == 'POST')
        assert status == expected and 'error' in json.loads(body)
        assert headers['content-type'] == 'application/json'
    status, _, body = request(url, '/api/systems', 'POST')
    assert status == 403 and json.loads(body)['code'] == 'FORBIDDEN'


def standalone(web_root, state_root):
    child = Process(ROOT / 'target/debug/rs5250-server',
                    ['--web-root', web_root, '--state-dir', state_root])
    try:
        ready = child.event('server-ready')
        assert (state_root / 'settings.lock').is_file(), '保存先を開いていません'
        verify_http(ready['url'])
        child.finish()
        return {'scenario': 'standalone', 'no_node_path': True, 'http_contracts': True,
                'settings_opened': True}
    finally:
        child.close()


def desktop(web_root, mode, state_root=None):
    arguments = ['--web-root', web_root, '--smoke-test']
    if state_root is not None:
        arguments.extend(['--state-dir', state_root])
    if mode == 'window-close':
        arguments.append('--smoke-close')
    child = Process(ROOT / 'target/debug/rs5250-desktop', arguments)
    try:
        if mode == 'early-exit':
            child.event('window-ready')
            child.finish()
        elif mode == 'missing-assets':
            child.event('status-visible')
            assert child.process.poll() is None
            child.finish()
        else:
            ready = child.event('server-ready')
            if state_root is not None:
                assert (state_root / 'settings.lock').is_file(), '保存先を開いていません'
            if mode != 'window-close':
                verify_http(ready['url'])
            rendered = child.event('vue-ready')
            assert all(rendered.get(key) is True for key in ('vue', 'health'))
            child.finish(terminate=mode != 'window-close')
        return {'scenario': mode, 'native_gui': True, 'no_node_path': True,
                'settings_opened': state_root is not None}
    finally:
        child.close()


def main():
    if not os.sys.platform.startswith('linux'):
        raise SystemExit('このsmokeはLinux用です。他OSの検証は未実施です')
    parser = argparse.ArgumentParser()
    parser.add_argument('--web-root', type=Path, default=ROOT / 'ui/dist')
    parser.add_argument('--server-only', action='store_true')
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix='ts5250-native-smoke-') as directory:
        scratch = Path(directory)
        print(json.dumps(standalone(args.web_root, scratch / 'server-state')), flush=True)
        if not args.server_only:
            assert os.environ.get('DISPLAY') or os.environ.get('WAYLAND_DISPLAY'), 'GUI表示環境が必要です'
            for mode in ('signal-exit', 'window-close'):
                print(json.dumps(desktop(args.web_root, mode, scratch / mode)), flush=True)
            print(json.dumps(desktop(args.web_root, 'early-exit')), flush=True)
            print(json.dumps(desktop(scratch / 'missing', 'missing-assets')), flush=True)


if __name__ == '__main__':
    main()
