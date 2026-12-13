#!/usr/bin/env python3
"""Run fixed SQL scenarios through the compiled probe and owned loopback peers."""

from concurrent.futures import ThreadPoolExecutor
import importlib.util
import json
from pathlib import Path
import socket
import struct
import sys

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))
LIVE_SPEC = importlib.util.spec_from_file_location("hostserver_database_live", SCRIPTS / "hostserver-database-live.py")
live = importlib.util.module_from_spec(LIVE_SPEC)
LIVE_SPEC.loader.exec_module(live)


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


def attributes(job=b""):
    raw = bytearray(118)
    raw[2:4] = u16(5)
    raw[6:8] = u16(2)
    raw[16:18] = u16(1)
    raw[21:23] = u16(37)
    raw[52:62] = "V7R5M00005".encode("cp037")
    if job:
        assert len(job) == 26
        raw[90:116] = job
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


def sqlca(code=0, count=0, state="00000"):
    raw = bytearray(136)
    raw[12:16] = i32(code)
    raw[104:108] = i32(count)
    raw[131:136] = state.encode("cp037")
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


def authenticate_database(peer):
    request(peer, 0x7001, 0)
    peer.sendall(frame(0xE004, 0xF001, 0, bytes(4) + bytes([1]) * 8))
    request(peer, 0x7002, 0)
    peer.sendall(frame(0xE004, 0xF002, 0, bytes(4)))


def database_bootstrap(peer, lob_threshold=None, autocommit=True, job=b""):
    authenticate_database(peer)
    for function, correlation in ((0x1F80, 1), (0x1F81, 2)):
        _, _, raw = request(peer, function, correlation)
        if function == 0x1F80:
            fields = dict(parameters(raw))
            declared = fields.get(0x3822)
            expected = u32(lob_threshold) if lob_threshold is not None else None
            assert declared == expected
            assert fields[0x3824] == bytes([0xE8 if autocommit else 0xD5])
        peer.sendall(reply(correlation, parameters=[(0x3804, attributes(job))]))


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


class SqlPeer:
    def __init__(self, peer):
        self.peer = peer
        self.correlation = 3

    def take(self, function):
        _, correlation, raw = request(self.peer, function, self.correlation)
        self.correlation += 1
        return correlation, dict(parameters(raw))

    def acknowledge(self, function, reply_parameters=()):
        correlation, fields = self.take(function)
        self.peer.sendall(reply(correlation, parameters=reply_parameters))
        return fields

    def prepare(self, markers, columns, sql):
        self.acknowledge(0x1D00)
        metadata = [(0x380D, markers)]
        if columns is not None:
            metadata.append((0x380C, columns))
        fields = self.acknowledge(0x1803, metadata)
        assert fields[0x3807].endswith(sql)

    def query(self, columns):
        return self.acknowledge(0x1804, [(0x3807, sqlca()), (0x380C, columns)])

    def fetch(self, indicators, raw):
        correlation, _ = self.take(0x180B)
        self.peer.sendall(reply(correlation, 2, 701, [(0x380E, data(indicators, raw))]))

    def read(self, handle, expected, offset, count, column=None, corrupt=False):
        correlation, fields = self.take(0x1816)
        assert fields[0x3818] == i32(handle)
        assert fields[0x3819] == i32(count)
        assert fields[0x381A] == i32(offset)
        assert fields.get(0x3828) == (i32(column) if column is not None else None)
        reply_parameters = [(0x3810, u16(4) + i32(len(expected)))]
        if count:
            piece = expected[offset:offset + count]
            if corrupt:
                piece = bytes([piece[0] ^ 1]) + piece[1:]
            reply_parameters.append((0x380F, bytes(2) + i32(len(piece)) + piece))
        self.peer.sendall(reply(correlation, parameters=reply_parameters))

    def write(self, handle, offset, body, truncate):
        fields = self.acknowledge(0x1817, [(0x380E, b"")])
        assert fields[0x3818] == i32(handle)
        assert fields[0x3819] == i32(len(body))
        assert fields[0x381A] == i32(offset)
        assert fields[0x381D] == u16(0xFFFF) + i32(len(body)) + body
        assert fields[0x3822] == bytes([0xF0 if truncate else 0xF1])

    def free(self, handle):
        fields = self.acknowledge(0x1819)
        assert fields == {0x3818: i32(handle)}

    def close_statement(self, descriptor):
        if descriptor:
            self.acknowledge(0x1E01)
        self.acknowledge(0x1D02)
        self.acknowledge(0x1F01)


