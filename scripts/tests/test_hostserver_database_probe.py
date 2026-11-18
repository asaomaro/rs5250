#!/usr/bin/env python3
"""Run the compiled SQL probe twice against owned loopback peers."""

from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import socket
import struct
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from hostserver_program.process import execute


def u16(value):
    return struct.pack(">H", value)


def u32(value):
    return struct.pack(">I", value)


def i32(value):
    return struct.pack(">i", value)


def signed(value):
    return struct.pack(">h", value)


def frame(server, function, correlation, template, parameters=()):
    raw = bytearray(20)
    raw[6:8] = u16(server)
    raw[12:16] = u32(correlation)
    raw[16:20] = u16(len(template)) + u16(function)
    raw.extend(template)
    for codepoint, data in parameters:
        raw.extend(u32(len(data) + 6) + u16(codepoint) + data)
    raw[:4] = u32(len(raw))
    return raw


def reply(correlation, error_class=0, return_code=0, parameters=()):
    template = bytearray(20)
    template[:2] = u16(0x4000)
    template[14:20] = u16(error_class) + i32(return_code)
    return frame(0xE004, 0x2800, correlation, template, parameters)


def exact(peer, length):
    data = bytearray()
    while len(data) < length:
        chunk = peer.recv(length - len(data))
        assert chunk, "peer closed before the declared frame"
        data.extend(chunk)
    return bytes(data)


def request(peer, function=None, correlation=None):
    header = exact(peer, 20)
    length = int.from_bytes(header[:4], "big")
    found = int.from_bytes(header[18:20], "big")
    actual_correlation = int.from_bytes(header[12:16], "big")
    assert 20 <= length <= 16_384
    if function is not None:
        assert found == function, (hex(found), hex(function), actual_correlation)
    if correlation is not None:
        assert actual_correlation == correlation
    return found, actual_correlation, header + exact(peer, length - 20)


def parameters(raw):
    offset = 20 + int.from_bytes(raw[16:18], "big")
    while offset < len(raw):
        length = int.from_bytes(raw[offset:offset + 4], "big")
        assert length >= 6 and offset + length <= len(raw)
        yield int.from_bytes(raw[offset + 4:offset + 6], "big"), raw[offset + 6:offset + length]
        offset += length


def attributes():
    raw = bytearray(118)
    raw[2:4] = u16(5)
    raw[6:8] = u16(2)
    raw[16:18] = u16(1)
    raw[21:23] = u16(37)
    raw[52:62] = "V7R5M00005".encode("cp037")
    return raw


def descriptors(fields):
    raw = bytearray(16 + 64 * len(fields))
    raw[4:8] = i32(len(fields))
    raw[12:16] = i32(sum(field[1] for field in fields))
    for index, (kind, width, scale, precision, ccsid) in enumerate(fields):
        offset = 16 + index * 64
        raw[offset + 2:offset + 14] = (
            u16(kind) + i32(width) + signed(scale) + signed(precision) + u16(ccsid)
        )
        raw[offset + 14] = 0xF0
    return raw


def data(indicators, row):
    header = i32(1) + i32(1) + u16(len(indicators)) + u16(2) + bytes(4) + i32(len(row))
    return header + b"".join(signed(value) for value in indicators) + row


def sqlca():
    raw = bytearray(136)
    raw[131:136] = bytes([0xF0]) * 5
    return raw


def accept(listener):
    peer, _ = listener.accept()
    peer.settimeout(6)
    return peer


def signon(listener):
    with accept(listener) as peer:
        request(peer, 0x7003, 0)
        peer.sendall(frame(
            0xE009, 0xF003, 0, bytes(4),
            [(0x1101, u32(0x70501)), (0x1102, u16(18)), (0x1119, bytes([2])),
             (0x1103, bytes(range(1, 9)))],
        ))
        request(peer, 0x7006, 0)
        assert peer.recv(1) == b""


def database_bootstrap(peer):
    request(peer, 0x7001, 0)
    peer.sendall(frame(0xE004, 0xF001, 0, bytes(4) + bytes([1]) * 8))
    request(peer, 0x7002, 0)
    peer.sendall(frame(0xE004, 0xF002, 0, bytes(4)))
    for function, correlation in ((0x1F80, 1), (0x1F81, 2)):
        request(peer, function, correlation)
        peer.sendall(reply(correlation, parameters=[(0x3804, attributes())]))


