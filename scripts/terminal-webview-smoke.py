#!/usr/bin/env python3
"""Run the real Tauri page against a credential-free host and check its Telnet replies."""

import argparse
import ctypes
from contextlib import contextmanager, nullcontext
import json
import os
from pathlib import Path
import queue
import re
import select
import secrets
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
import time
import urllib.request

ROOT = Path(__file__).resolve().parents[1]
LIMIT = 12


def eventually(predicate):
    deadline = time.monotonic() + LIMIT
    while time.monotonic() < deadline:
        result = predicate()
        if result:
            return result
        time.sleep(0.04)
    raise AssertionError('terminal state did not become ready')


def read_exact(peer, size):
    result = bytearray()
    while len(result) < size:
        block = peer.recv(size - len(result))
        if not block:
            raise AssertionError('host socket closed before its reply')
        result.extend(block)
    return bytes(result)


def host_write(peer, body):
    record = (len(body) + 10).to_bytes(2, 'big') + bytes.fromhex('12a0000004000002') + body
    peer.sendall(record.replace(b'\xff', b'\xff\xff') + b'\xff\xef')


def telnet_record(peer):
    record = bytearray()
    while len(record) < 65536:
        byte = read_exact(peer, 1)
        if byte == b'\xff':
            mark = read_exact(peer, 1)
            if mark == b'\xef':
                return bytes(record)
            assert mark == b'\xff'
        record.extend(byte)
    raise AssertionError('unexpectedly large host reply')


def host_read(peer):
    record = telnet_record(peer)
    assert int.from_bytes(record[:2], 'big') == len(record)
    assert record[2:4] == b'\x12\xa0'
    return record[10:]


def host(listener, events, profile, restored, saved=False, associated_device=None, vue_numeric=False):
    try:
        with listener.accept()[0] as peer:
            peer.settimeout(LIMIT)
            if associated_device is not None:
                peer.sendall(b'\xff\xfd\x27')
                assert read_exact(peer, 3) == b'\xff\xfb\x27'
                peer.sendall(b'\xff\xfa\x27\x01\x03IBMASSOCPRT\xff\xf0')
                if associated_device == b'':
                    expected = b'\xff\xfa\x27\x00\x03IBMASSOCPRT\xff\xf0'
                else:
                    expected = b'\xff\xfa\x27\x00\x03IBMASSOCPRT\x01' + associated_device + b'\xff\xf0'
                assert read_exact(peer, len(expected)) == expected
            peer.sendall(bytes.fromhex('fffd00fffb00'))
            assert read_exact(peer, 6) == bytes.fromhex('fffb00fffd00')
            host_write(peer, bytes.fromhex('04f30005d97000'))
            cap = host_read(peer)
            assert len(cap) == 71 and cap[:8] == bytes.fromhex('0000880044d97080')
            advertised = cap[53:55] == bytes.fromhex('0fc8')
            assert advertised == (profile == 'enhanced')
            assert cap[53:55] in (bytes(2), bytes.fromhex('0fc8'))
            assert cap[50] == (0x31 if saved or advertised and restored is None else 0x11), f'unexpected geometry {cap[50]:02x}'
            if advertised and restored is None:
                host_write(peer, bytes.fromhex('042000'))
            message = ('ENHANCED' if advertised else 'STANDARD').encode('cp037')
            setup = bytes.fromhex('04110008110101') + message
            setup += bytes.fromhex('1104091d48052000061106091d4800270006' if vue_numeric else '1104091d48002000061106091d4800270006')
            setup += 'HIDDEN'.encode('cp037') + bytes.fromhex('13040a')
            host_write(peer, setup + bytes.fromhex('04520008'))
            events.put('screen')
            keyboard = host_read(peer)
            expected_cursor = bytes.fromhex('060af1' if vue_numeric else '040bf1')
            assert keyboard[:3] == expected_cursor, f'wrong Enter position or AID {keyboard[:3].hex()}'
            fields = bytes.fromhex('11040a') + ('000012'.encode('cp037') if vue_numeric else bytes.fromhex('d8'))
            fields += bytes.fromhex('11060a') + 'HIDDEN'.encode('cp037')
            assert keyboard[3:] == fields, f'wrong field bytes {keyboard.hex()}'
            if advertised:
                push = bytes.fromhex('11100e15001cd950000000412000000000050101000000000810000080c1c2c3')
                bar = bytes.fromhex('11051415000fd95300000000012c0000006408')
                button = bytes.fromhex('15000bd95500000040020031')
                window = bytes.fromhex('110a25150011d9510000000514081080000000e6c9')
                grid = bytes.fromhex('150016d960012000200004000b000005050101ffff0101')
                grid_on_bar = bytes.fromhex('150016d960012000200004000b000005150101ffff0101')
                focus = bytes.fromhex('110a081d4600892d200004c1c2c3c4130a0b')
                settings = bytes.fromhex('04110008110101') + 'POINTER'.encode('cp037')
                host_write(peer, settings + push + grid_on_bar + bar + button + window + grid + focus + bytes.fromhex('04520008'))
                events.put('pointer')
                pointer = host_read(peer)
                assert pointer == bytes([9, 18, 0x31]) + fields, f'unexpected pointer reply {pointer.hex()}'
                if restored is not None:
                    verify_scrollbars(peer, events, restored)
            events.put('reply')
            assert peer.recv(1) == b'', 'disconnect did not close the native host'
            events.put('closed')
    except Exception as error:
        events.put(error)


def verify_scrollbars(peer, events, restored):
    # F19/F20 in the native scrollbar work. Use position, direction and amount from the ACS captures.
    vertical = bytes.fromhex('11051415000fd95300000000012c0000006408')
    horizontal = bytes.fromhex('11094d15000fd95380000000012c0000006408')
    host_write(peer, bytes.fromhex('044004110008110101') + 'SCROLL'.encode('cp037')
               + vertical + horizontal + bytes.fromhex('13010304520008'))
    events.put('scrollbars')
    rolled = host_read(peer)
    assert rolled == bytes.fromhex('0103d911094e00000064'), f'unexpected wrapped drag {rolled.hex()}'
    host_write(peer, bytes.fromhex('041160000403140500010a'))
    saved = host_read(peer)
    assert saved.startswith(bytes.fromhex('041300000413')), 'missing native partial restore payload'
    host_write(peer, bytes.fromhex('0440') + saved + bytes.fromhex('0411000804520008'))
    events.put('unpainted')
    # No AID should arrive when the thumb finishes without moving. This read will also verify no MDT.
    assert restored.wait(LIMIT), 'stationary drag was not observed in the WebView'
    host_write(peer, bytes.fromhex('0483'))
    immediate = host_read(peer)
    assert len(immediate) == 3 and immediate[2] == 0, f'unexpected stationary drag {immediate.hex()}'


def event(events, expected):
    value = events.get(timeout=LIMIT)
    if isinstance(value, Exception):
        raise value
    assert value == expected, (value, expected)


def wait_desktop(child, events, vue=False):
    origin = None

    def collect():
        nonlocal origin
        while not events.empty():
            item = events.get_nowait()
            if item.get('event') == 'server-ready':
                origin = item['url']
                assert origin.startswith('http://127.0.0.1:') and origin.endswith('/')
            if item.get('event') == 'webview-ready':
                assert child.poll() is None and item.get('terminalAvailable') is True and origin is not None
                return origin
            if vue and item.get('event') == 'vue-ready':
                assert child.poll() is None and item.get('vue') is True and item.get('health') is True and origin is not None
                return origin
            assert item.get('event') != 'webview-timeout'
        assert child.poll() is None, 'desktop exited before showing the terminal form'
        return None
    return eventually(collect)


def consume(output, events):
    for line in iter(output.readline, ''):
        if len(line) > 1024:
            continue
        try:
            item = json.loads(line)
        except json.JSONDecodeError:
            continue
        if isinstance(item, dict):
            events.put(item)


class XWindowAttributes(ctypes.Structure):
    _fields_ = [
        ('x', ctypes.c_int), ('y', ctypes.c_int), ('width', ctypes.c_int),
        ('height', ctypes.c_int), ('border_width', ctypes.c_int), ('depth', ctypes.c_int),
        ('visual', ctypes.c_void_p), ('root', ctypes.c_ulong), ('kind', ctypes.c_int),
        ('bit_gravity', ctypes.c_int), ('win_gravity', ctypes.c_int), ('backing_store', ctypes.c_int),
        ('backing_planes', ctypes.c_ulong), ('backing_pixel', ctypes.c_ulong),
        ('save_under', ctypes.c_int), ('colormap', ctypes.c_ulong),
        ('map_installed', ctypes.c_int), ('map_state', ctypes.c_int),
        ('all_event_masks', ctypes.c_long), ('your_event_mask', ctypes.c_long),
        ('do_not_propagate_mask', ctypes.c_long), ('override_redirect', ctypes.c_int),
        ('screen', ctypes.c_void_p),
    ]


