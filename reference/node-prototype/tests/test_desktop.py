"""native GUIの寿命検証。明示実行しない環境では未検証としてskipする。"""
import json
import os
from pathlib import Path
import signal
import subprocess
import tempfile
import time
import unittest
from test_probe import SERVER
from smoke import ROOT, cleanup, wait_gone
import importlib.util

spec=importlib.util.spec_from_file_location('gui_smoke',ROOT/'scripts/gui-smoke.py')
gui=importlib.util.module_from_spec(spec)
spec.loader.exec_module(gui)


@unittest.skipUnless(os.environ.get('TS5250_GUI_TESTS')=='1' and os.sys.platform.startswith('linux'),
                     'Linuxのnative GUIを明示実行した場合だけ検証します')
class DesktopTests(unittest.TestCase):
    def setUp(self):
        """起動前から失敗するsourceも専用の一時領域へ分ける。"""
        self.temp=tempfile.TemporaryDirectory(prefix='ts5250-desktop-test-')
        self.addCleanup(self.temp.cleanup)
        self.root=Path(self.temp.name)
        self.source=self.root/'source'
        (self.source/'packages/server/dist').mkdir(parents=True)
        (self.source/'packages/web-ui/dist').mkdir(parents=True)
        (self.source/'packages/web-ui/dist/index.html').write_text('fixture')
        (self.source/'packages/server/dist/main.js').write_text('const MODE="wait";\n'+SERVER)

    def start(self, source=None, extra=()):
        """GUIを起動し、試験失敗時も所有するプロセスを回収する。"""
        command=[str(gui.BINARY),'--source-root',str(source or self.source),
                 '--data-dir',str(self.root/'data'),'--smoke-test',*extra]
        process=subprocess.Popen(command,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True)
        self.addCleanup(cleanup,process)
        return process

    def test_failure_is_visible_without_backend(self):
        process=self.start(extra=['--node',str(self.root/'missing-node')])
        gui.event(process,'status-visible',10)
        self.assertIsNone(process.poll())
        process.terminate()
        self.assertEqual(process.wait(timeout=6),0)

    def test_cancel_during_startup_reaps_node(self):
        process=self.start()
        deadline=time.monotonic()+5
        pid_file=self.root/'data/child.pid'
        while not pid_file.exists() and time.monotonic()<deadline:
            time.sleep(.01)
        pid=int(pid_file.read_text())
        process.terminate()
        self.assertEqual(process.wait(timeout=6),0)
        wait_gone(pid)

    def test_gui_crash_stops_owned_node(self):
        process=self.start(ROOT.parents[2]/'ts5250')
        ready=gui.event(process,'server-ready')
        gui.event(process,'webview-ready')
        process.kill()
        process.wait(timeout=4)
        wait_gone(ready['pid'])


if __name__=='__main__':
    unittest.main()
