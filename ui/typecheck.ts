import {createRequire} from 'node:module';
import {readFileSync, writeFileSync, unlinkSync} from 'node:fs';
import {dirname, join} from 'node:path';
import {fileURLToPath} from 'node:url';

if (!process.versions.bun) throw new Error('Vue type checking requires Bun');
const root = fileURLToPath(new URL('.', import.meta.url));
const require = createRequire(import.meta.url);
const vueRequire = createRequire(require.resolve('vue-tsc/package.json'));
const runner = vueRequire.resolve('@volar/typescript/lib/quickstart/runTsc');
const proxy = vueRequire.resolve('@volar/typescript/lib/node/proxyCreateProgram');
const compiler = vueRequire.resolve('typescript/lib/_tsc.js');
const prepared = join(dirname(compiler), `.rs5250-vue-tsc-${crypto.randomUUID()}.cjs`);
const {transformTscContent} = vueRequire(runner);

// Bun's CommonJS loader does not use the fs.readFileSync hook installed by vue-tsc.
// Apply Volar's official transform before loading; Vue still owns its plugins and all checking.
// Keep the generated entry beside TypeScript's standard libraries, then remove it in the parent.
let exitCode = 1;
let created = false;
try {
  writeFileSync(prepared, transformTscContent(readFileSync(compiler, 'utf8'), proxy, ['.vue'], [], runner), {flag: 'wx'});
  created = true;
  const child = Bun.spawnSync([process.execPath, join(root, 'typecheck.cjs'), ...process.argv.slice(2)], {
    cwd: root, env: {...process.env, PATH: '/no-node-runtime', RS5250_VUE_TSC_PATH: prepared},
    stdout: 'inherit', stderr: 'inherit',
  });
  exitCode = child.success ? 0 : child.exitCode || 1;
} finally { if (created) unlinkSync(prepared); }
process.exit(exitCode);
