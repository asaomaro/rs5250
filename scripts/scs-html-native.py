#!/usr/bin/env python3
"""GTK/WebKitの所有windowで共通SCS検証を実行する。製品/Node/利用者profileへ依存しない。"""
import argparse
import ctypes
import ctypes.util
import json
import math
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import time


class ProbeFailure(Exception):
    """外部の例外文言やHTMLを固定JSONへ混ぜないための識別子。"""


class Parser(argparse.ArgumentParser):
    def error(self, message):
        raise ProbeFailure('arguments')


def validate_manifest(value):
    """実行集合と期待stepを単一manifestから取り、検査後はimmutableに保持する。"""
    if type(value) is not dict or set(value) != {'version', 'cases'} or type(value['version']) is not int or value['version'] != 1:
        raise ProbeFailure('manifest_shape')
    cases = value['cases']
    if type(cases) is not list or not 1 <= len(cases) <= 32:
        raise ProbeFailure('manifest_cases')
    result = []
    for case in cases:
        if type(case) is not dict or set(case) != {'name', 'expectedSteps'}:
            raise ProbeFailure('manifest_case')
        name, steps = case['name'], case['expectedSteps']
        if type(name) is not str or not re.fullmatch('[a-z][a-z0-9-]{0,31}', name) or name in [entry[0] for entry in result]:
            raise ProbeFailure('manifest_name')
        if type(steps) is not int or not 1 <= steps <= 512:
            raise ProbeFailure('manifest_steps')
        result.append((name, steps))
    return tuple(result)


def manifest_object(cases):
    """immutable集合をWebView注入用のJSON構造へ変換する。"""
    return {'version': 1, 'cases': [{'name': name, 'expectedSteps': steps} for name, steps in cases]}


def validate_results(cases, results):
    """省略・重複・順序違い・step不足を成功結果として返さない。"""
    if type(results) is not list or len(results) != len(cases):
        raise ProbeFailure('case_coverage')
    for (name, steps), result in zip(cases, results):
        if type(result) is not dict or result.get('ok') is not True or result.get('kind') != name or type(result.get('steps')) is not int or result['steps'] != steps or type(result.get('fontCandidates')) is not int or result['fontCandidates'] != 7:
            raise ProbeFailure('case_coverage')


def unique_json_object(pairs):
    """JSON parserの上書きで重複キーを隠さない。"""
    result = {}
    for key, value in pairs:
        if key in result:
            raise ProbeFailure('manifest_duplicate_key')
        result[key] = value
    return result


def native_dependencies():
    """importとlib解決を先に終え、WebKit子の生成前に環境を限定できるようにする。"""
    global Gtk, Gdk, GdkX11, WebKit2, GLib
    try:
        import gi
        gi.require_version('Gtk', '3.0')
        gi.require_version('GdkX11', '3.0')
        gi.require_version('WebKit2', '4.1')
        from gi.repository import Gtk, Gdk, GdkX11, WebKit2, GLib
        x11 = ctypes.CDLL(ctypes.util.find_library('X11'))
        xtst = ctypes.CDLL(ctypes.util.find_library('Xtst'))
    except Exception:
        raise ProbeFailure('dependencies') from None
    return X11(x11, xtst)


