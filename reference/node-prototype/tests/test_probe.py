"""Rust CLIとNodeの実プロセスを使い、ホスト無しで寿命と隔離を検証する。"""
import json
import os
from pathlib import Path
import signal
import subprocess
import sys
import tempfile
import time
import unittest
from unittest import mock

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / 'scripts'))
from smoke import BINARY, cleanup, first_line, wait_gone

SERVER = r'''
import fs from 'node:fs';
import http from 'node:http';
export async function main() {
  fs.writeFileSync('child.pid', String(process.pid));
  if (MODE === 'throw') throw new Error('DUMMY_EXCEPTION_MUST_STAY_PRIVATE');
  if (MODE === 'env' && ['AS400_PASSWORD','PUB400_PASSWORD','NODE_OPTIONS'].some(k => process.env[k])) {
    throw new Error('unexpected environment');
  }
  if (MODE === 'wait') return;
  const server = http.createServer((req,res) => {
    if (MODE === 'slow' && req.url === '/healthz') {
      res.writeHead(200); res.write('{');
      const timer = setInterval(() => res.write(' '), 100);
      res.on('close', () => clearInterval(timer)); return;
    }
    const body = req.url === '/healthz' ? '{"status":"ok","sessions":0}'
      : '<html><div id="app"></div><script></script></html>';
    res.writeHead(200, {'content-length': Buffer.byteLength(body)}); res.end(body);
  });
  process.on('SIGTERM', MODE === 'ignore-stop' ? () => {} : () => {server.close();process.exit(0);});
  server.listen(0,'127.0.0.1', () => {
    process.stderr.write(JSON.stringify({msg:'5250 MCP/Web server started',host:'127.0.0.1',port:server.address().port})+'\n');
  });
}
'''


class ProbeHelperTests(unittest.TestCase):
    def test_unsupported_windows_check_never_signals_process(self):
        """未対応OSで計測器が対象を止める経路を作らない。実Windows成功の証拠ではない。"""
        with mock.patch('smoke.os.name', 'nt'), mock.patch('smoke.Path') as path, mock.patch('smoke.os.kill') as kill:
            path.return_value.exists.return_value = False
            with self.assertRaisesRegex(NotImplementedError, '非破壊的'):
                from smoke import alive
                alive(123456)
            kill.assert_not_called()


@unittest.skipIf(os.name == 'nt', 'Windowsの非破壊的なプロセス状態検証は未実装')
class ProbeTests(unittest.TestCase):
    def setUp(self):
        """各試験に新しいsourceとdataを割り当てる。"""
        self.temp = tempfile.TemporaryDirectory(prefix='ts5250-probe-test-')
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.source = self.root / 'source'
        (self.source / 'packages/server/dist').mkdir(parents=True)
        (self.source / 'packages/web-ui/dist').mkdir(parents=True)
        (self.source / 'packages/web-ui/dist/index.html').write_text('fixture')
        self.data = self.root / 'data'

    def start(self, mode='ok', extra=(), env=None):
        """失敗時も親を回収するcleanupを先に登録する。"""
        (self.source / 'packages/server/dist/main.js').write_text(f'const MODE={json.dumps(mode)};\n{SERVER}')
        process = subprocess.Popen([str(BINARY), '--source-root', str(self.source),
                                    '--data-dir', str(self.data), *extra],
                                   env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        self.addCleanup(cleanup, process)
        return process

    def pid_before_ready(self):
        """起動待ちの途中でシグナルを送るため、fixture実行を待つ。"""
        deadline = time.monotonic() + 3
        path = self.data / 'child.pid'
        while time.monotonic() < deadline:
            if path.exists() and path.read_text():
                return int(path.read_text())
            time.sleep(.01)
        self.fail('fixture did not start')

    @unittest.skipIf(os.name == 'nt', 'Unix signal test')
    def test_parent_sigkill_closes_lifetime_pipe(self):
        process = self.start()
        ready = json.loads(first_line(process, 5))
        process.kill()
        process.wait(timeout=3)
        wait_gone(ready['pid'])

    @unittest.skipIf(os.name == 'nt', 'Unix signal test')
    def test_child_exit_stops_parent_with_error(self):
        process = self.start()
        ready = json.loads(first_line(process, 5))
        os.kill(ready['pid'], signal.SIGKILL)
        self.assertNotEqual(process.wait(timeout=3), 0)
        wait_gone(ready['pid'])

    @unittest.skipIf(os.name == 'nt', 'Unix signal test')
    def test_cancel_during_startup_reaps_child(self):
        process = self.start('wait')
        pid = self.pid_before_ready()
        before = time.monotonic()
        process.terminate()
        self.assertNotEqual(process.wait(timeout=3), 0)
        self.assertLess(time.monotonic() - before, 3)
        wait_gone(pid)

    @unittest.skipIf(os.name == 'nt', 'Unix signal test')
    def test_uncooperative_child_is_force_stopped(self):
        process = self.start('ignore-stop')
        ready = json.loads(first_line(process, 5))
        process.terminate()
        self.assertEqual(process.wait(timeout=4), 0)
        wait_gone(ready['pid'])

    def test_sensitive_environment_is_not_inherited(self):
        env = dict(os.environ, AS400_PASSWORD='DUMMY_TEST_VALUE', PUB400_PASSWORD='DUMMY_TEST_VALUE',
                   NODE_OPTIONS='--trace-warnings')
        process = self.start('env', ['--exit-after-ready'], env)
        stdout, stderr = process.communicate(timeout=5)
        self.assertEqual(process.returncode, 0, stderr)
        ready = json.loads(stdout)
        wait_gone(ready['pid'])
        self.assertNotIn('DUMMY_TEST_VALUE', stdout + stderr)

    def test_bootstrap_does_not_expose_exception_text(self):
        process = self.start('throw')
        stdout, stderr = process.communicate(timeout=5)
        self.assertNotEqual(process.returncode, 0)
        self.assertNotIn('DUMMY_EXCEPTION_MUST_STAY_PRIVATE', stdout + stderr)
        wait_gone(int((self.data / 'child.pid').read_text()))

    def test_slow_http_body_obeys_overall_deadline(self):
        before = time.monotonic()
        process = self.start('slow', ['--startup-timeout-ms', '500'])
        stdout, _ = process.communicate(timeout=4)
        self.assertNotEqual(process.returncode, 0)
        self.assertEqual(stdout, '')
        self.assertLess(time.monotonic() - before, 3)
        wait_gone(int((self.data / 'child.pid').read_text()))

    def test_invalid_cli_shapes_fail_without_creating_data(self):
        for extra in [['--unknown'], ['--startup-timeout-ms','0'], ['--startup-timeout-ms','null'],
                      ['--startup-timeout-ms','[]'], ['--source-root',str(self.source)]]:
            with self.subTest(extra=extra):
                process = self.start(extra=extra)
                stdout, _ = process.communicate(timeout=3)
                self.assertNotEqual(process.returncode, 0)
                self.assertEqual(stdout, '')
                self.assertFalse(self.data.exists())


if __name__ == '__main__':
    unittest.main()