class X11:
    """Send actual window-system events within the dedicated Xvfb display."""

    def __init__(self, display_name, pid):
        self.pid = pid
        self.x = ctypes.CDLL('libX11.so.6')
        self.xt = ctypes.CDLL('libXtst.so.6')
        integer, ulong, pointer = ctypes.c_int, ctypes.c_ulong, ctypes.c_void_p
        pint, pulong = ctypes.POINTER(integer), ctypes.POINTER(ulong)
        self.bind(self.x, 'XOpenDisplay', pointer, ctypes.c_char_p)
        self.bind(self.x, 'XDefaultRootWindow', ulong, pointer)
        self.bind(self.x, 'XQueryTree', integer, pointer, ulong, pulong, pulong,
                  ctypes.POINTER(pulong), ctypes.POINTER(ctypes.c_uint))
        self.bind(self.x, 'XFetchName', integer, pointer, ulong, ctypes.POINTER(ctypes.c_char_p))
        self.bind(self.x, 'XFree', integer, pointer)
        self.bind(self.x, 'XInternAtom', ulong, pointer, ctypes.c_char_p, integer)
        self.bind(self.x, 'XGetWindowProperty', integer, pointer, ulong, ulong, ctypes.c_long,
                  ctypes.c_long, integer, ulong, pulong, pint, pulong, pulong,
                  ctypes.POINTER(pointer))
        self.bind(self.x, 'XSetInputFocus', integer, pointer, ulong, integer, ulong)
        self.bind(self.x, 'XGetInputFocus', integer, pointer, pulong, pint)
        self.bind(self.x, 'XGetWindowAttributes', integer, pointer, ulong, ctypes.POINTER(XWindowAttributes))
        self.bind(self.x, 'XTranslateCoordinates', integer, pointer, ulong, ulong,
                  integer, integer, pint, pint, pulong)
        self.bind(self.x, 'XGetImage', pointer, pointer, ulong, integer, integer,
                  ctypes.c_uint, ctypes.c_uint, ulong, integer)
        self.bind(self.x, 'XGetPixel', ulong, pointer, integer, integer)
        self.bind(self.x, 'XDestroyImage', integer, pointer)
        self.bind(self.x, 'XStringToKeysym', ulong, ctypes.c_char_p)
        self.bind(self.x, 'XKeysymToKeycode', ctypes.c_ubyte, pointer, ulong)
        self.bind(self.x, 'XFlush', integer, pointer)
        self.bind(self.x, 'XCloseDisplay', integer, pointer)
        self.bind(self.xt, 'XTestFakeKeyEvent', integer, pointer, ctypes.c_uint, integer, ulong)
        self.bind(self.xt, 'XTestFakeButtonEvent', integer, pointer, ctypes.c_uint, integer, ulong)
        self.bind(self.xt, 'XTestFakeMotionEvent', integer, pointer, integer, integer, integer, ulong)
        self.connection = self.x.XOpenDisplay(display_name.encode('ascii'))
        assert self.connection, 'the owned Xvfb display could not be opened'
        self.root = self.x.XDefaultRootWindow(self.connection)
        self.pid_atom = self.x.XInternAtom(self.connection, b'_NET_WM_PID', False)
        try:
            self.window = eventually(self.find)
            self.x.XSetInputFocus(self.connection, self.window, 2, 0)
            self.x.XFlush(self.connection)
        except Exception:
            self.close()
            raise

    @staticmethod
    def bind(library, name, result, *args):
        function = getattr(library, name)
        function.argtypes = args
        function.restype = result

    def owns(self, window):
        kind, count, remaining = (ctypes.c_ulong() for _ in range(3))
        size = ctypes.c_int()
        data = ctypes.c_void_p()
        success = self.x.XGetWindowProperty(
            self.connection, window, self.pid_atom, 0, 1, False, 6,
            ctypes.byref(kind), ctypes.byref(size), ctypes.byref(count), ctypes.byref(remaining),
            ctypes.byref(data),
        )
        try:
            return (success == 0 and kind.value == 6 and size.value == 32 and count.value == 1
                    and ctypes.cast(data, ctypes.POINTER(ctypes.c_ulong))[0] == self.pid)
        finally:
            if data:
                self.x.XFree(data)

    def find(self):
        display = self.connection
        root, parent = ctypes.c_ulong(), ctypes.c_ulong()
        entries = ctypes.POINTER(ctypes.c_ulong)()
        count = ctypes.c_uint()
        assert self.x.XQueryTree(display, self.root, ctypes.byref(root), ctypes.byref(parent),
                                 ctypes.byref(entries), ctypes.byref(count))
        try:
            for window in entries[:count.value]:
                name = ctypes.c_char_p()
                if self.x.XFetchName(display, window, ctypes.byref(name)):
                    try:
                        if name.value == b'ts5250' and self.owns(window):
                            return window
                    finally:
                        self.x.XFree(name)
            return None
        finally:
            if entries:
                self.x.XFree(entries)

    def print_dialog(self):
        root, parent = ctypes.c_ulong(), ctypes.c_ulong()
        entries = ctypes.POINTER(ctypes.c_ulong)()
        count = ctypes.c_uint()
        assert self.x.XQueryTree(
            self.connection, self.root, ctypes.byref(root), ctypes.byref(parent),
            ctypes.byref(entries), ctypes.byref(count))
        try:
            for window in entries[:count.value]:
                if window == self.window or not self.owns(window):
                    continue
                name = ctypes.c_char_p()
                if self.x.XFetchName(self.connection, window, ctypes.byref(name)):
                    try:
                        if name.value == b'Print' and self.viewable(window):
                            return window
                    finally:
                        self.x.XFree(name)
            return None
        finally:
            if entries:
                self.x.XFree(entries)

    def viewable(self, window):
        state = XWindowAttributes()
        return self.x.XGetWindowAttributes(self.connection, window, ctypes.byref(state)) and state.map_state == 2

    def has_focus(self, window):
        focused = ctypes.c_ulong()
        revert = ctypes.c_int()
        self.x.XGetInputFocus(self.connection, ctypes.byref(focused), ctypes.byref(revert))
        candidate = focused.value
        while candidate not in (0, 1, self.root):
            if candidate == window:
                return True
            root, parent = ctypes.c_ulong(), ctypes.c_ulong()
            entries = ctypes.POINTER(ctypes.c_ulong)()
            count = ctypes.c_uint()
            found = self.x.XQueryTree(self.connection, candidate, ctypes.byref(root),
                                      ctypes.byref(parent), ctypes.byref(entries), ctypes.byref(count))
            if entries:
                self.x.XFree(entries)
            if not found:
                return False
            candidate = parent.value
        return False

    def focus_owned(self, window):
        assert self.owns(window) and self.viewable(window)
        self.x.XSetInputFocus(self.connection, window, 2, 0)
        self.x.XFlush(self.connection)

    def key(self, key, extra=None):
        def press(name, pressed):
            symbol = self.x.XStringToKeysym(name.encode('ascii'))
            code = self.x.XKeysymToKeycode(self.connection, symbol)
            assert code
            assert self.xt.XTestFakeKeyEvent(self.connection, code, pressed, 0)
        if extra:
            press(extra, True)
        press(key, True)
        press(key, False)
        if extra:
            press(extra, False)
        self.x.XFlush(self.connection)
        time.sleep(0.045)

    def enter(self, value):
        for ch in value:
            self.key('period' if ch == '.' else ch.lower(), 'Shift_L' if ch.isupper() else None)

    def open(self, port, profile, wide):
        self.key('Tab')  # theme
        self.key('Tab')  # host
        self.enter('127.0.0.1')
        self.key('Tab')  # port
        self.key('a', 'Control_L')
        self.enter(str(port))
        self.key('Tab')  # CCSID
        self.key('Tab')  # geometry
        if wide:
            self.key('Down')
        self.key('Tab')  # profile
        if profile == 'enhanced':
            self.key('Down')
        self.key('Tab')  # connect
        self.key('Return')

    def sign_in(self, user, password):
        self.key('a', 'Control_L')
        self.enter(user)
        self.key('Tab')
        self.enter(password)
        self.key('Return')

    def open_saved(self, shared):
        if shared:
            self.key('Down')
        self.key('Tab')
        self.key('Return')

    def log_out(self):
        self.key('F6', 'Control_L')
        self.key('Tab', 'Shift_L')
        self.key('Tab', 'Shift_L')
        self.key('Return')

    def stable_canvas(self):
        # The viewport and canvas share the terminal background. Their fixed padding is 10px.
        background = 0x0b151d
        display = self.connection
        image = self.x.XGetImage(display, self.window, 70, 0, 1, 560, 0xffffff, 2)
        if not image:
            return None
        try:
            top = next((y for y in range(560) if self.x.XGetPixel(image, 0, y) & 0xffffff == background), None)
        finally:
            self.x.XDestroyImage(image)
        if top is None:
            return None
        strip = self.x.XGetImage(display, self.window, 0, top + 120, 100, 1, 0xffffff, 2)
        assert strip
        try:
            left = next((x for x in range(100) if self.x.XGetPixel(strip, x, 0) & 0xffffff == background), None)
        finally:
            self.x.XDestroyImage(strip)
        return (left + 10, top + 10) if left is not None else None

    def pixels(self, x, y, width, height):
        image = self.x.XGetImage(self.connection, self.window, x, y, width, height, 0xffffff, 2)
        assert image
        try:
            return {self.x.XGetPixel(image, px, py) & 0xffffff for py in range(height) for px in range(width)}
        finally:
            self.x.XDestroyImage(image)

    def screen_ready(self, label):
        position = self.stable_canvas()
        if position is None:
            return False
        left, top = position
        if label != 'POINTER':
            return len(self.pixels(left + 1, top + 1, 100, 14)) > 1
        return self.drawn_controls(left, top)

    def drawn_controls(self, left, top):
        line = self.pixels(left + 40, top + 80, 10, 2)
        bar = self.pixels(left + 200, top + 80, 10, 160)
        line_on_bar = self.pixels(left + 200, top + 80, 10, 2)
        button = self.pixels(left + 138, top + 298, 62, 22)
        window = self.pixels(left + 365, top + 180, 240, 18)
        focus = self.pixels(left + 80, top + 180, 10, 2)
        self.drawing = [0xff9294 in line, 0xff9294 in line_on_bar, 0x80a6bc in bar, 0x80a6bc in button,
                        len(window) > 1, 0xff9294 in focus]
        return all(self.drawing)

    def masked(self):
        left, top = eventually(self.stable_canvas)
        return self.pixels(left + 90, top + 101, 60, 14) == {0x0b151d}

    def mouse(self, points):
        position = eventually(self.stable_canvas)
        def move(point):
            x, y, child = ctypes.c_int(), ctypes.c_int(), ctypes.c_ulong()
            assert self.x.XTranslateCoordinates(self.connection, self.window, self.root,
                                                position[0] + point[0], position[1] + point[1],
                                                ctypes.byref(x), ctypes.byref(y), ctypes.byref(child))
            assert self.xt.XTestFakeMotionEvent(self.connection, -1, x, y, 0)
        move(points[0])
        assert self.xt.XTestFakeButtonEvent(self.connection, 1, True, 0)
        self.x.XFlush(self.connection)
        for point in points[1:]:
            time.sleep(0.06)
            move(point)
            self.x.XFlush(self.connection)
        assert self.xt.XTestFakeButtonEvent(self.connection, 1, False, 0)
        self.x.XFlush(self.connection)

    def has_color(self, point, color):
        left, top = eventually(self.stable_canvas)
        return color in self.pixels(left + point[0], top + point[1], 1, 1)

    def click_vue(self, rectangle, viewport):
        """Resolve the actual WebKit child origin instead of guessing GTK title-bar offsets."""
        width, height, scale = viewport
        expected = (round(width * scale), round(height * scale))
        budget = [512]

        def find(window):
            budget[0] -= 1
            assert budget[0] >= 0, 'too many native child windows'
            attributes = XWindowAttributes()
            if not self.x.XGetWindowAttributes(self.connection, window, ctypes.byref(attributes)):
                return None
            if (attributes.width, attributes.height) == expected and attributes.map_state == 2:
                return window
            root, parent = ctypes.c_ulong(), ctypes.c_ulong()
            children = ctypes.POINTER(ctypes.c_ulong)()
            count = ctypes.c_uint()
            assert self.x.XQueryTree(self.connection, window, ctypes.byref(root), ctypes.byref(parent), ctypes.byref(children), ctypes.byref(count))
            try:
                for child in children[:count.value]:
                    match = find(child)
                    if match is not None:
                        return match
            finally:
                if children:
                    self.x.XFree(children)
            return None

        content = find(self.window)
        assert content is not None, 'the WebView viewport origin could not be confirmed'
        left, top, w, h = rectangle
        x, y, child = ctypes.c_int(), ctypes.c_int(), ctypes.c_ulong()
        assert self.x.XTranslateCoordinates(self.connection, content, self.root, round((left + w / 2) * scale), round((top + h / 2) * scale), ctypes.byref(x), ctypes.byref(y), ctypes.byref(child))
        self.focus_owned(self.window)
        assert self.xt.XTestFakeMotionEvent(self.connection, -1, x.value, y.value, 0)
        assert self.xt.XTestFakeButtonEvent(self.connection, 1, True, 0)
        assert self.xt.XTestFakeButtonEvent(self.connection, 1, False, 0)
        self.x.XFlush(self.connection)

    def disconnect(self):
        self.key('F6', 'Control_L')
        self.key('Return')

    def close(self):
        self.x.XCloseDisplay(self.connection)