class X11:
    """XTestだけでtrusted key/click/wheelを送る。DOMイベントを合成しない。"""
    def __init__(self, library, xtst):
        self.lib, self.xtst, self.display = library, xtst, None
        specs = {
            'XOpenDisplay': ([ctypes.c_char_p], ctypes.c_void_p),
            'XCloseDisplay': ([ctypes.c_void_p], ctypes.c_int),
            'XKeysymToKeycode': ([ctypes.c_void_p, ctypes.c_ulong], ctypes.c_ubyte),
            'XSetInputFocus': ([ctypes.c_void_p, ctypes.c_ulong, ctypes.c_int, ctypes.c_ulong], ctypes.c_int),
            'XRaiseWindow': ([ctypes.c_void_p, ctypes.c_ulong], ctypes.c_int),
            'XFlush': ([ctypes.c_void_p], ctypes.c_int),
            'XDefaultScreen': ([ctypes.c_void_p], ctypes.c_int),
            'XDefaultRootWindow': ([ctypes.c_void_p], ctypes.c_ulong),
            'XTranslateCoordinates': ([ctypes.c_void_p, ctypes.c_ulong, ctypes.c_ulong, ctypes.c_int, ctypes.c_int, ctypes.POINTER(ctypes.c_int), ctypes.POINTER(ctypes.c_int), ctypes.POINTER(ctypes.c_ulong)], ctypes.c_int),
        }
        for name, (arguments, result) in specs.items():
            function = getattr(library, name)
            function.argtypes, function.restype = arguments, result
        for name in ['XTestFakeKeyEvent', 'XTestFakeButtonEvent']:
            function = getattr(xtst, name)
            function.argtypes = [ctypes.c_void_p, ctypes.c_uint, ctypes.c_int, ctypes.c_ulong]
            function.restype = ctypes.c_int
        xtst.XTestFakeMotionEvent.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_ulong]
        xtst.XTestFakeMotionEvent.restype = ctypes.c_int

    def open(self):
        self.display = self.lib.XOpenDisplay(None)
        if not self.display:
            raise ProbeFailure('display')

    def close(self):
        if self.display:
            self.lib.XCloseDisplay(self.display)
            self.display = None

    def focus(self, window):
        xid = GdkX11.X11Window.get_xid(window.get_window())
        self.lib.XRaiseWindow(self.display, xid)
        self.lib.XSetInputFocus(self.display, xid, 2, 0)
        self.lib.XFlush(self.display)

    def dispatch(self, view, action):
        kind = action.get('kind')
        if kind == 'none':
            return
        if kind == 'key':
            symbols = {'Space': 0x20, 'Tab': 0xff09, 'ArrowRight': 0xff53}
            if action.get('key') not in symbols:
                raise ProbeFailure('key_protocol')
            code = self.lib.XKeysymToKeycode(self.display, symbols[action['key']])
            if not code:
                raise ProbeFailure('key_mapping')
            for pressed in (1, 0):
                if not self.xtst.XTestFakeKeyEvent(self.display, code, pressed, 0):
                    raise ProbeFailure('key_dispatch')
        elif kind in ('click', 'wheel'):
            x, y = action.get('x'), action.get('y')
            if any(isinstance(n, bool) or not isinstance(n, (int, float)) or not math.isfinite(n) for n in (x, y)):
                raise ProbeFailure('pointer_protocol')
            if not 0 <= x < view.get_allocated_width() or not 0 <= y < view.get_allocated_height():
                raise ProbeFailure('pointer_bounds')
            origin_x, origin_y, child = ctypes.c_int(), ctypes.c_int(), ctypes.c_ulong()
            xid = GdkX11.X11Window.get_xid(view.get_window())
            if not self.lib.XTranslateCoordinates(self.display, xid, self.lib.XDefaultRootWindow(self.display), 0, 0, ctypes.byref(origin_x), ctypes.byref(origin_y), ctypes.byref(child)):
                raise ProbeFailure('pointer_origin')
            scale = view.get_scale_factor()
            if not self.xtst.XTestFakeMotionEvent(self.display, self.lib.XDefaultScreen(self.display), origin_x.value + round(x * scale), origin_y.value + round(y * scale), 0):
                raise ProbeFailure('pointer_dispatch')
            if kind == 'click':
                buttons = [1]
            else:
                ticks = action.get('ticks')
                if isinstance(ticks, bool) or not isinstance(ticks, int) or not 1 <= ticks <= 256 or action.get('deltaX', 0) <= 0 or action.get('deltaY') != 0:
                    raise ProbeFailure('wheel_protocol')
                buttons = [7] * ticks
            for button in buttons:
                for pressed in (1, 0):
                    if not self.xtst.XTestFakeButtonEvent(self.display, button, pressed, 0):
                        raise ProbeFailure('pointer_dispatch')
        else:
            raise ProbeFailure('action_protocol')
        self.lib.XFlush(self.display)


def isolate_environment(work):
    """GUI接続に必要な変数だけを残し、WebKit子へ資格情報やNode PATHを渡さない。"""
    allowed = {'DISPLAY', 'XAUTHORITY', 'DBUS_SESSION_BUS_ADDRESS', 'XDG_RUNTIME_DIR', 'XDG_SESSION_TYPE', 'LANG', 'LC_ALL', 'WEBKIT_DISABLE_DMABUF_RENDERER', 'WEBKIT_DISABLE_COMPOSITING_MODE', 'LIBGL_ALWAYS_SOFTWARE'}
    environment = {name: value for name, value in os.environ.items() if name in allowed}
    environment.update(PATH='/no-node-runtime', GDK_BACKEND='x11', XDG_CACHE_HOME=str(work / 'cache'), XDG_CONFIG_HOME=str(work / 'config'), XDG_DATA_HOME=str(work / 'data'))
    os.environ.clear()
    os.environ.update(environment)


