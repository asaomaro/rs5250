#!/usr/bin/env python3
"""ビルド済みRust比較CLIが実Node/Vueを起動し、終了まで所有できるか確認する。"""
import argparse
import json
import os
from pathlib import Path
import queue
import signal
import subprocess
import tempfile
import threading
import time
import urllib.request

ROOT = Path(__file__).resolve().parents[1]
BINARY = ROOT / 'target/debug' / ('ts5250-desktop-probe.exe' if os.name == 'nt' else 'ts5250-desktop-probe')


def first_line(process, timeout=25):
    """pipeをselectできないOSでも、起動全体に待機上限を設ける。"""
    result = queue.Queue()
    threading.Thread(target=lambda: result.put(process.stdout.readline()), daemon=True).start()
    return result.get(timeout=timeout)


def alive(pid):
    """Linuxの孤児zombieは実行中と数えず、他OSは存在確認する。"""
    if os.name == 'nt':
        # Windowsのos.kill(pid, 0)は観測ではなく停止になり得るため使用しない
        raise NotImplementedError('Windowsの非破壊的なプロセス状態検証は未実装です')
    try:
        stat = Path(f'/proc/{pid}/stat')
        if stat.exists() and stat.read_text().split(') ', 1)[1].split()[0] == 'Z':
            return False
        os.kill(pid, 0)
        return True
    except ProcessLookupError:
        return False


def wait_gone(pid, timeout=4):
    """停止したというログでなく、プロセスの状態を確認する。"""
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if not alive(pid):
            return
        time.sleep(.025)
    raise AssertionError('sidecar process remains')


def cleanup(process):
    """失敗しても検証用の親を回収し、寿命pipeを閉じる。"""
    if process.poll() is None:
        process.terminate()
        try:
            process.wait(timeout=5)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait(timeout=5)
    process.stdout.close()
    process.stderr.close()


def main():
    if os.name == 'nt':
        raise SystemExit('このsmokeのWindows対応は未実装です。成功として扱わないでください')
    parser = argparse.ArgumentParser()
    parser.add_argument('--source-root', type=Path, default=ROOT.parents[2] / 'ts5250')
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix='ts5250-smoke-') as parent:
        process = subprocess.Popen([str(BINARY), '--source-root', str(args.source_root),
                                    '--data-dir', str(Path(parent) / 'data')],
                                   stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        try:
            ready = json.loads(first_line(process))
            assert ready['event'] == 'ready'
            with urllib.request.urlopen(ready['url'] + 'healthz', timeout=2) as response:
                assert json.load(response) == {'status': 'ok', 'sessions': 0}
            with urllib.request.urlopen(ready['url'], timeout=2) as response:
                assert b'id="app"' in response.read()
            process.send_signal(signal.SIGTERM)
            assert process.wait(timeout=5) == 0
            wait_gone(ready['pid'])
            print('smoke: Rustから実Node/Vueを起動し、health・画面配信・子の終了を確認しました')
        finally:
            cleanup(process)


if __name__ == '__main__':
    main()
