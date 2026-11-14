#!/usr/bin/env python3
"""Linuxのnative WebKitで既存Vueの描画とGUI/Nodeの寿命を確認する。"""
import argparse
import json
import os
from pathlib import Path
import signal
import subprocess
import tempfile
import time
import urllib.request
from smoke import ROOT, cleanup, first_line, wait_gone

BINARY=ROOT/'target/debug/ts5250-desktop'


def event(process, expected, timeout=25):
    """固定スキーマのstdoutだけを読み、rendererやログの文字列を結果にしない。"""
    deadline=time.monotonic()+timeout
    while time.monotonic()<deadline:
        line=first_line(process,max(.1,deadline-time.monotonic()))
        if not line:
            raise AssertionError('GUI exited before '+expected)
        value=json.loads(line)
        if value.get('event')==expected:
            return value
    raise AssertionError('GUI event timed out: '+expected)


def scenario(source, close_on_ready=False, crash_child=False):
    """同一の空データ条件で、別々のGUIプロセスを起動する。"""
    with tempfile.TemporaryDirectory(prefix='ts5250-gui-smoke-') as parent:
        command=[str(BINARY),'--source-root',str(source),'--data-dir',str(Path(parent)/'data'),'--smoke-test']
        if close_on_ready:
            command.append('--smoke-close')
        process=subprocess.Popen(command,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True)
        try:
            ready=event(process,'server-ready')
            if not close_on_ready:
                with urllib.request.urlopen(ready['url']+'healthz',timeout=2) as response:
                    assert json.load(response)=={'status':'ok','sessions':0}
            rendered=event(process,'webview-ready')
            assert rendered['launcher'] is True and rendered['webkit'] is True
            if crash_child:
                os.kill(ready['pid'],signal.SIGKILL)
                event(process,'status-visible',10)
                assert process.poll() is None
            if not close_on_ready:
                process.terminate()
            assert process.wait(timeout=6)==0
            wait_gone(ready['pid'])
            return {'native_vue':True,'window_close':close_on_ready,'child_crash':crash_child}
        finally:
            cleanup(process)


def main():
    if not os.sys.platform.startswith('linux'):
        raise SystemExit('このnative GUI smokeはLinux用です。他OSは未検証です')
    parser=argparse.ArgumentParser()
    parser.add_argument('--source-root',type=Path,default=ROOT.parents[2]/'ts5250')
    args=parser.parse_args()
    assert os.environ.get('DISPLAY') or os.environ.get('WAYLAND_DISPLAY'),'GUI display required'
    for kwargs in [{},{'close_on_ready':True},{'crash_child':True}]:
        print(json.dumps(scenario(args.source_root,**kwargs)),flush=True)


if __name__=='__main__':
    main()
