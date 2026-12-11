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


def send_eor_frame(connection, body):
    escaped = bytearray()
    for byte in body:
        escaped.append(byte)
        if byte == 0xff:
            escaped.append(0xff)
    escaped.extend(b'\xff\xef')
    connection.sendall(escaped)


def send_printer_record(connection, opcode, flags, body):
    length = len(body) + 10
    header = bytes([
        (length >> 8) & 0xff,
        length & 0xff,
        0x12,
        0xa0,
        0x90 if opcode == 0 else 0x00,
        0x00,
        0x04,
        flags,
        0x00,
        opcode,
    ])
    send_eor_frame(connection, header + body)


def read_eor_frame(connection):
    frame = bytearray()
    while True:
        chunk = connection.recv(1)
        if not chunk:
            raise AssertionError('unexpected EOF before IAC EOR')
        byte = chunk[0]
        if byte == 0xff:
            nxt = connection.recv(1)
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


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--server', type=Path, required=True)
    parser.add_argument('--bun', type=Path, required=True)
    args = parser.parse_args()
    authority = module('authority_fixture', 'native-authority-smoke.py')
    wire = module('terminal_fixture', 'terminal-webview-smoke.py')
    environment = {key: os.environ[key] for key in ('HOME', 'LANG', 'LC_ALL') if key in os.environ}
    environment['PATH'] = '/no-node-runtime'
    results = queue.Queue()
    with (
        tempfile.TemporaryDirectory(prefix='rs5250-vue-client-') as temporary,
        socket.socket() as listener_5250,
        socket.socket() as listener_3270,
        socket.socket() as listener_vt,
        socket.socket() as listener_printer,
        socket.socket() as listener_printer_hpt,
    ):
        state = Path(temporary) / 'state'
        authority.initialize(args.server.resolve(), state, environment)
        for sock in (listener_5250, listener_3270, listener_vt, listener_printer, listener_printer_hpt):
            sock.bind(('127.0.0.1', 0))
            sock.listen(1)
            sock.settimeout(25)

        def peer_5250():
            try:
                for round_idx in range(2):
                    with listener_5250.accept()[0] as connection:
                        connection.settimeout(20)
                        connection.sendall(bytes.fromhex('fffd00fffb00'))
                        assert wire.read_exact(connection, 6) == bytes.fromhex('fffb00fffd00')
                        wire.host_write(connection, bytes.fromhex('0440041100081101021d40002000041101081d400027000413010304420000'))
                        if round_idx == 0:
                            reply = wire.host_read(connection)
                            assert reply[:3] == bytes([1, 3, 0xf1])
                            assert bytes.fromhex('c1c2') in reply and bytes.fromhex('e7e8') in reply
                        assert connection.recv(1) == b'', 'native Vue 5250 disconnect did not retire its socket'
                results.put(('5250', True))
            except BaseException as error:
                results.put(('5250', error))

        def peer_3270():
            try:
                with listener_3270.accept()[0] as connection:
                    connection.settimeout(20)
                    connection.sendall(bytes([255, 253, 25, 255, 251, 25, 255, 253, 0, 255, 251, 0]))
                    assert wire.read_exact(connection, 12) == bytes([255, 251, 25, 255, 253, 25, 255, 251, 0, 255, 253, 0])
                    send_eor_frame(connection, bytes([
                        0x7e, 0xc2, 0x1d, 0xe0, 0x28, 0x42, 0xf6, 0xc1, 0x11, 0x40, 0x4a, 0x1d, 0xc0, 0x13,
                        0x11, 0x40, 0x50, 0x1d, 0xcc, 0xe2, 0xc5, 0xc3, 0xd9, 0xc5, 0xe3, 0x11, 0x40, 0x5e,
                        0x1d, 0xe0,
                    ]))
                    reply = read_eor_frame(connection)
                    assert reply[0] == 0x7d, f'unexpected 3270 AID {reply[0]:#x}'
                    assert bytes([0x11, 0x40, 0x4b, 0xc2]) in reply, 'missing 3270 visible field edit B'
                    assert bytes([0x11, 0x40, 0xd1, 0xc4]) in reply, 'missing 3270 hidden field edit D'
                    assert connection.recv(1) == b'', 'native Vue 3270 disconnect did not retire its socket'
                results.put(('3270', True))
            except BaseException as error:
                results.put(('3270', error))

        def peer_vt():
            try:
                with listener_vt.accept()[0] as connection:
                    connection.settimeout(20)
                    connection.sendall('\x1b[31;48;2;1;2;3mX\x1b[0m界\x1b[8mZ\x1b[0m\r\nB'.encode('utf-8'))
                    received = bytearray()
                    while b'hi' not in received:
                        chunk = connection.recv(64)
                        assert chunk, 'VT peer closed before receiving input'
                        received.extend(chunk)
                    connection.sendall(b'OK')
                    assert connection.recv(1) == b'', 'native Vue VT disconnect did not retire its socket'
                results.put(('vt', True))
            except BaseException as error:
                results.put(('vt', error))

        def peer_printer():
            try:
                with listener_printer.accept()[0] as connection:
                    connection.settimeout(20)
                    connection.sendall(bytes([255, 253, 0, 255, 251, 0]))
                    assert wire.read_exact(connection, 6) == bytes([255, 251, 0, 255, 253, 0])
                    status = bytearray([0x40] * 62)
                    status[6:10] = bytes([0xc9, 0xf9, 0xf0, 0xf2])
                    send_printer_record(connection, 0, 0, bytes(status))
                    send_printer_record(connection, 1, 0, bytes([0x4c, 0x0e, 0x45, 0x41, 0x0f, 0x0c, 0xc2]))
                    data_ack = read_eor_frame(connection)
                    assert len(data_ack) >= 10, 'printer data ack too short'
                    send_printer_record(connection, 1, 8, b'')
                    eoj_ack = read_eor_frame(connection)
                    assert len(eoj_ack) >= 10, 'printer EOJ ack too short'
                    assert connection.recv(1) == b'', 'native Vue printer logout did not retire its socket'
                results.put(('printer', True))
            except BaseException as error:
                results.put(('printer', error))

        def peer_printer_hpt():
            try:
                with listener_printer_hpt.accept()[0] as connection:
                    connection.settimeout(20)
                    connection.sendall(bytes([255, 253, 0, 255, 251, 0]))
                    assert wire.read_exact(connection, 6) == bytes([255, 251, 0, 255, 253, 0])
                    status = bytearray([0x40] * 62)
                    status[6:10] = bytes([0xc9, 0xf9, 0xf0, 0xf2])
                    send_printer_record(connection, 0, 0, bytes(status))
                    expected_ack = bytes.fromhex('000a12a0010204000001')
                    send_printer_record(connection, 1, 0, bytes([0x1b, 0x25, 0xff, 0x00, 0xfe, 0x3c, 0x42, 0x3e]))
                    data_ack = read_eor_frame(connection)
                    assert data_ack == expected_ack, f'unexpected HPT printer data ack: {data_ack.hex()}'
                    send_printer_record(connection, 1, 8, b'')
                    eoj_ack = read_eor_frame(connection)
                    assert eoj_ack == expected_ack, f'unexpected HPT printer EOJ ack: {eoj_ack.hex()}'
                    assert connection.recv(1) == b'', 'native Vue HPT printer logout did not retire its socket'
                results.put(('printer_hpt', True))
            except BaseException as error:
                results.put(('printer_hpt', error))

        threads = [
            threading.Thread(target=fn, daemon=True)
            for fn in (peer_5250, peer_3270, peer_vt, peer_printer, peer_printer_hpt)
        ]
        for thread in threads:
            thread.start()
        with authority.server(args.server.resolve(), state, environment) as origin:
            payload = {
                'origin': origin,
                'password': authority.PASSWORD,
                'port': listener_5250.getsockname()[1],
                'port3270': listener_3270.getsockname()[1],
                'portVt': listener_vt.getsockname()[1],
                'portPrinter': listener_printer.getsockname()[1],
                'portPrinterHpt': listener_printer_hpt.getsockname()[1],
            }
            completed = subprocess.run(
                [str(args.bun.resolve()), str(ROOT / 'ui/test/native-session-live.ts')],
                input=json.dumps(payload),
                text=True, capture_output=True, env=environment, timeout=35,
            )
            if completed.returncode:
                raise RuntimeError(completed.stderr)
            evidence = json.loads(completed.stdout)
            assert all(evidence.values())
            for _ in range(5):
                name, outcome = results.get(timeout=20)
                if isinstance(outcome, BaseException):
                    raise RuntimeError(f'peer {name} failed: {outcome}') from outcome
            for thread in threads:
                thread.join(timeout=1)
                assert not thread.is_alive()
            print(json.dumps(evidence))


if __name__ == '__main__':
    main()