class NativeCase:
    """window/context/timerを所有し、失敗や期限でも閉じてから固定結果を返す。"""
    def __init__(self, native, html, shared, kind, expected_steps, deadline):
        self.native, self.html, self.shared, self.kind, self.deadline = native, html, shared, kind, deadline
        self.expected_steps = expected_steps
        self.stage, self.step, self.result, self.failure = 'load', -1, None, None
        self.finished, self.closing, self.loaded = False, False, False
        self.timer = None
        self.context = WebKit2.WebContext.new_ephemeral()
        self.view = WebKit2.WebView.new_with_context(self.context)
        self.window = Gtk.Window()
        self.window.set_default_size(900, 600)
        self.window.add(self.view)
        self.window.connect('destroy', self.destroyed)
        self.view.connect('load-changed', self.load_changed)
        self.view.connect('web-process-terminated', lambda *_: self.fail('web_process'))

    def fail(self, code):
        if not self.finished:
            self.failure = code if re.fullmatch('[a-z_]{1,64}', code) else 'native_failure'
            self.finished = True
            if Gtk.main_level():
                Gtk.main_quit()
        return False

    def destroyed(self, *_):
        if not self.closing:
            self.fail('window_closed')

    def later(self, delay, callback):
        def run():
            if not self.finished:
                try:
                    callback()
                except Exception:
                    self.fail('callback_failure')
            return False
        GLib.timeout_add(delay, run)

    def evaluate(self, expression, done):
        if self.finished:
            return
        # JSの独立assert識別子だけを受け、DOMや例外stackをログへ混ぜない。
        script = 'JSON.stringify((()=>{try{return {ok:true,value:(' + expression + ')}}catch(e){return {ok:false,check:/^[a-z_]{1,64}$/.test(e.message)?e.message:"browser_check"}}})())'
        def completed(view, task, *_):
            if self.finished:
                return
            try:
                response = json.loads(view.run_javascript_finish(task).get_js_value().to_string())
                if response.get('ok') is not True:
                    self.fail(response.get('check', 'browser_check'))
                else:
                    done(response.get('value'))
            except Exception:
                self.fail('javascript_result')
        self.view.run_javascript(script, None, completed, None)

    def focus_gate(self, done, attempt=0):
        self.stage = 'focus'
        def focused(value):
            if value is True:
                done()
            elif attempt >= 30:
                self.fail('document_focus')
            else:
                self.window.present_with_time(Gdk.CURRENT_TIME)
                self.window.get_window().focus(Gdk.CURRENT_TIME)
                self.view.grab_focus()
                self.native.focus(self.window)
                if self.step < 0 and attempt == 4:
                    # 連続native smoke後はraise/focusだけでWebViewがactivateしないことがある。
                    # 開始前の空白clickはsetupであり、initialize後の実action counterへ混ぜない。
                    # 途中stepではactive inputを壊すため実行しない。初期checked値は共通JSで検査する。
                    try:
                        self.native.dispatch(self.view, {'kind': 'click', 'x': 5, 'y': 5})
                    except ProbeFailure as error:
                        self.fail(str(error))
                        return
                self.later(75, lambda: self.focus_gate(done, attempt + 1))
        self.evaluate('document.hasFocus()', focused)

    def load_changed(self, view, event):
        if event != WebKit2.LoadEvent.FINISHED or self.finished:
            return
        if view.get_uri() != self.html.as_uri():
            return
        if self.loaded:
            self.fail('document_reloaded')
            return
        self.loaded = True
        self.later(250, lambda: self.focus_gate(self.initialize))

    def initialize(self):
        self.stage = 'initialize'
        expression = '(function(){' + self.shared + ';return window.__scsProbe.initialize(' + json.dumps(self.kind) + ');})()'
        def initialized(value):
            count = value.get('actionCount') if isinstance(value, dict) else None
            if isinstance(count, bool) or not isinstance(count, int) or count != self.expected_steps:
                self.fail('initialization_protocol')
            else:
                self.action_count = count
                self.step = 0
                self.advance()
        self.evaluate(expression, initialized)

    def advance(self):
        if self.step == self.action_count:
            self.stage = 'summary'
            self.focus_gate(lambda: self.evaluate('window.__scsProbe.summary()', self.complete))
        else:
            self.focus_gate(self.prepare)

    def prepare(self):
        self.stage = 'prepare'
        def prepared(action):
            try:
                if not isinstance(action, dict):
                    raise ProbeFailure('action_protocol')
                self.stage = 'dispatch'
                self.native.focus(self.window)
                self.native.dispatch(self.view, action)
                self.later(550 if action.get('kind') == 'wheel' else 200, lambda: self.focus_gate(self.verify))
            except ProbeFailure as error:
                self.fail(str(error))
            except Exception:
                self.fail('dispatch_failure')
        self.evaluate(f'window.__scsProbe.prepare({self.step})', prepared)

    def verify(self):
        self.stage = 'verify'
        def verified(value):
            if not isinstance(value, dict) or value.get('ok') is not True or value.get('index') != self.step:
                self.fail('verification_protocol')
            else:
                self.step += 1
                self.later(20, self.advance)
        self.evaluate(f'window.__scsProbe.verify({self.step})', verified)

    def complete(self, value):
        if not isinstance(value, dict) or value != {'ok': True, 'kind': self.kind, 'steps': self.expected_steps, 'fontCandidates': 7}:
            self.fail('summary_protocol')
        else:
            self.result, self.finished = value, True
            Gtk.main_quit()

    def run(self):
        remaining = self.deadline - time.monotonic()
        if remaining <= 0:
            raise ProbeFailure('deadline')
        def timeout():
            self.timer = None
            return self.fail('deadline')
        self.timer = GLib.timeout_add(max(1, int(remaining * 1000)), timeout)
        try:
            self.window.show_all()
            self.window.present_with_time(Gdk.CURRENT_TIME)
            self.view.load_uri(self.html.as_uri())
            Gtk.main()
        finally:
            self.finished, self.closing = True, True
            if self.timer is not None:
                GLib.source_remove(self.timer)
                self.timer = None
            self.view.stop_loading()
            self.window.destroy()
        if self.failure or self.result is None:
            raise ProbeFailure(self.failure or 'incomplete_case')
        return self.result