def lob(peer, wrong_output):
    database_bootstrap(peer, lob_threshold=1)
    conversation = SqlPeer(peer)
    integer = descriptors([(497, 4, 0, 0, 0)])
    fields = [(961, 4, 0, 0, 65535), (965, 4, 0, 0, 37)]
    columns = descriptors(fields)
    conversation.prepare(b"", columns, b"VALUES (CAST(X'0102FF' AS BLOB(32)), CAST('ABC' AS CLOB(32) CCSID 37))")
    conversation.query(columns)
    blob_handle, clob_handle = -91, 17
    conversation.fetch([0, 0], i32(blob_handle) + i32(clob_handle))
    binary = bytes([1, 2, 255])
    conversation.read(blob_handle, binary, 0, 0, column=1)
    conversation.read(blob_handle, binary, 0, 2, column=1, corrupt=wrong_output)
    if wrong_output:
        assert peer.recv(1) == b""
        return
    conversation.read(blob_handle, binary, 2, 2, column=1)
    text = "ABC".encode("cp037")
    conversation.read(clob_handle, text, 0, 2, column=2)
    conversation.read(clob_handle, text, 2, 2, column=2)
    conversation.free(blob_handle)
    conversation.free(clob_handle)
    conversation.acknowledge(0x180A)
    conversation.close_statement(descriptor=False)

    inputs = (
        (fields[0], b"VALUES CAST(LENGTH(CAST(? AS BLOB(32))) AS INTEGER)", binary, bytes([127])),
        (fields[1], b"VALUES CAST(LENGTH(CAST(? AS CLOB(32) CCSID 37)) AS INTEGER)", text, "X".encode("cp037")),
    )
    for field, sql, body, replacement in inputs:
        handle = -123
        marker = descriptors([field])
        marker[33:37] = i32(handle)
        marker[42:46] = i32(32)
        conversation.prepare(marker, integer, sql)
        conversation.write(handle, 0, body, False)
        conversation.read(handle, body, 0, 0)
        conversation.write(handle, 1, replacement, False)
        updated = body[:1] + replacement + body[2:]
        conversation.read(handle, updated, 0, 0)
        conversation.write(handle, 2, b"", True)
        shortened = updated[:2]
        conversation.read(handle, shortened, 0, 0)
        conversation.read(handle, shortened, 0, 0)
        conversation.read(handle, shortened, 0, 2)
        conversation.acknowledge(0x1E00)
        assert conversation.query(integer)[0x381F][-4:] == i32(handle)
        conversation.fetch([0], i32(2))
        conversation.acknowledge(0x180A)
        conversation.free(handle)
        conversation.close_statement(descriptor=True)

    _, _, raw = request(peer, 0x1FFF, 0)
    assert len(raw) == 40
    assert peer.recv(1) == b""


COUNT_SQL = b"SELECT CAST(COUNT(*) AS INTEGER) FROM QTEMP.TS5250VFY"
DECLARE_SQL = (
    b"DECLARE GLOBAL TEMPORARY TABLE TS5250VFY (ID INTEGER NOT NULL, V INTEGER NOT NULL) ON COMMIT PRESERVE ROWS"
)