class _StdlibWebSocket:
    """Minimal RFC 6455 client using Python stdlib only for WebView2 DevTools Protocol."""

    _GUID = '258EAFA5-E914-47DA-95CA-C5AB0DC85B11'

    def __init__(self, url, timeout=3):
        import base64
        import hashlib
        from urllib.parse import urlsplit
        parsed = urlsplit(url)
        host = parsed.hostname or '127.0.0.1'
        port = parsed.port or (443 if parsed.scheme == 'wss' else 80)
        path = parsed.path or '/'
        if parsed.query:
            path = f'{path}?{parsed.query}'
        self._sock = socket.create_connection((host, port), timeout=timeout)
        self._sock.settimeout(timeout)
        key = base64.b64encode(os.urandom(16)).decode('ascii')
        req = (
            f'GET {path} HTTP/1.1\r\n'
            f'Host: {host}:{port}\r\n'
            f'Upgrade: websocket\r\n'
            f'Connection: Upgrade\r\n'
            f'Sec-WebSocket-Key: {key}\r\n'
            f'Sec-WebSocket-Version: 13\r\n\r\n'
        ).encode('ascii')
        self._sock.sendall(req)
        self._buf = bytearray()
        while b'\r\n\r\n' not in self._buf:
            chunk = self._sock.recv(4096)
            if not chunk:
                raise ConnectionError('WebSocket handshake closed before headers')
            self._buf.extend(chunk)
        sep = self._buf.index(b'\r\n\r\n')
        head = bytes(self._buf[:sep]).decode('latin-1')
        del self._buf[:sep + 4]
        lines = head.split('\r\n')
        assert '101' in lines[0], f'WebSocket upgrade rejected: {lines[0]}'
        expected = base64.b64encode(
            hashlib.sha1((key + self._GUID).encode('ascii')).digest()
        ).decode('ascii')
        headers = {k.strip().lower(): v.strip() for line in lines[1:] if ':' in line for k, v in [line.split(':', 1)]}
        assert headers.get('sec-websocket-accept') == expected, 'WebSocket accept mismatch'

    def _read_exact(self, n):
        while len(self._buf) < n:
            chunk = self._sock.recv(max(4096, n - len(self._buf)))
            if not chunk:
                raise ConnectionError('WebSocket closed unexpectedly')
            self._buf.extend(chunk)
        out = bytes(self._buf[:n])
        del self._buf[:n]
        return out

    def _send_frame(self, opcode, payload: bytes):
        mask = os.urandom(4)
        header = bytearray([0x80 | (opcode & 0x0F)])
        n = len(payload)
        if n < 126:
            header.append(0x80 | n)
        elif n < 65536:
            header.append(0x80 | 126)
            header.extend(n.to_bytes(2, 'big'))
        else:
            header.append(0x80 | 127)
            header.extend(n.to_bytes(8, 'big'))
        header.extend(mask)
        masked = bytes(b ^ mask[i & 3] for i, b in enumerate(payload))
        self._sock.sendall(bytes(header) + masked)

    def send(self, text: str):
        self._send_frame(0x1, text.encode('utf-8'))

    def recv(self) -> str:
        chunks = bytearray()
        while True:
            b1, b2 = self._read_exact(2)
            fin = (b1 & 0x80) != 0
            opcode = b1 & 0x0F
            masked = (b2 & 0x80) != 0
            length = b2 & 0x7F
            if length == 126:
                length = int.from_bytes(self._read_exact(2), 'big')
            elif length == 127:
                length = int.from_bytes(self._read_exact(8), 'big')
            mask = self._read_exact(4) if masked else b''
            payload = self._read_exact(length)
            if masked:
                payload = bytes(b ^ mask[i & 3] for i, b in enumerate(payload))
            if opcode == 0x9:  # PING -> masked PONG
                self._send_frame(0xA, payload)
                continue
            if opcode == 0xA:  # PONG
                continue
            if opcode == 0x8:  # CLOSE
                raise ConnectionError('WebSocket closed by peer')
            chunks.extend(payload)
            if fin:
                return chunks.decode('utf-8')

    def settimeout(self, timeout):
        self._sock.settimeout(timeout)

    def close(self):
        try:
            self._send_frame(0x8, b'')
        except OSError:
            pass
        try:
            self._sock.close()
        except OSError:
            pass


class WebView2:
    """Drive the owned native WebView2 with trusted DevTools input events."""

    def __init__(self, debug_port, origin):
        try:
            import websocket
            connect = lambda url: websocket.create_connection(url, timeout=3, suppress_origin=True)
        except ModuleNotFoundError:
            connect = lambda url: _StdlibWebSocket(url, timeout=3)
        def target():
            try:
                with urllib.request.urlopen(f'http://127.0.0.1:{debug_port}/json/list', timeout=1) as reply:
                    pages = json.load(reply)
                return next((page['webSocketDebuggerUrl'] for page in pages if
                             page.get('type') == 'page' and page.get('url') == origin), None)
            except OSError:
                return None
        self.debug_port = debug_port
        self._connect = connect
        self.socket = connect(eventually(target))
        self.sequence = 0
        self.command('Page.bringToFront')

    def command(self, method, **params):
        self.sequence += 1
        self.socket.send(json.dumps({'id': self.sequence, 'method': method, 'params': params}))
        for _ in range(100):
            result = json.loads(self.socket.recv())
            if result.get('id') == self.sequence:
                assert 'error' not in result, method
                return result['result']
        raise AssertionError('WebView2 did not return its command result')

    def evaluate(self, expression):
        result = self.command('Runtime.evaluate', expression=expression, returnByValue=True)
        assert 'exceptionDetails' not in result
        return result['result'].get('value')

    def key(self, key, code, virtual, modifiers=0):
        params = dict(key=key, code=code, modifiers=modifiers, windowsVirtualKeyCode=virtual, nativeVirtualKeyCode=virtual)
        for kind in ('rawKeyDown', 'keyUp'):
            self.command('Input.dispatchKeyEvent', type=kind, **params)
        time.sleep(0.045)

    def click_rect(self, selector, dx=None, dy=None):
        pos = self.evaluate(f"""(() => {{
          const r = document.querySelector({json.dumps(selector)}).getBoundingClientRect();
          return r.width > 0 && r.height > 0 ? [r.x, r.y, r.width, r.height] : null;
        }})()""")
        assert pos, 'target is not displayed'
        x, y = pos[0] + (pos[2] / 2 if dx is None else dx), pos[1] + (pos[3] / 2 if dy is None else dy)
        for kind in ('mousePressed', 'mouseReleased'):
            self.command('Input.dispatchMouseEvent', type=kind, x=x, y=y, button='left', clickCount=1)

    def open(self, port, profile, wide):
        self.click_rect('#terminal-host')
        self.command('Input.insertText', text='127.0.0.1')
        self.click_rect('#terminal-port')
        self.key('a', 'KeyA', 65, 2)
        self.command('Input.insertText', text=str(port))
        self.key('Tab', 'Tab', 9)
        self.key('Tab', 'Tab', 9)
        if wide:
            self.key('ArrowDown', 'ArrowDown', 40)
        self.key('Tab', 'Tab', 9)
        if profile == 'enhanced':
            self.key('ArrowDown', 'ArrowDown', 40)
        self.click_rect('#terminal-open')

    def sign_in(self, user, password):
        self.click_rect('#account-id')
        self.key('a', 'KeyA', 65, 2)
        self.enter(user)
        self.click_rect('#account-password')
        self.enter(password)
        self.click_rect('#account-submit')

    def open_saved(self, shared):
        if shared:
            self.evaluate("""(() => {
              const list = document.getElementById('terminal-selection');
              list.value = Array.from(list.options).find(option => option.value.startsWith('shared:')).value;
              list.dispatchEvent(new Event('change'));
            })()""")
        self.click_rect('#terminal-open-saved')

    def log_out(self):
        self.click_rect('#account-logout')

    def enter(self, value):
        self.command('Input.insertText', text=value)

    def stable_canvas(self):
        return self.evaluate("""(() => {
          const canvas = document.getElementById('terminal-screen');
          const ctx = canvas.getContext('2d');
          return canvas.getBoundingClientRect().height > 450 &&
            ctx.getImageData(0, Math.floor(30 * canvas.height / parseFloat(canvas.style.height)), 1, 1).data[0] === 11;
        })()""")

    def screen_ready(self, label):
        named = self.stable_canvas() and self.evaluate(
            "document.getElementById('terminal-text').textContent.startsWith(" + json.dumps(label) + ")"
        )
        if not named or label != 'POINTER':
            return named
        self.drawing = self.evaluate("""(() => {
          const c = document.getElementById('terminal-screen');
          const ctx = c.getContext('2d');
          const xscale = c.width / parseFloat(c.style.width), yscale = c.height / parseFloat(c.style.height);
          const has = (x,y,w,h, rgb) => {
            const pixels = ctx.getImageData(x * xscale, y * yscale,
              Math.max(1, w * xscale), Math.max(1, h * yscale)).data;
            for(let i=0;i<pixels.length;i+=4) {
              if ((pixels[i]<<16|pixels[i+1]<<8|pixels[i+2]) === rgb) return true;
            }
            return false;
          };
          return [has(40,80,10,2,0xff9294), has(200,80,10,2,0xff9294), has(200,80,10,160,0x80a6bc),
            has(138,298,62,22,0x80a6bc), document.getElementById('terminal-text').textContent.includes('WI'),
            has(80,180,10,2,0xff9294),
            document.getElementById('terminal-input').style.left === '80px' &&
            document.getElementById('terminal-input').style.top === '180px'];
        })()""")
        return all(self.drawing)

    def masked(self):
        return self.evaluate("!document.getElementById('terminal-text').textContent.includes('HIDDEN')")

    def composition_mask(self):
        self.key('Tab', 'Tab', 9)
        eventually(lambda: self.evaluate(
            "document.getElementById('terminal-input').dataset.masked === 'true'"))
        self.command('Input.imeSetComposition', text='COMPOSING', selectionStart=9, selectionEnd=9)
        assert eventually(lambda: self.evaluate("""(() => {
          const input = document.getElementById('terminal-input');
          const css = getComputedStyle(input);
          return input.dataset.composing === 'true' &&
            css.color === 'rgba(0, 0, 0, 0)' && css.webkitTextSecurity === 'disc';
        })()"""))
        self.command('Input.imeSetComposition', text='', selectionStart=0, selectionEnd=0)
        eventually(lambda: self.evaluate(
            "document.getElementById('terminal-input').dataset.composing === 'false'"))
        time.sleep(0.05)
        self.key('Tab', 'Tab', 9, 8)
        eventually(lambda: self.evaluate(
            "document.getElementById('terminal-input').dataset.masked === 'false'"))

    def mouse(self, points):
        rect = self.evaluate("""(() => {
          const r = document.getElementById('terminal-screen').getBoundingClientRect();
          return [r.x, r.y];
        })()""")
        def dispatch(kind, point, **options):
            self.command('Input.dispatchMouseEvent', type=kind,
                         x=rect[0] + point[0], y=rect[1] + point[1], **options)
        dispatch('mousePressed', points[0], button='left', buttons=1, clickCount=1)
        for point in points[1:]:
            time.sleep(0.08)
            dispatch('mouseMoved', point, buttons=1)
        dispatch('mouseReleased', points[-1], button='left', clickCount=1)

    def has_color(self, point, color):
        return self.evaluate(f"""(() => {{
          const c = document.getElementById('terminal-screen');
          const x = ({point[0]}) * c.width / parseFloat(c.style.width);
          const y = ({point[1]}) * c.height / parseFloat(c.style.height);
          const [r, g, b] = c.getContext('2d').getImageData(x, y, 1, 1).data;
          return (r << 16 | g << 8 | b) === {color};
        }})()""")

    def disconnect(self):
        self.click_rect('#terminal-close')

    def close(self):
        self.socket.close()


def stop_desktop(child, windows):
    if child.poll() is not None:
        return
    if windows:
        user = ctypes.windll.user32
        callback_type = ctypes.WINFUNCTYPE(ctypes.c_int, ctypes.c_void_p, ctypes.c_void_p)

        @callback_type
        def close_owned(window, _parameter):
            owner = ctypes.c_ulong()
            user.GetWindowThreadProcessId(ctypes.c_void_p(window), ctypes.byref(owner))
            if owner.value == child.pid and user.IsWindowVisible(ctypes.c_void_p(window)):
                user.PostMessageW(ctypes.c_void_p(window), 0x0010, 0, 0)
            return 1

        user.EnumWindows(close_owned, None)
    else:
        child.terminate()
    try:
        child.wait(timeout=5)
    except subprocess.TimeoutExpired:
        child.kill()
        child.wait(timeout=3)
    if windows:
        # WebView2 releases its isolated profile after the window and Rust owner close.
        time.sleep(0.3)