def read_only(peer, wrong_scalar):
    database_bootstrap(peer)
    next_correlation = 3

    def take(function=None):
        nonlocal next_correlation
        result = request(peer, function, next_correlation)
        next_correlation += 1
        return result

    def acknowledge(function, reply_parameters=()):
        _, correlation, raw = take(function)
        peer.sendall(reply(correlation, parameters=reply_parameters))
        return raw

    integer = (497, 4, 0, 0, 0)
    marker = descriptors([integer])
    scalar = descriptors([integer, (485, 3, 2, 5, 0), (449, 10, 0, 0, 37)])
    acknowledge(0x1D00)
    raw = acknowledge(0x1803, [(0x380D, marker), (0x380C, marker)])
    assert dict(parameters(raw))[0x3807].endswith(b"VALUES CAST(? AS INTEGER)")

    for expected in (i32(-(2 ** 31)), i32(42)):
        function, correlation, raw = take()
        if function == 0x1E00:
            peer.sendall(reply(correlation))
            function, correlation, raw = take()
        assert function == 0x1804
        assert dict(parameters(raw))[0x381F][-4:] == expected
        peer.sendall(reply(correlation, parameters=[(0x3807, sqlca()), (0x380C, marker)]))
        _, correlation, _ = take(0x180B)
        peer.sendall(reply(correlation, 2, 701, [(0x380E, data([0], expected))]))
        acknowledge(0x180A)

    cleanup = []
    for _ in range(4):
        function, correlation, _ = take()
        if function == 0x1D00:
            peer.sendall(reply(correlation))
            break
        assert function in (0x1E01, 0x1D02, 0x1F01)
        cleanup.append(function)
        peer.sendall(reply(correlation))
    else:
        raise AssertionError("the second statement was not prepared")
    assert {0x1E01, 0x1D02} <= set(cleanup)

    raw = acknowledge(0x1803, [(0x380D, b""), (0x380C, scalar)])
    assert dict(parameters(raw))[0x3807].endswith(
        b"VALUES (CAST(NULL AS INTEGER), CAST(-1.25 AS DECIMAL(5,2)), CAST('Q' AS VARCHAR(8)))"
    )
    raw = acknowledge(0x1804, [(0x3807, sqlca()), (0x380C, scalar)])
    assert 0x381F not in dict(parameters(raw))
    _, correlation, _ = take(0x180B)
    text = "R" if wrong_scalar else "Q"
    row = bytes(4) + bytes([0, 0x12, 0x5D]) + u16(1) + text.encode("cp037") + bytes(7)
    peer.sendall(reply(correlation, 2, 701, [(0x380E, data([-1, 0, 0], row))]))
    if wrong_scalar:
        assert peer.recv(1) == b""
        return

    acknowledge(0x180A)
    cleanup = []
    for _ in range(3):
        function, correlation, raw = request(peer)
        if function == 0x1FFF:
            assert correlation == 0 and len(raw) == 40
            break
        assert function in (0x1D02, 0x1F01)
        assert correlation == next_correlation
        next_correlation += 1
        cleanup.append(function)
        peer.sendall(reply(correlation))
    else:
        raise AssertionError("the probe did not send EndJob")
    assert 0x1D02 in cleanup
    assert peer.recv(1) == b""


def serve(sign_listener, db_listener, wrong_scalar):
    signon(sign_listener)
    with accept(db_listener) as peer:
        read_only(peer, wrong_scalar)


def run_case(binary, wrong_scalar):
    with socket.socket() as sign, socket.socket() as database, ThreadPoolExecutor(max_workers=1) as scheduler:
        for listener in (sign, database):
            listener.bind(("127.0.0.1", 0))
            listener.listen(1)
            listener.settimeout(8)
        fixture = scheduler.submit(serve, sign, database, wrong_scalar)
        payload = {
            "version": 1, "scenario": "read_only", "operation_timeout_ms": 4000,
            "user": [85], "password": [65],
            "config": {
                "host": list(b"127.0.0.1"), "security": "plaintext", "ca": [], "timeout_ms": 2000,
                "ports": {"signon": sign.getsockname()[1], "database": database.getsockname()[1]},
            },
        }
        result = execute([str(binary)], bytearray(json.dumps(payload).encode()), 20_000)
        fixture.result(timeout=12)
    assert result["reason"] is None and result["child_stopped"] and not result["stderr"]
    expected_failure = {"error": "fixture_mismatch", "phase": "database_exchange"}
    assert result["exit_code"] == int(wrong_scalar)
    document = json.loads(result["stdout"])
    assert document == {
        "version": 1, "scenario": "read_only", "ok": not wrong_scalar,
        "failure": expected_failure if wrong_scalar else None,
        "sql_operations": 2 if wrong_scalar else 3,
    }


def main():
    if len(sys.argv) != 2:
        raise SystemExit("usage: test_hostserver_database_probe.py BINARY")
    binary = Path(sys.argv[1]).resolve(strict=True)
    run_case(binary, False)
    run_case(binary, True)
    print(json.dumps({"read_only_cases": 2, "passed": 2, "nodefree_child": True}))


if __name__ == "__main__":
    main()