def transaction(peer, case):
    database_bootstrap(peer, autocommit=False)
    conversation = SqlPeer(peer)
    integer = descriptors([(497, 4, 0, 0, 0)])
    conversation.prepare(b"", None, DECLARE_SQL)
    correlation, _ = conversation.take(0x1805)
    if case == "uncertain_declare":
        peer.shutdown(socket.SHUT_WR)
        assert peer.recv(1) == b""
        return
    if case == "unclassified_declare":
        # A negative SQLCA with a successful outer template cannot prove creation or rejection.
        peer.sendall(reply(correlation, parameters=[(0x3807, sqlca(-302, state="22002"))]))
        assert peer.recv(1) == b""
        return
    peer.sendall(reply(correlation, parameters=[(0x3807, sqlca())]))
    if case == "declare_cleanup_lost":
        conversation.take(0x1D02)
        peer.shutdown(socket.SHUT_WR)
        assert peer.recv(1) == b""
        return
    conversation.close_statement(descriptor=False)

    def count(rows):
        conversation.prepare(b"", integer, COUNT_SQL)
        conversation.query(integer)
        conversation.fetch([0], i32(rows))
        conversation.acknowledge(0x180A)
        conversation.close_statement(descriptor=False)

    def insert(sql, updated):
        conversation.prepare(b"", None, sql)
        conversation.acknowledge(0x1805, [(0x3807, sqlca(count=updated))])
        conversation.close_statement(descriptor=False)

    def boundary(function):
        fields = conversation.acknowledge(function)
        assert fields[0x380F] == bytes([0])

    count(0)
    insert(b"INSERT INTO QTEMP.TS5250VFY VALUES (1,10)", 1)
    boundary(0x1807)
    count(1)
    insert(b"INSERT INTO QTEMP.TS5250VFY VALUES (2,20)", 1)
    count(2)
    boundary(0x1808)
    remaining = 1 if case == "rolled_back" else 2
    if case == "invalid_rollback_count":
        conversation.prepare(b"", integer, COUNT_SQL)
        conversation.query(integer)
        conversation.fetch([0], i32(0))
        assert peer.recv(1) == b""
        return
    count(remaining)
    insert(b"INSERT INTO QTEMP.TS5250VFY VALUES (3,30)", 1)
    boundary(0x1807)
    settings = conversation.acknowledge(0x1F80)
    assert settings[0x3824] == bytes([0xE8])
    conversation.acknowledge(0x1F81, [(0x3804, attributes())])
    count(remaining + 1)
    if case == "drop_cleanup_lost":
        conversation.prepare(b"", None, b"DROP TABLE QTEMP.TS5250VFY")
        conversation.acknowledge(0x1805, [(0x3807, sqlca(count=0))])
        conversation.take(0x1D02)
        peer.shutdown(socket.SHUT_WR)
        assert peer.recv(1) == b""
        return
    insert(b"DROP TABLE QTEMP.TS5250VFY", 0)
    conversation.acknowledge(0x1D00)
    correlation, fields = conversation.take(0x1803)
    assert fields[0x3807].endswith(COUNT_SQL)
    absence = (0x3807, sqlca(-204, state="42704"))
    conflict = (0x3807, sqlca(-901, state="HY000"))
    diagnostics = {
        "accepted": [absence],
        "rolled_back": [absence],
        "primary_conflict": [conflict, absence],
        "secondary_conflict": [absence, conflict],
    }[case]
    peer.sendall(reply(correlation, 7, -204, diagnostics))
    assert peer.recv(1) == b""


JOB = bytes([0xC1]) * 24 + bytes([0x81, 0x40])


def cancel_target(peer, sign_listener, db_listener, rejected):
    database_bootstrap(peer, job=JOB)
    target = SqlPeer(peer)
    target.prepare(b"", None, b"CALL QSYS2.QCMDEXC('QSYS/DLYJOB DLY(2)')")
    target.acknowledge(0x1805, [(0x3807, sqlca())])
    target.close_statement(descriptor=False)

    target.prepare(b"", None, b"CALL QSYS2.QCMDEXC('QSYS/DLYJOB DLY(15)')")
    signon(sign_listener)
    with accept(db_listener) as control:
        authenticate_database(control)
        target_correlation, _ = target.take(0x1805)
        request(control, 0x1F80, 1)
        control.sendall(reply(1, parameters=[(0x3804, attributes(bytes([0xC2]) * 26))]))
        _, _, raw = request(control, 0x1818, 2)
        assert dict(parameters(raw)) == {0x3826: u16(37) + u16(26) + JOB}
        control.sendall(reply(2, 7, -901) if rejected else reply(2))
        if not rejected:
            assert len(request(control, 0x1FFF, 0)[2]) == 40
        assert control.recv(1) == b""
    peer.sendall(reply(target_correlation, parameters=[(0x3807, sqlca())]))
    assert peer.recv(1) == b""