def main():
    parser = Parser(description=__doc__)
    parser.add_argument('--fixture-binary', required=True, type=Path)
    parser.add_argument('--probe-js', type=Path, default=Path(__file__).with_name('scs-html-native-probe.js'))
    parser.add_argument('--timeout', type=float, default=120)
    args = parser.parse_args()
    if not math.isfinite(args.timeout) or not 10 <= args.timeout <= 300:
        raise ProbeFailure('arguments')
    binary, shared_path = args.fixture_binary.resolve(strict=True), args.probe_js.resolve(strict=True)
    if not binary.is_file() or not os.access(binary, os.X_OK) or not shared_path.is_file():
        raise ProbeFailure('arguments')
    manifest_path = Path(__file__).with_name('scs-html-native-cases.json')
    if manifest_path.stat().st_size > 65536:
        raise ProbeFailure('manifest_size')
    manifest_text = manifest_path.read_text(encoding='utf8')
    # PS5.1と同じASCII schema: escape不要の名前だけを受ける。
    if '\\' in manifest_text:
        raise ProbeFailure('manifest_escape')
    cases = validate_manifest(json.loads(manifest_text, object_pairs_hook=unique_json_object))
    shared = 'window.__scsProbeManifest=' + json.dumps(manifest_object(cases), separators=(',', ':')) + ';\n' + shared_path.read_text(encoding='utf8')
    native = native_dependencies()
    with tempfile.TemporaryDirectory(prefix='ts5250-scs-native-') as temporary:
        work = Path(temporary)
        isolate_environment(work)
        initialized = Gtk.init_check()
        if not (initialized[0] if isinstance(initialized, tuple) else initialized):
            raise ProbeFailure('display')
        native.open()
        results = []
        deadline = time.monotonic() + args.timeout
        try:
            for kind, expected_steps in cases:
                html = work / (kind + '.html')
                try:
                    completed = subprocess.run([str(binary), str(html), kind], stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, env={'PATH': '/no-node-runtime'}, timeout=min(10, max(0.1, deadline-time.monotonic())), check=False)
                except Exception:
                    raise ProbeFailure('fixture_generation') from None
                if completed.returncode or not html.is_file():
                    raise ProbeFailure('fixture_generation')
                case = NativeCase(native, html, shared, kind, expected_steps, deadline)
                try:
                    results.append(case.run())
                except ProbeFailure as error:
                    print(json.dumps({'ok': False, 'error': str(error), 'case': kind, 'step': case.step, 'stage': case.stage}, separators=(',', ':')))
                    return 1
        finally:
            native.close()
        validate_results(cases, results)
        print(json.dumps({'ok': True, 'cases': results}, separators=(',', ':')))
    return 0


if __name__ == '__main__':
    try:
        sys.exit(main())
    except ProbeFailure as error:
        print(json.dumps({'ok': False, 'error': str(error)}, separators=(',', ':')))
        sys.exit(1)
    except Exception:
        print('{"ok":false,"error":"native_probe_failure"}')
        sys.exit(1)
