import {fileURLToPath} from 'node:url';
import {join} from 'node:path';

// Invoke both official tools with this Bun executable; their node shebangs must not pick Node.
if (!process.versions.bun) throw new Error('Vue build requires Bun');
const root = fileURLToPath(new URL('.', import.meta.url));
for (const [tool, args] of [
  ['vue-tsc/bin/vue-tsc.js', ['--noEmit', '-p', 'tsconfig.json']],
  ['vite/bin/vite.js', ['build', '--configLoader', 'native']],
] as const) {
  const result = Bun.spawnSync([process.execPath, join(root, 'node_modules', tool), ...args], {
    cwd: root, env: {...process.env, PATH: '/no-node-runtime'},
    stdout: 'inherit', stderr: 'inherit',
  });
  if (!result.success) process.exit(result.exitCode || 1);
}