def workflow_peer(peer, case):
    database_bootstrap(peer)
    conv = SqlPeer(peer)
    integer = (497, 4, 0, 0, 0)
    two_ints = descriptors([integer, integer])

    # 1. DECLARE QTEMP.TS5250WF
    conv.prepare(
        b"",
        None,
        b"DECLARE GLOBAL TEMPORARY TABLE TS5250WF (ID INTEGER NOT NULL, V INTEGER NOT NULL) ON COMMIT PRESERVE ROWS",
    )
    conv.acknowledge(0x1805, [(0x3807, sqlca())])
    conv.close_statement(False)

    # 2. Prepare parameterized INSERT
    conv.prepare(two_ints, None, b"INSERT INTO QTEMP.TS5250WF (ID, V) VALUES (?, ?)")
    # First row: (1, 10)
    func, corr, raw = request(peer, None, conv.correlation)
    conv.correlation += 1
    if func == 0x1E00:
        peer.sendall(reply(corr))
        func, corr, raw = request(peer, 0x1805, conv.correlation)
        conv.correlation += 1
    else:
        assert func == 0x1805
    assert dict(parameters(raw))[0x381F][-8:] == i32(1) + i32(10)
    peer.sendall(reply(corr, parameters=[(0x3807, sqlca(0, 1, "00000"))]))

    # Second row: (2, 20)
    func, corr, raw = request(peer, None, conv.correlation)
    conv.correlation += 1
    if func == 0x1E00:
        peer.sendall(reply(corr))
        func, corr, raw = request(peer, 0x1805, conv.correlation)
        conv.correlation += 1
    else:
        assert func == 0x1805
    assert dict(parameters(raw))[0x381F][-8:] == i32(2) + i32(20)
    if case == "timeout":
        peer.settimeout(3.0)
        try:
            while peer.recv(256):
                pass
        except OSError:
            pass
        return
    if case == "partial_insert_rejected":
        peer.sendall(reply(corr, 7, -803, [(0x3807, sqlca(-803, 0, "23505"))]))
        assert peer.recv(1) == b""
        return
    peer.sendall(reply(corr, parameters=[(0x3807, sqlca(0, 1, "00000"))]))

    # Close prepared INSERT statement
    conv.close_statement(True)

    # 3. DROP TABLE QTEMP.TS5250WF cleanup
    conv.prepare(b"", None, b"DROP TABLE QTEMP.TS5250WF")
    conv.acknowledge(0x1805, [(0x3807, sqlca())])
    conv.close_statement(False)

    assert len(request(peer, 0x1FFF, 0)[2]) == 40
    assert peer.recv(1) == b""


def plan_peer(peer, case):
    database_bootstrap(peer)
    conv = SqlPeer(peer)

    # 1. CALL QSYS2.DUMP_PLAN_CACHE_TOPN
    conv.prepare(
        b"",
        None,
        b"CALL QSYS2.DUMP_PLAN_CACHE_TOPN('QTEMP', 'TS5250PLN', 5, 'RUNTIME')",
    )
    corr, _ = conv.take(0x1805)
    if case == "unauthorized":
        peer.sendall(reply(corr, 7, -443, [(0x3807, sqlca(-443, 0, "38501"))]))
        assert peer.recv(1) == b""
        return
    peer.sendall(reply(corr, parameters=[(0x3807, sqlca())]))
    conv.close_statement(False)

    # 2. SELECT monitor rows from QTEMP.TS5250PLN
    varchar_col = (449, 18, 0, 0, 37)
    cols = descriptors([(497, 4, 0, 0, 0), varchar_col, varchar_col, varchar_col, varchar_col])
    conv.prepare(
        b"",
        cols,
        b"SELECT QQRID, QQUCNT, QQ1000, QQTFN, QQTLN FROM QTEMP.TS5250PLN FETCH FIRST 64 ROWS ONLY",
    )
    conv.query(cols)

    corr, _ = conv.take(0x180B)
    if case == "timeout":
        peer.settimeout(3.0)
        try:
            while peer.recv(256):
                pass
        except OSError:
            pass
        return
    def vc(text):
        enc = text.encode("cp037")
        return u16(len(enc)) + enc + bytes(16 - len(enc))

    row1 = i32(1000) + vc("1") + vc("SELECT 1") + vc("") + vc("")
    row2 = i32(3000) + vc("1") + vc("") + vc("QCUSTCDT") + vc("QIWS")
    if case == "fetch_rejected":
        # Return row 1 in batch 1 (FetchState::More), then fail batch 2 -> partial_records == 1
        peer.sendall(reply(corr, 0, 0, [(0x380E, data([0, 0, 0, 0, 0], row1))]))
        corr2, _ = conv.take(0x180B)
        peer.sendall(reply(corr2, 7, -901, [(0x3807, sqlca(-901, 0, "58004"))]))
        assert peer.recv(1) == b""
        return
    peer.sendall(reply(corr, 0, 0, [(0x380E, data([0, 0, 0, 0, 0], row1))]))
    corr2, _ = conv.take(0x180B)
    peer.sendall(reply(corr2, 2, 701, [(0x380E, data([0, 0, 0, 0, 0], row2))]))

    # Close result & statement
    conv.acknowledge(0x180A)
    conv.close_statement(False)

    # 3. DROP TABLE QTEMP.TS5250PLN cleanup (always attempted)
    conv.prepare(b"", None, b"DROP TABLE QTEMP.TS5250PLN")
    conv.acknowledge(0x1805, [(0x3807, sqlca())])
    conv.close_statement(False)

    if case == "accepted":
        assert len(request(peer, 0x1FFF, 0)[2]) == 40
    assert peer.recv(1) == b""