@contextmanager
def display_server(binary):
    if sys.platform == 'win32':
        yield None
        return
    read_end, write_end = os.pipe()
    try:
        # WSL can expose an X socket directory that prevents Xvfb's auto-number scan.
        number = str(1024 + secrets.randbelow(50000))
        with subprocess.Popen([binary, ':' + number, '-displayfd', str(write_end), '-screen', '0',
                               '1600x1200x24', '-nolisten', 'tcp', '-ac'], pass_fds=(write_end,),
                              stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL) as process:
            try:
                os.close(write_end)
                write_end = None
                ready, _, _ = select.select([read_end], [], [], LIMIT)
                assert ready, 'Xvfb did not report its allocated display'
                observed = os.read(read_end, 16).strip()
                assert observed == number.encode('ascii') and process.poll() is None, 'invalid Xvfb display'
                yield ':' + number
            finally:
                process.terminate()
                try:
                    process.wait(timeout=3)
                except subprocess.TimeoutExpired:
                    process.kill()
    finally:
        os.close(read_end)
        if write_end is not None:
            os.close(write_end)


SYNTHETIC_PASSWORD = 'testauthoritysample'


def configure_accounts(origin, port, multiprotocol=False, printer=False, associated_port=None, printer_hpt=False):
    def api(method, path, value=None, cookie=None):
        headers = {'Origin': origin.rstrip('/')}
        if value is not None:
            headers['Content-Type'] = 'application/json'
        if cookie:
            headers['Cookie'] = cookie
        payload = json.dumps(value).encode('ascii') if value is not None else None
        request = urllib.request.Request(origin + 'api/' + path, data=payload, headers=headers, method=method)
        with urllib.request.urlopen(request, timeout=LIMIT) as response:
            return json.load(response), response.headers.get('Set-Cookie', '').split(';')[0]

    _, administrator = api('POST', 'access/sessions', {'id': 'testadmin', 'password': SYNTHETIC_PASSWORD})
    api('POST', 'accounts', {'id': 'testuser', 'password': SYNTHETIC_PASSWORD, 'role': 'user'}, administrator)
    for scope, label in [('personal', 'private'), ('shared', 'shared'), ('personal&owner=testuser', 'own')]:
        route = 'settings?scope=' + scope
        current, _ = api('GET', route, cookie=administrator)
        configuration = {
            'systems': [{'id': 'fixture', 'label': label, 'endpoint': {
                'host': '127.0.0.1', 'port': port, 'security': 'plaintext',
            }}],
            'sessions': [{'id': 'fixture', 'label': label, 'system': 'fixture', 'kind': 'display', 'ccsid': 37}],
        }
        if multiprotocol:
            configuration['sessions'] = [
                {'id':'mainframe', 'label':label+' 3270', 'system':'fixture', 'kind':'tn3270',
                 'display_options':{'protocol':'tn3270', 'model':5}},
                {'id':'shell', 'label':label+' VT', 'system':'fixture', 'kind':'vt',
                 'display_options':{'protocol':'vt', 'rows':25, 'columns':81}},
            ]
        if printer:
            printer_options = {'output_mode': 'confirm'}
            if printer_hpt:
                printer_options['transform_to'] = '*HP4'
            configuration['sessions'] = [
                {'id': 'reports', 'label': label, 'system': 'fixture', 'kind': 'printer', 'ccsid': 939,
                 'printer_options': printer_options},
            ]
        if associated_port is not None and scope == 'shared':
            configuration['systems'].append({'id':'reports', 'label':'Reports', 'endpoint':{
                'host':'127.0.0.1', 'port':associated_port, 'security':'plaintext',
            }})
            configuration['sessions'][0]['display_options'] = {
                'protocol':'tn5250', 'associated_printer':{'kind':'session', 'session':'reports'},
            }
            configuration['sessions'].append({
                'id':'reports', 'label':'Report printer', 'system':'reports', 'kind':'printer', 'ccsid':939,
            })
        api('PUT', route, {'configuration': configuration, 'version': current['version']}, administrator)
    return administrator


def ui_role(child, events, role, choices):
    def check():
        while not events.empty():
            item = events.get_nowait()
            if item.get('event') == 'authority-ui' and item.get('role') == role:
                assert item.get('choices') == choices
                return True
        assert child.poll() is None
        return False
    eventually(check)


def enter_and_read(browser, events, profile, windows):
    event(events, 'screen')
    eventually(lambda: browser.screen_ready(profile.upper()))
    assert browser.masked(), 'a non-display field was exposed'
    if windows:
        browser.composition_mask()
    browser.enter('Q')
    if windows:
        browser.key('Enter', 'Enter', 13)
    else:
        browser.key('Return')


def verify_accounts(browser, child, origin, port, host_events, desktop_events, windows):
    configure_accounts(origin, port)
    ui_role(child, desktop_events, 'guest', 0)
    for role, username, shared, choices in [
        ('administrator', 'testadmin', True, 2),
        ('user', 'testuser', False, 1),
    ]:
        browser.sign_in(username, SYNTHETIC_PASSWORD)
        ui_role(child, desktop_events, role, choices)
        browser.open_saved(shared)
        enter_and_read(browser, host_events, 'standard', windows)
        event(host_events, 'reply')
        browser.log_out()
        event(host_events, 'closed')
        ui_role(child, desktop_events, 'guest', 0)


def multiprotocol_host(listener, events, protocol):
    try:
        with listener.accept()[0] as peer:
            peer.settimeout(LIMIT)
            if protocol == 'tn3270':
                peer.sendall(bytes.fromhex('fffd19fffb19fffd00fffb00'))
                assert read_exact(peer, 12) == bytes.fromhex('fffb19fffd19fffb00fffd00')
                setup = bytes.fromhex('7ec21de0c1c2c311404a1dc0131140501dcc')
                setup += 'HIDDEN'.encode('cp037') + bytes.fromhex('11405e1de0')
                peer.sendall(setup + b'\xff\xef')
                events.put('3270 ready')
                aid = telnet_record(peer)
                assert aid[0] == 0x7d
                assert bytes.fromhex('11404bd8') in aid
                assert bytes.fromhex('1140d1e9') in aid
            else:
                peer.sendall(bytes.fromhex('fffd1f'))
                assert read_exact(peer, 12) == bytes.fromhex('fffb1ffffa1f00510019fff0')
                peer.sendall(b'\x1b[48;2;20;44;69mVT OK\x1b[0m\x1b[?2004h')
                events.put('vt ready')
                assert read_exact(peer, 5) == b'hi\x1bOQ'
                events.put('vt typed')
                assert read_exact(peer, 17) == b'\x1b[200~PASTE\x1b[201~'
                events.put('vt pasted')
                assert read_exact(peer, 9) == bytes.fromhex('fffa1f0052001afff0')
            events.put('reply')
            assert peer.recv(1) == b'', 'the saved native socket stayed open'
            events.put('closed')
    except Exception as error:
        events.put(error)


def choose_saved(browser, index, windows):
    if windows:
        eventually(lambda: browser.evaluate("!document.getElementById('terminal-open-saved').disabled"))
        browser.evaluate(f"document.getElementById('terminal-selection').selectedIndex={index}")
        browser.click_rect('#terminal-open-saved')
    else:
        browser.key('Home')
        for _ in range(index):
            browser.key('Down')
        browser.open_saved(False)


