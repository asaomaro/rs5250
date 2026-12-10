#!/usr/bin/env python3
"""Reuse the account/server and Telnet fixtures for the owned Vue stores, without a DOM claim."""
import argparse
import importlib.util
import json
import os
from pathlib import Path
import queue
import socket
import subprocess
import tempfile
import threading

ROOT = Path(__file__).resolve().parents[1]


def module(name, file):
    spec = importlib.util.spec_from_file_location(name, ROOT / 'scripts' / file)
    value = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(value)
    return value


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--server', type=Path, required=True)
    parser.add_argument('--bun', type=Path, required=True)
    args = parser.parse_args()
    authority = module('authority_fixture', 'native-authority-smoke.py')
    wire = module('terminal_fixture', 'terminal-webview-smoke.py')
    environment = {key: os.environ[key] for key in ('HOME', 'LANG', 'LC_ALL') if key in os.environ}
    environment['PATH'] = '/no-node-runtime'
    result = queue.Queue()
    with tempfile.TemporaryDirectory(prefix='rs5250-vue-client-') as temporary, socket.socket() as listener:
        state = Path(temporary) / 'state'
        authority.initialize(args.server.resolve(), state, environment)
        listener.bind(('127.0.0.1', 0))
        listener.listen(1)
        listener.settimeout(20)

        def peer():
            try:
                for round in range(2):
                    with listener.accept()[0] as connection:
                        connection.settimeout(20)
                        connection.sendall(bytes.fromhex('fffd00fffb00'))
                        assert wire.read_exact(connection, 6) == bytes.fromhex('fffb00fffd00')
                        wire.host_write(connection, bytes.fromhex('0440041100081101021d40002000041101081d400027000413010304420000'))
                        if round == 0:
                            reply = wire.host_read(connection)
                            assert reply[:3] == bytes([1, 3, 0xf1])
                            assert bytes.fromhex('c1c2') in reply and bytes.fromhex('e7e8') in reply
                        assert connection.recv(1) == b'', 'native Vue disconnect did not retire its socket'
                result.put(True)
            except BaseException as error:
                result.put(error)

        thread = threading.Thread(target=peer, daemon=True)
        thread.start()
        with authority.server(args.server.resolve(), state, environment) as origin:
            completed = subprocess.run([str(args.bun.resolve()), str(ROOT / 'ui/test/native-session-live.ts')],
                input=json.dumps({'origin': origin, 'password': authority.PASSWORD, 'port': listener.getsockname()[1]}),
                text=True, capture_output=True, env=environment, timeout=35)
            if completed.returncode:
                raise RuntimeError(completed.stderr)
            evidence = json.loads(completed.stdout)
            assert all(evidence.values())
            host = result.get(timeout=20)
            if isinstance(host, BaseException):
                raise host
            thread.join(timeout=1)
            assert not thread.is_alive()
            print(json.dumps(evidence))


if __name__ == '__main__':
    main()