def serve(sign_listener, db_listener, scenario, case):
    signon(sign_listener)
    with accept(db_listener) as peer:
        if scenario == "read_only":
            read_only(peer, case != "accepted")
        elif scenario == "lob":
            lob(peer, case != "accepted")
        elif scenario == "transaction":
            transaction(peer, case)
        elif scenario == "workflow":
            workflow_peer(peer, case)
        elif scenario == "plan":
            plan_peer(peer, case)
        else:
            cancel_target(peer, sign_listener, db_listener, case != "accepted")


def run_case(binary, scenario, case):
    op_timeout = "400" if case == "timeout" else "4000"
    with socket.socket() as sign, socket.socket() as database, ThreadPoolExecutor(max_workers=1) as scheduler:
        for listener in (sign, database):
            listener.bind(("127.0.0.1", 0))
            listener.listen(1)
            listener.settimeout(8)
        fixture = scheduler.submit(serve, sign, database, scenario, case)
        options = live.parser().parse_args([
            "--binary", str(binary), "--scenario", scenario, "--security", "plaintext",
            "--repeat", "1", "--deadline-ms", "20000", "--operation-timeout-ms", op_timeout,
            "--bootstrap-timeout-ms", "2000", "--signon-port", str(sign.getsockname()[1]),
            "--database-port", str(database.getsockname()[1]),
        ])
        report = live.run(options, {"VERIFY_HOST": "127.0.0.1", "VERIFY_USER": "U", "VERIFY_PASSWORD": "A"})
        fixture.result(timeout=12)
    assert report["requested_runs"] == report["completed_runs"] == 1
    result, = report["runs"]
    assert result["child_stopped"]
    wrong_value = case not in ("accepted", "rolled_back", "unauthorized")
    assert result["status"] == ("probe_failed" if wrong_value else "verified"), result["status"]
    assert result["exit_code"] == int(wrong_value)
    document = result["receipt"]
    assert document["version"] == 1 and document["scenario"] == scenario
    assert document["ok"] is (not wrong_value)
    serialized = json.dumps(document)
    for forbidden in ("TS5250WF", "TS5250PLN", "QCUSTCDT", "SELECT 1", "VERIFY_PASSWORD"):
        assert forbidden not in serialized, f"leaked {forbidden!r} in receipt"
    if scenario in ("read_only", "lob"):
        expected_failure = {"error": "fixture_mismatch", "phase": "database_exchange"}
        assert document["failure"] == (expected_failure if wrong_value else None)
        completed = (2 if scenario == "read_only" else 0) if wrong_value else 3
        assert document["sql_operations"] == completed
    elif scenario == "transaction":
        unclassified = case == "unclassified_declare"
        uncertain = case == "uncertain_declare" or unclassified
        declare_cleanup = case == "declare_cleanup_lost"
        drop_cleanup = case == "drop_cleanup_lost"
        bad_count = case == "invalid_rollback_count"
        if unclassified:
            assert document["failure"] == {
                "error": "unclassified_sql", "phase": "database_exchange",
                "delivery": "reply_received", "closed": True,
            }
            assert document["sql_operations"] == 0
        elif uncertain or declare_cleanup or drop_cleanup:
            assert document["failure"]["phase"] == "database_exchange"
            assert document["failure"]["delivery"] == "possibly_sent"
            assert document["sql_operations"] == (12 if drop_cleanup else 0)
        elif bad_count:
            assert document["failure"] == {"error": "fixture_mismatch", "phase": "database_exchange"}
            assert document["sql_operations"] == 8
        elif wrong_value:
            assert document["failure"]["error"] == "sql_rejected"
            assert document["failure"]["delivery"] == "reply_received"
            assert document["sql_operations"] == 13
        else:
            assert document["failure"] is None
            assert document["sql_operations"] == 14
        assert document["transaction"] == {
            "creation_confirmed": not uncertain,
            "commit_acknowledged": not (uncertain or declare_cleanup),
            "rollback_acknowledged": not (uncertain or declare_cleanup),
            "rows_after_rollback": (
                None if uncertain or declare_cleanup or bad_count else (1 if case == "rolled_back" else 2)
            ),
            "settings_confirmed": not (uncertain or declare_cleanup or bad_count),
            "drop_acknowledged": not (uncertain or declare_cleanup or bad_count),
            "absence_confirmed": not wrong_value,
            "remote_unknown": wrong_value,
        }
    elif scenario == "workflow":
        if case == "accepted":
            assert document["failure"] is None
            assert document["sql_operations"] == 4
            assert document["workflow"] == {
                "parsed_rows": 2,
                "committed_rows": 2,
                "uncertain_from": None,
                "uncertain_to": None,
                "batch_completed": 2,
                "statement_closed": True,
                "table_dropped": True,
            }
        elif case == "partial_insert_rejected":
            assert document["failure"]["error"] == "sql_rejected"
            assert document["failure"]["closed"] is True
            assert document["sql_operations"] == 2
            assert document["workflow"] == {
                "parsed_rows": 2,
                "committed_rows": 1,
                "uncertain_from": 2,
                "uncertain_to": 2,
                "batch_completed": 1,
                "statement_closed": False,
                "table_dropped": False,
            }
        else:
            assert document["failure"]["error"] == "timeout"
            assert document["workflow"]["committed_rows"] == 1
            assert document["workflow"]["uncertain_from"] == 2
            assert document["workflow"]["uncertain_to"] == 2
    elif scenario == "plan":
        if case == "accepted":
            assert document["failure"] is None
            assert document["sql_operations"] == 3
            assert document["plan"] == {
                "availability": "available",
                "summary_count": 1,
                "detail_node_count": 2,
                "record_count": 2,
                "statement_closed": True,
                "table_dropped": True,
            }
        elif case == "unauthorized":
            assert document["failure"] is None
            assert document["sql_operations"] == 1
            assert document["plan"] == {
                "availability": "unavailable",
                "summary_count": 0,
                "detail_node_count": 0,
                "record_count": 0,
                "statement_closed": False,
                "table_dropped": False,
            }
        elif case == "fetch_rejected":
            assert document["failure"]["error"] == "sql_rejected"
            assert document["failure"]["closed"] is True
            assert document["plan"] == {
                "availability": "failed",
                "summary_count": 0,
                "detail_node_count": 0,
                "record_count": 1,
                "statement_closed": False,
                "table_dropped": False,
            }
        else:
            assert document["failure"]["error"] == "timeout"
            assert document["plan"] == {
                "availability": "failed",
                "summary_count": 0,
                "detail_node_count": 0,
                "record_count": 0,
                "statement_closed": False,
                "table_dropped": False,
            }
    else:
        if wrong_value:
            assert document["failure"]["error"] == "sql_rejected"
        else:
            assert document["failure"] is None
        assert document["sql_operations"] == 2
        assert document["cancel"] == {
            "baseline_completed": True,
            "request_acknowledged": not wrong_value,
            "request_delivery": "reply_received",
            "target": "completed",
            "control_closed": True,
            "control_close_failed": False,
            "control_end_job": "not_sent" if wrong_value else "possibly_sent",
        }


def main():
    if len(sys.argv) != 2:
        raise SystemExit("usage: test_hostserver_database_probe.py BINARY")
    binary = Path(sys.argv[1]).resolve(strict=True)
    scenarios = {
        "read_only": ("accepted", "wrong_scalar"),
        "lob": ("accepted", "wrong_output"),
        "transaction": ("accepted", "rolled_back", "invalid_rollback_count", "uncertain_declare",
                        "unclassified_declare", "declare_cleanup_lost", "drop_cleanup_lost",
                        "primary_conflict", "secondary_conflict"),
        "cancel": ("accepted", "rejected"),
        "workflow": ("accepted", "partial_insert_rejected", "timeout"),
        "plan": ("accepted", "unauthorized", "fetch_rejected", "timeout"),
    }
    counts = {}
    for scenario, cases in scenarios.items():
        for case in cases:
            run_case(binary, scenario, case)
        counts[f"{scenario}_cases"] = len(cases)
    print(json.dumps({**counts, "passed": sum(counts.values()), "nodefree_child": True}))


if __name__ == "__main__":
    main()