@contextmanager
def paste_native(browser, windows, display_name):
    if windows:
        browser.evaluate("""(() => {
          const data = new DataTransfer();
          data.setData('text/plain', 'PASTE');
          document.getElementById('terminal-input').dispatchEvent(
            new ClipboardEvent('paste', {clipboardData: data, bubbles: true, cancelable: true}));
        })()""")
        yield
        return
    tool = shutil.which('xclip')
    assert tool, 'xclip is required for the isolated X11 clipboard'
    env = {**os.environ, 'DISPLAY': display_name}
    owner = subprocess.Popen([tool, '-quiet', '-selection', 'clipboard', '-i'], env=env,
                             stdin=subprocess.PIPE, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        owner.stdin.write(b'PASTE')
        owner.stdin.close()
        def ready():
            if owner.poll() is not None:
                raise AssertionError('the X11 clipboard owner exited')
            status = subprocess.run([tool, '-selection', 'clipboard', '-o'], env=env,
                                    capture_output=True, timeout=2)
            return status.returncode == 0 and status.stdout == b'PASTE'
        eventually(ready)
        browser.key('v', 'Control_L')
        yield
    finally:
        if owner.poll() is None:
            owner.terminate()
            owner.wait(timeout=3)


def resize_vt(browser, windows):
    if windows:
        for field, value in [('rows', '26'), ('columns', '82')]:
            browser.click_rect('#terminal-' + field)
            browser.key('a', 'KeyA', 65, 2)
            browser.enter(value)
        browser.click_rect('#terminal-resize button')
    else:
        browser.key('F6', 'Control_L')
        browser.key('Tab')  # focus button
        browser.key('Tab')  # rows
        browser.key('a', 'Control_L')
        browser.enter('26')
        browser.key('Tab')  # columns
        browser.key('a', 'Control_L')
        browser.enter('82')
        browser.key('Tab')  # apply button
        browser.key('Return')


def expect_vt_size(events, width, height):
    def check():
        while not events.empty():
            sample = events.get_nowait()
            if sample.get('event') == 'vt-size' and (sample['width'], sample['height']) == (width, height):
                return True
        return False
    eventually(check)


def verify_multiprotocol(browser, child, origin, port, host_events, desktop_events, windows, display_name):
    configure_accounts(origin, port, multiprotocol=True)
    ui_role(child, desktop_events, 'guest', 0)
    for role, username, first, choices in [
        ('administrator', 'testadmin', 2, 4),
        ('user', 'testuser', 0, 2),
    ]:
        browser.sign_in(username, SYNTHETIC_PASSWORD)
        ui_role(child, desktop_events, role, choices)
        choose_saved(browser, first, windows)
        event(host_events, '3270 ready')
        eventually(lambda: browser.screen_ready(' ABC'))
        if windows:
            assert browser.evaluate("document.getElementById('terminal-screen').style.width === '1320px'")
            assert browser.masked()
            browser.composition_mask()
        else:
            left, top = browser.stable_canvas()
            assert browser.pixels(left + 171, top + 1, 53, 14) == {0x0b151d}
        browser.enter('Q')
        if windows:
            browser.key('Tab', 'Tab', 9)
        else:
            browser.key('Tab')
        browser.enter('Z')
        if windows:
            browser.key('Enter', 'Enter', 13)
        else:
            browser.key('Return')
        event(host_events, 'reply')
        browser.disconnect()
        event(host_events, 'closed')
        choose_saved(browser, first + 1, windows)
        event(host_events, 'vt ready')
        eventually(lambda: browser.screen_ready('VT OK'))
        assert browser.has_color((45, 0), 0x142c45)
        expect_vt_size(desktop_events, 810, 500)
        browser.enter('hi')
        if windows:
            browser.key('F2', 'F2', 113)
        else:
            browser.key('F2')
        event(host_events, 'vt typed')
        with paste_native(browser, windows, display_name):
            event(host_events, 'vt pasted')
        resize_vt(browser, windows)
        event(host_events, 'reply')
        expect_vt_size(desktop_events, 820, 520)
        if not windows:
            # The apply button retains focus. Return focus to the terminal before logout.
            browser.mouse([(75, 40)])
        browser.log_out()
        event(host_events, 'closed')
        ui_role(child, desktop_events, 'guest', 0)


def printer_record(opcode, flags, payload=b'', diagnostic=0):
    size = (len(payload) + 10).to_bytes(2, 'big')
    record = size + bytes([0x12, 0xa0, diagnostic, 0, 4, flags, 0, opcode]) + payload
    return record.replace(b'\xff', b'\xff\xff') + b'\xff\xef'


def printer_host(listener, events, check_decision_fetch_failure):
    try:
        with listener.accept()[0] as peer:
            peer.settimeout(4 * LIMIT)
            peer.sendall(bytes.fromhex('fffd00fffb00'))
            assert read_exact(peer, 6) == bytes.fromhex('fffb00fffd00')
            startup = bytearray(b'\x40' * 62)
            startup[6:10] = 'I902'.encode('cp037')
            peer.sendall(printer_record(0, 0, startup, 0x90))
            peer.sendall(printer_record(1, 0, bytes.fromhex('4c0e45410f0cc2')))
            expected = bytes.fromhex('000a12a0010204000001')
            assert telnet_record(peer) == expected
            peer.sendall(printer_record(1, 8))
            events.put('report')
            assert telnet_record(peer) == expected
            events.put('printed decision')
            if check_decision_fetch_failure:
                peer.sendall(printer_record(1, 0, bytes.fromhex('c3')))
                assert telnet_record(peer) == expected
                peer.sendall(printer_record(1, 8))
                events.put('second report')
            assert peer.recv(1) == b'', 'the saved printer stayed open'
            events.put('closed')
    except Exception as error:
        events.put(error)


HPT_PAYLOAD_1 = bytes([0x1b, 0x25, 0xff, 0x00, 0xfe, 0x3c, 0x42, 0x3e])
HPT_PAYLOAD_2 = bytes([0x1b, 0x45, 0x00, 0x7f, 0xab])


def printer_hpt_host(listener, events):
    try:
        with listener.accept()[0] as peer:
            peer.settimeout(4 * LIMIT)
            peer.sendall(bytes.fromhex('fffd00fffb00'))
            assert read_exact(peer, 6) == bytes.fromhex('fffb00fffd00')
            startup = bytearray(b'\x40' * 62)
            startup[6:10] = 'I902'.encode('cp037')
            peer.sendall(printer_record(0, 0, startup, 0x90))
            expected = bytes.fromhex('000a12a0010204000001')
            peer.sendall(printer_record(1, 0, HPT_PAYLOAD_1))
            assert telnet_record(peer) == expected
            peer.sendall(printer_record(1, 8))
            events.put('report1')
            assert telnet_record(peer) == expected
            events.put('written decision')
            peer.sendall(printer_record(1, 0, HPT_PAYLOAD_2))
            assert telnet_record(peer) == expected
            peer.sendall(printer_record(1, 8))
            events.put('report2')
            assert telnet_record(peer) == expected
            events.put('cancel decision')
            assert peer.recv(1) == b'', 'the saved HPT printer stayed open'
            events.put('closed')
    except Exception as error:
        events.put(error)


def associated_failure_printer_host(listener, events):
    try:
        # 1. Unnamed printer -> server rejects unnamed startup and falls back with reason=failed.
        with listener.accept()[0] as peer:
            peer.settimeout(4 * LIMIT)
            peer.sendall(bytes.fromhex('fffd00fffb00'))
            assert read_exact(peer, 6) == bytes.fromhex('fffb00fffd00')
            startup = bytearray(b'\x40' * 62)
            startup[6:10] = 'I902'.encode('cp037')
            peer.sendall(printer_record(0, 0, startup, 0x90))
            assert peer.recv(1) == b'', 'unnamed associated printer stayed open'
            events.put('printer-failed-closed')
        # 2. Silent printer -> 10s ASSOCIATED_DEVICE_WAIT expires and falls back with reason=timeout.
        with listener.accept()[0] as peer:
            peer.settimeout(4 * LIMIT)
            assert peer.recv(1) == b'', 'timed-out associated printer stayed open'
            events.put('printer-timeout-closed')
    except Exception as error:
        events.put(error)


def associated_printer_host(listener, events):
    try:
        with listener.accept()[0] as peer:
            peer.settimeout(3 * LIMIT)
            peer.sendall(bytes.fromhex('fffd00fffb00'))
            assert read_exact(peer, 6) == bytes.fromhex('fffb00fffd00')
            startup = bytearray(b'\x40' * 62)
            startup[6:10] = 'I902'.encode('cp037')
            startup[18:25] = 'REPORT1'.encode('cp037')
            peer.sendall(printer_record(0, 0, startup, 0x90))
            peer.sendall(printer_record(1, 0, bytes.fromhex('4c0e45410f0cc2')))
            expected = bytes.fromhex('000a12a0010204000001')
            assert telnet_record(peer) == expected
            peer.sendall(printer_record(1, 8))
            assert telnet_record(peer) == expected
            events.put('report')
            assert peer.recv(1) == b'', 'logout kept the related printer open'
            events.put('closed')
    except Exception as error:
        events.put(error)


def association_ui(child, events, **wanted):
    def read():
        while not events.empty():
            item = events.get_nowait()
            if item.get('event') == 'association-ui' and all(item[key] == value for key, value in wanted.items()):
                return True
        assert child.poll() is None
        return False
    eventually(read)


def printer_ui(child, events, predicate):
    def check_state():
        while not events.empty():
            item = events.get_nowait()
            if item.get('event') == 'printer-ui' and predicate(item):
                return item
        assert child.poll() is None
        return None
    return eventually(check_state)


def windows_child_processes(pid):
    from ctypes import wintypes as w

    class ProcessEntry(ctypes.Structure):
        _fields_ = [
            ('size', w.DWORD), ('usage', w.DWORD), ('pid', w.DWORD),
            ('heap', ctypes.c_size_t), ('module', w.DWORD), ('threads', w.DWORD),
            ('parent', w.DWORD), ('classbase', w.LONG), ('flags', w.DWORD),
            ('name', w.WCHAR * 260),
        ]

    kernel = ctypes.windll.kernel32
    kernel.CreateToolhelp32Snapshot.argtypes = (w.DWORD, w.DWORD)
    kernel.CreateToolhelp32Snapshot.restype = w.HANDLE
    kernel.Process32FirstW.argtypes = (w.HANDLE, ctypes.POINTER(ProcessEntry))
    kernel.Process32NextW.argtypes = (w.HANDLE, ctypes.POINTER(ProcessEntry))
    kernel.CloseHandle.argtypes = (w.HANDLE,)
    snapshot = kernel.CreateToolhelp32Snapshot(2, 0)
    assert snapshot and snapshot != ctypes.c_void_p(-1).value
    try:
        entry = ProcessEntry()
        entry.size = ctypes.sizeof(entry)
        owners = {}
        valid = kernel.Process32FirstW(snapshot, ctypes.byref(entry))
        while valid:
            owners[entry.pid] = entry.parent
            valid = kernel.Process32NextW(snapshot, ctypes.byref(entry))
    finally:
        kernel.CloseHandle(snapshot)
    owned = {pid}
    while children := {process for process, parent in owners.items() if parent in owned} - owned:
        owned.update(children)
    return owned


def windows_owned_windows(pid):
    user = ctypes.windll.user32
    pointer = ctypes.c_void_p
    user.GetAncestor.argtypes = (pointer, ctypes.c_uint)
    user.GetAncestor.restype = pointer
    callback_type = ctypes.WINFUNCTYPE(ctypes.c_int, pointer, pointer)
    result = {}
    processes = windows_child_processes(pid)

    @callback_type
    def inspect(window, _parameter):
        if not user.IsWindowVisible(pointer(window)):
            return 1
        root = user.GetAncestor(pointer(window), 3) or window
        owner, process = ctypes.c_ulong(), ctypes.c_ulong()
        user.GetWindowThreadProcessId(pointer(root), ctypes.byref(owner))
        user.GetWindowThreadProcessId(pointer(window), ctypes.byref(process))
        if owner.value not in processes and process.value not in processes:
            return 1
        title = ctypes.create_unicode_buffer(256)
        user.GetWindowTextW(pointer(window), title, len(title))
        kind = ctypes.create_unicode_buffer(256)
        user.GetClassNameW(pointer(window), kind, len(kind))
        result[window] = {
            'owned_root': root != window,
            'application_process': process.value == pid,
            'kind': kind.value,
            'print_title': title.value.casefold().strip() in ('print', 'print preview', '印刷', '印刷プレビュー'),
        }
        return 1

    user.EnumWindows(inspect, None)
    return result


def find_webview2_print_preview(debug_port):
    try:
        with urllib.request.urlopen(f'http://127.0.0.1:{debug_port}/json/list', timeout=1) as reply:
            pages = json.load(reply)
        return next(
            (
                page['webSocketDebuggerUrl']
                for page in pages
                if page.get('type') == 'page'
                and page.get('url', '').startswith('edge://print')
                and page.get('webSocketDebuggerUrl')
            ),
            None,
        )
    except OSError:
        return None


def cancel_windows_print(browser, child):
    cancelled = queue.Queue()
    existing = windows_owned_windows(child.pid)
    seen = {}

    def find_dialog():
        preview_ws = find_webview2_print_preview(browser.debug_port)
        if preview_ws:
            return ('edge-print', preview_ws)
        current = windows_owned_windows(child.pid)
        matching = []
        for window, traits in current.items():
            if window in existing:
                continue
            seen[window] = traits
            if traits['print_title'] and (traits['owned_root'] or not traits['application_process']):
                matching.append(window)
        return ('win32', matching[0]) if len(matching) == 1 else None

    def cancel_dialog():
        try:
            kind, handle = eventually(find_dialog)
            assert child.poll() is None, 'desktop exited while print dialog was open'
            if kind == 'edge-print':
                time.sleep(0.3)
                preview = browser._connect(handle)
                try:
                    preview.send(json.dumps({
                        'id': 1,
                        'method': 'Input.dispatchKeyEvent',
                        'params': {
                            'type': 'rawKeyDown',
                            'key': 'Escape',
                            'code': 'Escape',
                            'windowsVirtualKeyCode': 27,
                            'nativeVirtualKeyCode': 27,
                        },
                    }))
                    preview.send(json.dumps({
                        'id': 2,
                        'method': 'Input.dispatchKeyEvent',
                        'params': {
                            'type': 'keyUp',
                            'key': 'Escape',
                            'code': 'Escape',
                            'windowsVirtualKeyCode': 27,
                            'nativeVirtualKeyCode': 27,
                        },
                    }))
                finally:
                    preview.close()
                eventually(lambda: find_webview2_print_preview(browser.debug_port) is None)
            else:
                assert find_dialog() == ('win32', handle), 'the owned print window changed'
                assert ctypes.windll.user32.PostMessageW(ctypes.c_void_p(handle), 0x0010, 0, 0)
                eventually(lambda: not ctypes.windll.user32.IsWindowVisible(ctypes.c_void_p(handle)))
            cancelled.put('closed')
        except Exception as error:
            print(json.dumps({'fixture_print_windows': list(seen.values())}), flush=True)
            cancelled.put(error)

    threading.Thread(target=cancel_dialog, daemon=True).start()
    # WebView2's print invocation can block the pointer response until the native dialog closes.
    browser.socket.settimeout(LIMIT + 1)
    try:
        browser.click_rect('#printer-print')
        event(cancelled, 'closed')
    finally:
        browser.socket.settimeout(3)


def verify_printer_artifacts(browser, child, host_events, desktop_events, windows, directory, print_dialog):
    if windows:
        assert browser.evaluate("document.getElementById('printer-download').href.endsWith('/jobs/1/file')")
        browser.click_rect('#printer-download')
    else:
        browser.key('Tab')
        printer_ui(child, desktop_events, lambda item: item['focused'] == 'printer-download')
        browser.key('Return')
    filename = directory / 'ts5250-report-1.html'
    def received_file():
        if windows:
            candidates = [candidate for candidate in directory.iterdir() if candidate.is_file()]
            if len(candidates) == 1:
                probe = candidates[0]
            else:
                probe = filename
        else:
            probe = filename
        if not probe.is_file():
            return None
        if not re.fullmatch(r'ts5250-report-1(?: \([1-9][0-9]*\))?\.html', probe.name):
            return None
        try:
            body = probe.read_text(encoding='utf8')
        except (OSError, UnicodeError):
            return None
        if '一' in body and '&lt;' in body and 'id="pg1"' in body and body.endswith('</body></html>'):
            return probe
    try:
        saved = eventually(received_file)
    except AssertionError as error:
        print(json.dumps({'fixture_downloads': [
                             {'name': candidate.name, 'bytes': candidate.stat().st_size}
                             for candidate in directory.iterdir()],
                          'native_download_started': any(item.get('event') == 'printer-download-start'
                                                         for item in list(desktop_events.queue)),
                          'native_download_finished': [item.get('success') for item in list(desktop_events.queue)
                                                       if item.get('event') == 'printer-download-end']}))
        raise error
    if not print_dialog:
        assert host_events.empty(), 'downloading sent a host output judgment'
        return saved.name
    if windows:
        cancel_windows_print(browser, child)
        eventually(lambda: browser.evaluate("document.activeElement.id === 'printer-print'"))
        browser.key('Tab', 'Tab', 9)
        eventually(lambda: browser.evaluate("document.activeElement.id === 'printer-written'"))
    else:
        browser.key('Tab')
        printer_ui(child, desktop_events, lambda item: item['focused'] == 'printer-print')
        browser.key('Return')
        dialog = eventually(browser.print_dialog)
        # Xvfb has no window manager to give the newly opened GTK dialog focus.
        if not browser.has_focus(dialog):
            browser.focus_owned(dialog)
        eventually(lambda: browser.has_focus(dialog))
        browser.key('Escape')
        eventually(lambda: browser.print_dialog() is None)
        if not browser.has_focus(browser.window):
            browser.focus_owned(browser.window)
        eventually(lambda: browser.has_focus(browser.window))
        browser.key('Tab')
        printer_ui(child, desktop_events, lambda item: item['focused'] == 'printer-written')
    assert host_events.empty(), 'printing or downloading sent a host output judgment'
    return saved.name


def verify_printer(browser, child, origin, port, host_events, desktop_events, windows,
                   artifacts=None, print_dialog=False):
    configure_accounts(origin, port, printer=True)
    ui_role(child, desktop_events, 'guest', 0)
    browser.sign_in('testadmin', SYNTHETIC_PASSWORD)
    ui_role(child, desktop_events, 'administrator', 2)
    browser.open_saved(True)
    event(host_events, 'report')
    received = printer_ui(child, desktop_events, lambda item: item['visible'] and item['jobs'] == 1)
    if windows:
        browser.evaluate("""(() => {
          const frame = HTMLIFrameElement.prototype;
          const original = Object.getOwnPropertyDescriptor(frame, 'src');
          let first = true;
          Object.defineProperty(frame, 'src', {...original, set(value) {
            if (first && value.endsWith('/preview')) {
              first = false;
              original.set.call(this, value + '-failed-fixture');
            } else original.set.call(this, value);
          }});
        })()""")
        browser.evaluate("document.getElementById('printer-jobs').focus()")
        browser.key('ArrowDown', 'ArrowDown', 40)
        eventually(lambda: browser.evaluate("!document.getElementById('printer-reload').hidden"))
        browser.click_rect('#printer-reload')
    else:
        if received['focused'] != 'printer-jobs':
            browser.key('Tab')
        browser.key('Down')
    printer_ui(child, desktop_events, lambda item: item['preview'] and item['canPrint'])
    saved_name = None
    if artifacts:
        saved_name = verify_printer_artifacts(
            browser, child, host_events, desktop_events, windows, artifacts, print_dialog)
    if windows:
        browser.click_rect('#printer-written')
    else:
        for _ in range(0 if print_dialog else 2 if artifacts else 3):
            browser.key('Tab')
        browser.key('Return')
    printer_ui(child, desktop_events,
               lambda item: item['confirming'] and item['focused'] == 'printer-dismiss')
    if windows:
        browser.key('Escape', 'Escape', 27)
    else:
        browser.key('Escape')
    printer_ui(child, desktop_events,
               lambda item: not item['confirming'] and item['focused'] == 'printer-written')
    assert host_events.empty(), 'Escape released the host output decision'
    if windows:
        browser.click_rect('#printer-written')
    else:
        browser.key('Return')
    printer_ui(child, desktop_events, lambda item: item['confirming'])
    if windows:
        browser.click_rect('#printer-accept')
    else:
        browser.key('Tab')
        browser.key('Return')
    event(host_events, 'printed decision')
    responded = printer_ui(child, desktop_events,
                           lambda item: item['sent'] and item['focused'] == 'printer-jobs')
    if windows:
        event(host_events, 'second report')
        if responded['jobs'] != 2:
            printer_ui(child, desktop_events, lambda item: item['jobs'] == 2)
        browser.evaluate("""(() => {
          const jobs = document.getElementById('printer-jobs');
          jobs.value = '2';
          jobs.dispatchEvent(new Event('change'));
          const previous = window.fetch;
          window.fetch = (url, options) =>
            options?.method === 'POST' && url.endsWith('/jobs/2/decision')
              ? Promise.reject(new Error('fixture result unavailable')) : previous(url, options);
        })()""")
        browser.click_rect('#printer-written')
        printer_ui(child, desktop_events, lambda item: item['confirming'])
        browser.click_rect('#printer-accept')
        eventually(lambda: browser.evaluate("""(() => {
          return document.getElementById('printer-outcome').textContent.includes('確認できませんでした')
            && document.getElementById('printer-written').disabled
            && document.getElementById('printer-cancel').disabled;
        })()"""))
        browser.evaluate("""(() => {
          const jobs = document.getElementById('printer-jobs');
          for (const selected of ['1', '2']) {
            jobs.value = selected;
            jobs.dispatchEvent(new Event('change'));
          }
        })()""")
        assert browser.evaluate("""(() => {
          return document.getElementById('printer-details').textContent.includes('確認できませんでした')
            && document.getElementById('printer-written').disabled
            && document.getElementById('printer-cancel').disabled;
        })()""")
        assert host_events.empty(), 'the unconfirmed job had an EOJ response'
        browser.click_rect('#terminal-close')
    else:
        browser.key('Tab', 'Shift_L')
        browser.key('Return')
    event(host_events, 'closed')
    printer_ui(child, desktop_events,
               lambda item: not item['visible'] and not item['preview'] and item['focused'] == 'terminal-selection')
    return saved_name


def verify_printer_hpt(browser, child, origin, port, host_events, desktop_events, windows, downloads):
    admin_cookie = configure_accounts(origin, port, printer=True, printer_hpt=True)
    ui_role(child, desktop_events, 'guest', 0)
    browser.sign_in('testadmin', SYNTHETIC_PASSWORD)
    ui_role(child, desktop_events, 'administrator', 2)
    browser.open_saved(True)
    event(host_events, 'report1')
    received = printer_ui(child, desktop_events, lambda item: item['visible'] and item['jobs'] == 1)
    assert not received['preview'] and not received['canPrint'], 'HPT showed an SCS preview before selection'
    if windows:
        browser.evaluate("document.getElementById('printer-jobs').focus()")
        browser.key('ArrowDown', 'ArrowDown', 40)
        browser.key('Tab', 'Tab', 9)
    else:
        if received['focused'] != 'printer-jobs':
            browser.key('Tab')
        browser.key('Down')
        browser.key('Tab')
    dl_state = printer_ui(child, desktop_events, lambda item: item['focused'] == 'printer-download')
    actual_file_path = dl_state['downloadPath']
    assert not dl_state['preview'] and not dl_state['canPrint'], 'HPT enabled preview or print'
    assert re.fullmatch(r'/api/printers/[A-Za-z0-9_-]+/jobs/1/file', actual_file_path), f'unexpected path: {actual_file_path}'
    if windows:
        browser.click_rect('#printer-download')
    else:
        browser.key('Return')
    expected_file = downloads / 'ts5250-report-1.prn'

    def received_hpt():
        if not expected_file.is_file():
            return None
        try:
            body = expected_file.read_bytes()
        except OSError:
            return None
        return expected_file if body == HPT_PAYLOAD_1 else None

    saved = eventually(received_hpt)
    assert host_events.empty(), 'downloading HPT sent an EOJ decision'
    if windows:
        browser.click_rect('#printer-written')
    else:
        browser.key('Tab')
        printer_ui(child, desktop_events, lambda item: item['focused'] == 'printer-written')
        browser.key('Return')
    printer_ui(child, desktop_events, lambda item: item['confirming'] and item['focused'] == 'printer-dismiss')
    if windows:
        browser.key('Escape', 'Escape', 27)
    else:
        browser.key('Escape')
    printer_ui(child, desktop_events, lambda item: not item['confirming'] and item['focused'] == 'printer-written')
    assert host_events.empty(), 'Escape released the HPT EOJ decision'
    if windows:
        browser.click_rect('#printer-written')
    else:
        browser.key('Return')
    printer_ui(child, desktop_events, lambda item: item['confirming'])
    if windows:
        browser.click_rect('#printer-accept')
    else:
        browser.key('Tab')
        browser.key('Return')
    event(host_events, 'written decision')
    responded = printer_ui(child, desktop_events, lambda item: item['sent'] and item['focused'] == 'printer-jobs')
    event(host_events, 'report2')
    if responded['jobs'] != 2:
        printer_ui(child, desktop_events, lambda item: item['jobs'] == 2)
    if windows:
        browser.evaluate("""(() => {
          const jobs = document.getElementById('printer-jobs');
          jobs.value = '2';
          jobs.dispatchEvent(new Event('change'));
        })()""")
        browser.click_rect('#printer-cancel')
    else:
        browser.key('Down')
        browser.key('Tab')
        printer_ui(child, desktop_events, lambda item: item['focused'] == 'printer-download')
        browser.key('Tab')
        printer_ui(child, desktop_events, lambda item: item['focused'] == 'printer-written')
        browser.key('Tab')
        cancel_state = printer_ui(child, desktop_events, lambda item: item['focused'] == 'printer-cancel')
        assert not cancel_state['preview'] and not cancel_state['canPrint'], 'second HPT enabled preview or print'
        browser.key('Return')
    printer_ui(child, desktop_events, lambda item: item['confirming'] and item['focused'] == 'printer-dismiss')
    if windows:
        browser.click_rect('#printer-accept')
    else:
        browser.key('Tab')
        browser.key('Return')
    event(host_events, 'cancel decision')
    printer_ui(child, desktop_events, lambda item: item['sent'] and item['focused'] == 'printer-jobs')
    if windows:
        browser.click_rect('#terminal-close')
    else:
        browser.key('Tab', 'Shift_L')
        browser.key('Return')
    event(host_events, 'closed')
    printer_ui(child, desktop_events,
               lambda item: not item['visible'] and not item['preview'] and item['jobs'] == 0
               and item['downloadPath'] == '' and item['focused'] == 'terminal-selection')
    try:
        urllib.request.urlopen(urllib.request.Request(
            origin.rstrip('/') + actual_file_path,
            headers={'Origin': origin.rstrip('/'), 'Cookie': admin_cookie},
        ), timeout=LIMIT)
        raise AssertionError('closed HPT handle file request succeeded while authenticated')
    except urllib.error.HTTPError as error:
        assert error.code == 404, f'expected 404 for closed HPT handle, got {error.code}'
    if windows:
        browser.log_out()
    else:
        browser.key('Tab', 'Shift_L')
        browser.key('Return')
    ui_role(child, desktop_events, 'guest', 0)
    try:
        urllib.request.urlopen(urllib.request.Request(
            origin.rstrip('/') + actual_file_path,
            headers={'Origin': origin.rstrip('/')},
        ), timeout=LIMIT)
        raise AssertionError('unauthenticated HPT file request succeeded after logout')
    except urllib.error.HTTPError as error:
        assert error.code == 401, f'expected 401 after logout, got {error.code}'
    return saved.name


def verify_associated_failure(browser, child, origin, display_port, printer_port, host_events,
                              printer_events, desktop_events, windows):
    configure_accounts(origin, display_port, associated_port=printer_port)
    ui_role(child, desktop_events, 'guest', 0)
    browser.sign_in('testadmin', SYNTHETIC_PASSWORD)
    ui_role(child, desktop_events, 'administrator', 3)
    for index, (expected_printer_event, expected_notice) in enumerate([
        ('printer-failed-closed', 'failed'),
        ('printer-timeout-closed', 'timeout'),
    ]):
        browser.open_saved(True if windows else index == 0)
        event(printer_events, expected_printer_event)
        enter_and_read(browser, host_events, 'standard', windows)
        association_ui(child, desktop_events, terminal=True, available=False,
                       focused=True, notice=expected_notice)
        event(host_events, 'reply')
        browser.disconnect()
        event(host_events, 'closed')
        if windows:
            eventually(lambda: browser.evaluate("!document.getElementById('terminal-open-saved').disabled"))
    if windows:
        browser.log_out()
    else:
        browser.key('Tab', 'Shift_L')
        browser.key('Return')
    ui_role(child, desktop_events, 'guest', 0)


def verify_associated(browser, child, origin, display_port, printer_port, host_events,
                      printer_events, desktop_events, windows):
    configure_accounts(origin, display_port, associated_port=printer_port)
    ui_role(child, desktop_events, 'guest', 0)
    browser.sign_in('testadmin', SYNTHETIC_PASSWORD)
    ui_role(child, desktop_events, 'administrator', 3)
    browser.open_saved(False)
    enter_and_read(browser, host_events, 'standard', windows)
    association_ui(child, desktop_events, terminal=True, available=False)
    event(host_events, 'reply')
    browser.disconnect()
    event(host_events, 'closed')
    if windows:
        eventually(lambda: browser.evaluate("!document.getElementById('terminal-open-saved').disabled"))

    browser.open_saved(True)
    event(host_events, 'screen')
    event(printer_events, 'report')
    association_ui(child, desktop_events, terminal=True, available=True, focused=True)
    eventually(lambda: browser.screen_ready('STANDARD'))
    assert browser.masked()

    def show_report():
        if windows:
            browser.click_rect('#terminal-associated-printer')
        else:
            browser.key('F6', 'Control_L')
            browser.key('Tab')
            browser.key('Tab')
            browser.key('Return')
        received = printer_ui(child, desktop_events, lambda item: item['visible'] and item['jobs'] == 1)
        if windows:
            browser.evaluate("document.getElementById('printer-jobs').focus()")
            browser.key('ArrowDown', 'ArrowDown', 40)
        else:
            if received['focused'] != 'printer-jobs':
                browser.key('Tab')  # return to terminal
                browser.key('Tab')  # jobs
            browser.key('Down')
        printer_ui(child, desktop_events, lambda item: item['preview'] and item['canPrint'])

    if windows:
        # Release the real input response only after attempting to open the reports.
        browser.evaluate("""(() => {
          const fetchOriginal = window.fetch;
          window.fetch = async (path, options) => {
            if (options?.method !== 'POST' || !String(path).endsWith('/input'))
              return fetchOriginal(path, options);
            window.fetch = fetchOriginal;
            const reply = await fetchOriginal(path, options);
            const {applied, outcome} = await reply.clone().json();
            window.fixtureInputReceipt = {status:reply.status, applied, outcome};
            return new Promise(resolve => { window.releaseFixtureInput = () => resolve(reply); });
          };
        })()""")
        browser.enter('Q')
        eventually(lambda: browser.evaluate("Boolean(window.releaseFixtureInput)"))
        receipt = browser.evaluate("window.fixtureInputReceipt")
        assert receipt == {'status': 200, 'applied': 1, 'outcome': 'accepted'}, receipt
        assert browser.evaluate("document.getElementById('terminal-associated-printer').disabled")
        browser.click_rect('#terminal-associated-printer')
        assert browser.evaluate("document.getElementById('printer-view').hidden")
        browser.evaluate("window.releaseFixtureInput(); delete window.releaseFixtureInput; delete window.fixtureInputReceipt;")
        eventually(lambda: browser.evaluate("!document.getElementById('terminal-associated-printer').disabled"))
        eventually(lambda: browser.evaluate("document.getElementById('terminal-text').textContent.split('\\n')[3]?.[9] === 'Q'"))
    show_report()
    assert host_events.empty(), 'switching panes sent a display key'
    if windows:
        browser.click_rect('#terminal-return-from-printer')
    else:
        browser.key('Tab', 'Shift_L')
        browser.key('Return')
    association_ui(child, desktop_events, terminal=True, printer=False, focused=True, cleared=True)
    if windows:
        assert browser.evaluate("document.getElementById('terminal-text').textContent.split('\\n')[3]?.[9] === 'Q'")
        browser.key('Enter', 'Enter', 13)
    else:
        browser.enter('Q')
        browser.key('Return')
    event(host_events, 'reply')
    show_report()
    if windows:
        original, = [cookie for cookie in browser.command('Network.getCookies', urls=[origin])['cookies']
                     if cookie['name'].startswith('ts5250_session_')]
        credentials = json.dumps({'id': 'testadmin', 'password': SYNTHETIC_PASSWORD})
        replacement = browser.command('Runtime.evaluate', expression=f"""
          fetch('/api/access/sessions', {{
            method:'POST', headers:{{'Content-Type':'application/json'}},
            body:JSON.stringify({credentials})
          }}).then(reply => reply.status)
        """, awaitPromise=True, returnByValue=True)
        assert replacement['result']['value'] == 201
        association_ui(child, desktop_events, terminal=True, printer=False, cleared=True,
                       available=False, signedOut=False, focused=True)
        assert host_events.empty() and printer_events.empty(), 'replacement grant closed the original session'
        assert browser.command('Network.setCookie', name=original['name'], value=original['value'],
                               url=origin, httpOnly=True, sameSite=original['sameSite'])['success']
        association_ui(child, desktop_events, terminal=True, available=True, focused=True)
        show_report()
        browser.log_out()
    else:
        for _ in range(4):  # jobs, return, disconnect, saved selection, logout
            browser.key('Tab', 'Shift_L')
        browser.key('Return')
    event(host_events, 'closed')
    event(printer_events, 'closed')
    association_ui(child, desktop_events, terminal=False, printer=False, cleared=True,
                   available=False, signedOut=True)


def verify_vue(browser, child, origin, port, host_events, desktop_events, windows):
    """Use original Vue controls and trusted events; the synthetic peer independently checks AID bytes."""
    configure_accounts(origin, port)
    latest = None

    def state(role=None, phases=None, focus=None, fields=None):
        nonlocal latest
        while not desktop_events.empty():
            item = desktop_events.get_nowait()
            if item.get('event') == 'vue-ui':
                latest = item
            assert item.get('event') != 'webview-timeout'
        assert child.poll() is None, 'native Vue window closed unexpectedly'
        if not latest or not latest['focused']:
            return None
        if role is not None and latest['role'] != role:
            return None
        if phases is not None and latest['phase'] not in phases:
            return None
        if focus is not None and latest['focus'] != focus:
            return None
        if fields is not None and latest['fields'] != fields:
            return None
        return latest

    def click(name, role, phases):
        stable = None
        since = time.monotonic()
        def settled_control():
            nonlocal stable, since
            observed = state(role, phases)
            signature = None if observed is None else (observed['phase'], observed['controls'][name], observed['viewport'])
            if signature is None or signature != stable:
                stable, since = signature, time.monotonic()
                return None
            return observed if signature[1] is not None and time.monotonic() - since >= 0.2 else None
        observed = eventually(settled_control)
        rectangle = observed['controls'][name]
        assert rectangle is not None, f'native Vue control {name} was unavailable'
        if name == 'field':
            # Place the caret at the visible input's leading edge. Home is a
            # host AID when the original editor is already at the home position.
            rectangle = [rectangle[0], rectangle[1], min(rectangle[2], 1), rectangle[3]]
        if windows:
            left, top, width, height = rectangle
            x, y = left + width / 2, top + height / 2
            browser.command('Input.dispatchMouseEvent', type='mousePressed', x=x, y=y, button='left', clickCount=1)
            browser.command('Input.dispatchMouseEvent', type='mouseReleased', x=x, y=y, button='left', clickCount=1)
        else:
            browser.click_vue(rectangle, observed['viewport'])

    def enter():
        if windows:
            browser.key('Enter', 'Enter', 13)
        else:
            browser.key('Return')

    for role, username in [('administrator', 'testadmin'), ('user', 'testuser')]:
        click('user', 'guest', ('signin',))
        eventually(lambda: state('guest', ('signin',), 'user'))
        browser.enter(username)
        click('password', 'guest', ('signin',))
        eventually(lambda: state('guest', ('signin',), 'password'))
        browser.enter(SYNTHETIC_PASSWORD)
        enter()
        expected_choices = 2 if role == 'administrator' else 1
        def saved_choices():
            observed = state(role, ('systems', 'launcher'))
            return observed if observed and observed['choices'] == expected_choices else None
        observed = eventually(saved_choices)
        if observed['phase'] == 'systems':
            click('choice', role, ('systems',))
            eventually(lambda: state(role, ('launcher',)))
        if role == 'user':
            click('add', role, ('launcher',))
            eventually(lambda: state(role, ('launcher',)) and latest['controls']['edit_name'])
            click('edit_name', role, ('launcher',))
            eventually(lambda: state(role, ('launcher',), 'edit_name'))
            browser.enter('Extra5250')
            click('save', role, ('launcher',))
            eventually(lambda: state(role, ('launcher',)) and latest['choices'] == 2)
        click('choice', role, ('launcher',))
        try:
            event(host_events, 'screen')
        except queue.Empty:
            state()
            raise AssertionError(f'Vue saved connection did not reach the peer: role={role}, state={latest}') from None
        observed = eventually(lambda: state(role, ('terminal',), fields=2))
        assert observed['rows'] == 24
        click('field', role, ('terminal',))
        eventually(lambda: state(role, ('terminal',), 'field', 2))
        browser.enter('12' if role == 'user' else 'Q')
        if role == 'user':
            if windows:
                browser.key('Enter', 'Enter', 13, modifiers=2)
            else:
                browser.key('Return', 'Control_L')
        enter()
        event(host_events, 'reply')
        click('close', role, ('terminal',))
        event(host_events, 'closed')
        eventually(lambda: state(role, ('launcher', 'systems'), fields=0))
        click('account', role, ('launcher', 'systems'))
        eventually(lambda: state(role, ('launcher', 'systems'), 'account'))
        # The popover adds a new control; wait for its measured visible rectangle.
        eventually(lambda: state(role, ('launcher', 'systems')) and latest['controls']['logout'])
        click('logout', role, ('launcher', 'systems'))
        eventually(lambda: state('guest', ('signin',), fields=0))
    return {'engine': 'webview2' if windows else 'webkitgtk', 'original_vue': True,
            'node_tools_removed_from_path': True, 'native_signin_two_roles': True,
            'saved_selection': True, 'trusted_text_and_enter': True,
            'single_aid_and_hidden_retention_wire': True, 'field_exit_right_zero_wire': True, 'tab_disconnect': True,
            'gui_settings_create': True, 'logout_returns_to_signin': True}


def check(binary, web, profile, display_name, scrollbars, account_binary=None, multiprotocol=False,
          printer=False, printer_io=False, printer_download=False, associated=False, vue=False,
          printer_hpt=False, associated_failure=False):
    env = {key: value for key, value in os.environ.items() if
           not any(word in key.upper() for word in ('TS5250_STATE_KEY', 'AS400', 'PUB400', 'SECRET'))}
    windows = sys.platform == 'win32'
    with tempfile.TemporaryDirectory(prefix='ts5250-webview-smoke-') as temp:
        env['PATH'] = str(Path(env['SYSTEMROOT']) / 'System32') if windows else temp
        assert all(shutil.which(tool, path=env['PATH']) is None for tool in ('node', 'npm', 'npx'))
        debug_port = None
        downloads = None
        if printer_io or printer_download or printer_hpt:
            if not windows:
                downloads = Path(temp) / 'downloads'
                downloads.mkdir()
            env['LC_ALL'] = 'C.UTF-8'
            if not windows:
                user_config = Path(temp) / 'xdg-config'
                user_config.mkdir()
                (user_config / 'user-dirs.dirs').write_text(
                    f'XDG_DOWNLOAD_DIR="{downloads}"\n', encoding='utf8')
                env['XDG_CONFIG_HOME'] = str(user_config)
        if not windows:
            env.update(DISPLAY=display_name, GDK_BACKEND='x11', LIBGL_ALWAYS_SOFTWARE='1',
                       WEBKIT_DISABLE_DMABUF_RENDERER='1')
            env.pop('WAYLAND_DISPLAY', None)
        if windows:
            with socket.socket() as reservation:
                reservation.bind(('127.0.0.1', 0))
                debug_port = reservation.getsockname()[1]
            env['WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS'] = (
                f'--remote-debugging-port={debug_port} --remote-debugging-address=127.0.0.1')
            env['WEBVIEW2_USER_DATA_FOLDER'] = str(Path(temp) / 'browser')
        startup = []
        if account_binary:
            state = str(Path(temp) / 'state')
            bootstrap = subprocess.run(
                [str(account_binary), 'account-init', '--state-dir', state, '--user', 'testadmin'],
                input=(SYNTHETIC_PASSWORD + '\n').encode('ascii'), capture_output=True, env=env, timeout=LIMIT,
            )
            assert bootstrap.returncode == 0 and not bootstrap.stdout
            if (printer_io or printer_download or printer_hpt) and windows:
                downloads = Path(state) / 'downloads'
                downloads.mkdir()
            startup = ['--accounts', '--state-dir', state]
        with socket.socket() as listener, (socket.socket() if (associated or associated_failure) else nullcontext()) as printer_listener:
            listener.bind(('127.0.0.1', 0))
            listener.listen(1)
            listener.settimeout(3 * LIMIT)
            host_events = queue.Queue()
            printer_events = queue.Queue()
            if printer_listener is not None:
                printer_listener.bind(('127.0.0.1', 0))
                printer_listener.listen(1)
                printer_listener.settimeout(3 * LIMIT)
                target = associated_failure_printer_host if associated_failure else associated_printer_host
                threading.Thread(target=target, args=(printer_listener, printer_events),
                                 daemon=True).start()
            restored = threading.Event() if scrollbars else None
            def host_cases():
                if associated_failure:
                    for _ in range(2):
                        host(listener, host_events, profile, restored, saved=True, associated_device=b'')
                    return
                if associated:
                    host(listener, host_events, profile, restored, saved=True)
                    host(listener, host_events, profile, restored, saved=True, associated_device=b'REPORT1')
                    return
                if printer:
                    if printer_hpt:
                        printer_hpt_host(listener, host_events)
                    else:
                        printer_host(listener, host_events, windows)
                    return
                if multiprotocol:
                    for protocol in ('tn3270', 'vt') * 2:
                        multiprotocol_host(listener, host_events, protocol)
                    return
                for index in range(2 if account_binary else 1):
                    host(listener, host_events, profile, restored, bool(account_binary), vue_numeric=vue and index == 1)
            threading.Thread(target=host_cases, daemon=True).start()
            with subprocess.Popen([str(binary), '--web-root', str(web), '--smoke-test', *startup],
                                  stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
                                  text=True, encoding='utf-8', env=env) as child:
                browser = None
                try:
                    desktop_events = queue.Queue()
                    threading.Thread(target=consume, args=(child.stdout, desktop_events), daemon=True).start()
                    origin = wait_desktop(child, desktop_events, vue)
                    browser = WebView2(debug_port, origin) if windows else X11(display_name, child.pid)
                    if vue:
                        return verify_vue(browser, child, origin, listener.getsockname()[1], host_events, desktop_events, windows)
                    if associated_failure:
                        verify_associated_failure(browser, child, origin, listener.getsockname()[1],
                                                  printer_listener.getsockname()[1], host_events,
                                                  printer_events, desktop_events, windows)
                        return {'engine': 'webview2' if windows else 'webkitgtk',
                                'node_tools_removed_from_path': True,
                                'associated_failed_fallback_display_and_notice': True,
                                'associated_timeout_fallback_display_and_notice': True,
                                'no_ibmassocprt_wire': True,
                                'keyboard_aid_and_disconnect': True}
                    if associated:
                        verify_associated(browser, child, origin, listener.getsockname()[1],
                                          printer_listener.getsockname()[1], host_events, printer_events,
                                          desktop_events, windows)
                        return {'engine': 'webview2' if windows else 'webkitgtk',
                                'node_tools_removed_from_path': True, 'associated_printer_wire': True,
                                'preview_switch_and_input_focus': True, 'logout_releases_both': True,
                                'delayed_input_blocks_switch': windows,
                                'replacement_grant_preserves_display': windows}
                    if printer:
                        if printer_hpt:
                            saved_name = verify_printer_hpt(
                                browser, child, origin, listener.getsockname()[1], host_events,
                                desktop_events, windows, downloads)
                            return {'engine': 'webview2' if windows else 'webkitgtk',
                                    'node_tools_removed_from_path': True, 'printer_hpt_no_preview': True,
                                    'printer_hpt_file_saved': saved_name == 'ts5250-report-1.prn',
                                    'printer_hpt_bytes_exact': True,
                                    'printer_hpt_written_and_cancel_wire': True,
                                    'printer_hpt_disconnect_and_logout_cleared': True,
                                    'fixture_filename': saved_name}
                        saved_name = verify_printer(
                            browser, child, origin, listener.getsockname()[1], host_events,
                            desktop_events, windows, downloads, printer_io)
                        return {'engine': 'webview2' if windows else 'webkitgtk',
                                'node_tools_removed_from_path': True, 'printer_preview': True,
                                'printer_confirmation_escape_and_focus': True,
                                'printer_confirmation_wire': True, 'printer_disconnect': True,
                                'printer_file_saved': saved_name is not None, 'printer_dialog_cancelled': printer_io,
                                'fixture_filename': saved_name}
                    if multiprotocol:
                        verify_multiprotocol(browser, child, origin, listener.getsockname()[1], host_events,
                                             desktop_events, windows, display_name)
                        return {'engine': 'webview2' if windows else 'webkitgtk',
                                'node_tools_removed_from_path': True, 'mixed_saved_roles': 2,
                                'tn3270_aid_and_mask': True, 'vt_ordered_keys': True,
                                'vt_paste': 'webview_event' if windows else 'x11_clipboard',
                                'vt_resize_and_active_logout': True, 'composition_mask': windows}
                    if account_binary:
                        verify_accounts(browser, child, origin, listener.getsockname()[1], host_events, desktop_events, windows)
                        return {'profile': profile, 'engine': 'webview2' if windows else 'webkitgtk',
                                'node_tools_removed_from_path': True, 'host_query': True, 'keyboard_read': True,
                                'masked': True, 'account_roles': True, 'active_logout': True,
                                'composition_mask': windows, 'user_owned_session': True}
                    browser.open(listener.getsockname()[1], profile, profile == 'enhanced' and not scrollbars)
                    enter_and_read(browser, host_events, profile, windows)
                    if profile == 'enhanced':
                        event(host_events, 'pointer')
                        try:
                            eventually(lambda: browser.screen_ready('POINTER'))
                        except AssertionError:
                            details = getattr(browser, 'drawing', None)
                            if details is None and not host_events.empty():
                                result = host_events.get_nowait()
                                if isinstance(result, Exception) and not isinstance(result, TimeoutError):
                                    raise result
                            raise AssertionError(f'extended drawing probe: {details}') from None
                        time.sleep(0.2)
                        if scrollbars:
                            browser.mouse([(175, 170), (-5, 170), (175, 170)])
                            time.sleep(0.5)
                            assert host_events.empty(), 'a cancelled pointer sent an AID'
                        browser.mouse([(175, 170)])
                        if scrollbars:
                            event(host_events, 'scrollbars')
                            thumb = (205, 150)
                            eventually(lambda: browser.has_color(thumb, 0x80a6bc)
                                       and browser.has_color((22, 182), 0x233b48))
                            browser.mouse([(795, 170), (35, 190)])
                            event(host_events, 'unpainted')
                            eventually(lambda: browser.has_color(thumb, 0x0b151d))
                            browser.mouse([thumb])
                            eventually(lambda: browser.has_color(thumb, 0x80a6bc))
                            restored.set()
                    event(host_events, 'reply')
                    browser.disconnect()
                    event(host_events, 'closed')
                    return {'profile': profile, 'engine': 'webview2' if windows else 'webkitgtk',
                            'node_tools_removed_from_path': True, 'host_query': True, 'keyboard_read': True, 'masked': True,
                            'pointer_aid': profile == 'enhanced', 'extended_draw': profile == 'enhanced',
                            'composition_mask': windows, 'disconnect': True, 'scrollbars': scrollbars,
                            'dds_over_bar': profile == 'enhanced', 'account_roles': bool(account_binary)}
                finally:
                    if browser is not None:
                        browser.close()
                    stop_desktop(child, windows)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', type=Path, required=True)
    parser.add_argument('--web-root', type=Path, default=ROOT / 'web')
    parser.add_argument('--profile', choices=('standard', 'enhanced', 'both'), default='both')
    parser.add_argument('--scrollbars', action='store_true', help='exercise the enhanced 80-column pointer and scrollbar path')
    parser.add_argument('--xvfb', default=shutil.which('Xvfb'))
    parser.add_argument('--account-server', type=Path, help='exercise native account sign-in and saved connection selection')
    parser.add_argument('--vue', action='store_true', help='exercise the reused Vue login, saved terminal, edit and close path')
    parser.add_argument('--multiprotocol', action='store_true', help='exercise native 3270 and VT in both roles')
    parser.add_argument('--printer', action='store_true', help='exercise the saved native printer pane')
    parser.add_argument('--associated-printer', action='store_true', help='switch between a saved display and its reports')
    parser.add_argument('--associated-failure', action='store_true', help='verify ACS fallback display and notice on associated printer failure and timeout')
    parser.add_argument('--printer-io', action='store_true', help='also save a fixture and cancel system printing')
    parser.add_argument('--printer-download-only', action='store_true',
                        help='save a fixture without opening native system printing')
    parser.add_argument('--printer-hpt', action='store_true',
                        help='exercise HPT (*HP4) opaque file download, explicit written/cancel EOJ, and close/logout clearing')
    args = parser.parse_args()
    if args.vue and (not args.account_server or args.multiprotocol or args.printer or args.associated_printer or args.associated_failure or args.scrollbars):
        parser.error('--vue requires its own basic --account-server run')
    if args.multiprotocol and not args.account_server:
        parser.error('--multiprotocol requires --account-server')
    if args.printer and (not args.account_server or args.multiprotocol):
        parser.error('--printer requires --account-server and its own run')
    if args.associated_printer and (not args.account_server or args.printer or args.multiprotocol or args.associated_failure):
        parser.error('--associated-printer requires --account-server and its own run')
    if args.associated_failure and (not args.account_server or args.printer or args.multiprotocol or args.associated_printer):
        parser.error('--associated-failure requires --account-server and its own run')
    if (args.printer_io or args.printer_download_only or args.printer_hpt) and not args.printer:
        parser.error('printer file tests require --printer')
    if sum(bool(flag) for flag in (args.printer_io, args.printer_download_only, args.printer_hpt)) > 1:
        parser.error('choose one printer file test mode')
    if sys.platform.startswith('linux') and not args.xvfb:
        parser.error('specify Xvfb with --xvfb')
    if args.account_server and args.scrollbars:
        parser.error('the account probe uses the standard saved profile')
    options = ('standard',) if args.account_server else ('enhanced',) if args.scrollbars else (
        ('standard', 'enhanced') if args.profile == 'both' else (args.profile,))
    with display_server(args.xvfb) as display_name:
        for profile in options:
            for _ in range(1 if args.vue else 2):
                result = check(args.binary.resolve(), args.web_root.resolve(), profile, display_name, args.scrollbars,
                               args.account_server.resolve() if args.account_server else None,
                               args.multiprotocol, args.printer, args.printer_io, args.printer_download_only,
                               args.associated_printer, args.vue, args.printer_hpt, args.associated_failure)
                print(json.dumps(result), flush=True)


if __name__ == '__main__':
    main()
