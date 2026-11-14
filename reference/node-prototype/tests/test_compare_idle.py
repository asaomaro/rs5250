"""計測器が欠測やプロセスの出入りを有効な総量へ変えないことを確認する。"""
import importlib.util
from pathlib import Path
import sys
import unittest
import tempfile
import os
import signal
import json
from unittest import mock

ROOT=Path(__file__).resolve().parents[1]
sys.path.insert(0,str(ROOT/'scripts'))
from smoke import wait_gone
spec=importlib.util.spec_from_file_location('compare_idle',ROOT/'scripts/compare-idle.py')
measurement=importlib.util.module_from_spec(spec)
spec.loader.exec_module(measurement)


class MeasurementTests(unittest.TestCase):
    def test_proc_stat_comm_does_not_shift_fields(self):
        fields=['0']*22
        fields[0]='S';fields[1]='99';fields[11]=str(2*measurement.HZ);fields[12]=str(measurement.HZ);fields[21]='1024'
        result=measurement.proc_stat('123 (helper (x) with spaces) '+' '.join(fields))
        self.assertEqual(result['parent'],99)
        self.assertEqual(result['cpu_s'],3)
        self.assertEqual(result['rss_mib'],1024*measurement.PAGE/1048576)

    def test_missing_pss_is_not_zero_or_a_partial_total(self):
        samples=[{'t':0,'processes':{'1':{'rss_mib':10,'pss_mib':5,'cpu_s':0},'2':{'rss_mib':20,'pss_mib':None,'cpu_s':0}}},
                 {'t':1,'processes':{'1':{'rss_mib':10,'pss_mib':5,'cpu_s':0},'2':{'rss_mib':20,'pss_mib':8,'cpu_s':0}}}]
        result=measurement.summarize(samples)
        self.assertIsNone(result['pss_sum_mib_median'])
        self.assertEqual(result['rss_sum_mib_median'],30)

    def test_process_turnover_does_not_become_negative_idle_cpu(self):
        samples=[{'t':0,'processes':{'1':{'rss_mib':10,'pss_mib':5,'cpu_s':0},'2':{'rss_mib':20,'pss_mib':8,'cpu_s':100}}},
                 {'t':1,'processes':{'1':{'rss_mib':10,'pss_mib':5,'cpu_s':1}}}]
        result=measurement.summarize(samples)
        self.assertIsNone(result['cpu_pct_one_core'])
        self.assertFalse(result['stable_processes'])

    def test_reused_pid_is_not_a_continuous_cpu_counter(self):
        samples=[{'t':0,'processes':{'1':{'rss_mib':10,'pss_mib':5,'cpu_s':100,'start_ticks':1}}},
                 {'t':1,'processes':{'1':{'rss_mib':10,'pss_mib':5,'cpu_s':0,'start_ticks':2}}}]
        self.assertIsNone(measurement.summarize(samples)['cpu_pct_one_core'])


@unittest.skipUnless(sys.platform.startswith('linux'),'Linuxのプロセス識別を使う試験')
class MeasurementFailureTests(unittest.TestCase):
    def setUp(self):
        """計測失敗経路を実プロセスで通す。native描画や性能の試験ではない。"""
        self.temp=tempfile.TemporaryDirectory(prefix='ts5250-meter-test-')
        self.addCleanup(self.temp.cleanup)
        self.root=Path(self.temp.name)
        self.source=self.root/'source'
        for directory in ['electron','packages/server/dist','packages/web-ui/dist','node_modules']:
            (self.source/directory).mkdir(parents=True)
        for name in ['main.cjs','preload.cjs']:
            (self.source/'electron'/name).write_text('fixture')
        (self.source/'packages/server/package.json').write_text('{"type":"module"}')
        self.pid_file=self.root/'child.json'
        self.addCleanup(self.cleanup_child)

    def cleanup_child(self):
        """試験が失敗しても、生成時刻が一致するfixtureだけを回収する。"""
        if self.pid_file.exists():
            pid,start=json.loads(self.pid_file.read_text())
            try:
                if measurement.proc_stat(Path(f'/proc/{pid}/stat').read_text())['start_ticks']==start:
                    os.kill(pid,signal.SIGKILL)
            except ProcessLookupError: pass
            except FileNotFoundError: pass

    def executable(self,event):
        path=self.root/'fixture-app'
        path.write_text('''#!/usr/bin/python3
import json,subprocess,sys
from pathlib import Path
child=subprocess.Popen([sys.executable,'-c','import time; time.sleep(120)'],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
start=int(Path(f'/proc/{child.pid}/stat').read_text().rsplit(') ',1)[1].split()[19])
Path(%r).write_text(json.dumps([child.pid,start]))
if %r=='immediate-exit': sys.exit(7)
print(json.dumps({'event':%r}),flush=True)
sys.stdin.read()
sys.exit(7)
'''%(str(self.pid_file),event,event))
        path.chmod(0o700)
        return path

    def test_nonzero_exit_is_invalid_and_orphan_is_recovered(self):
        with self.assertRaisesRegex(RuntimeError,'abnormally'):
            measurement.trial('electron',self.source,self.executable('webview-ready'),.1,settle=0)
        wait_gone(json.loads(self.pid_file.read_text())[0],timeout=.5)

    def test_startup_failure_also_recovers_descendants(self):
        with self.assertRaisesRegex(RuntimeError,'startup failure'):
            measurement.trial('electron',self.source,self.executable('application-error'),.1,settle=0)
        wait_gone(json.loads(self.pid_file.read_text())[0],timeout=.5)

    def test_parent_exit_before_first_snapshot_does_not_lose_children(self):
        original_snapshot=measurement.snapshot
        def delayed_snapshot(pid):
            import time
            deadline=time.monotonic()+2
            while time.monotonic()<deadline:
                try:
                    if measurement.proc_stat(Path(f'/proc/{pid}/stat').read_text())['state']=='Z': break
                except FileNotFoundError: break
                time.sleep(.005)
            return original_snapshot(pid)
        with mock.patch.object(measurement,'snapshot',delayed_snapshot):
            with self.assertRaises(RuntimeError):
                measurement.trial('electron',self.source,self.executable('immediate-exit'),.1,settle=0)
        wait_gone(json.loads(self.pid_file.read_text())[0],timeout=.5)


if __name__=='__main__':
    unittest.main()
