/** 旧版専用の採取入口。新しい出力先へ完成した採取結果だけを書き出す。 */
import { lstat, mkdir, writeFile, realpath } from 'node:fs/promises';
import { resolve, join, dirname, basename, relative, isAbsolute } from 'node:path';
import { isolateEnvironment, createOracleContext } from './metadata.mjs';
import { collectSurfaces } from './surfaces.mjs';
import { collectWsDeclarations } from './ws-declarations.mjs';

/** 既存baselineを上書きせず、失敗をstderrと終了statusだけで通知する。 */
async function main() {
  const [sourceArg, outputArg, ...extra] = process.argv.slice(2);
  if (!sourceArg || !outputArg || extra.length) throw new Error('usage: generate.mjs <source-root> <output-dir>');
  const requestedOutput = resolve(outputArg);
  // 親symlinkを解決し、出力先を原版の外へ限定する。親directoryは先に用意してもらう。
  const output = join(await realpath(dirname(requestedOutput)), basename(requestedOutput));
  try {
    await lstat(output);
    throw new Error('output directory already exists');
  } catch (error) {
    if (error.code !== 'ENOENT') throw error;
  }
  isolateEnvironment();
  const context = createOracleContext(resolve(sourceArg));
  const outputRelative = relative(context.root, output);
  if (outputRelative === '' || (!isAbsolute(outputRelative) && outputRelative !== '..' && !outputRelative.startsWith(`..${process.platform === 'win32' ? '\\' : '/'}`))) {
    throw new Error('output directory must be outside the original repository');
  }
  // 全採取後にmetadataを確定し、各JSONで同じ入力集合を示す。
  const surfaces = await collectSurfaces(context);
  const ws = await collectWsDeclarations(context);
  surfaces.coverage.ws = { observation: 'TypeChecker declarations and virtual assignment witnesses', status: 'declaration_only', runtime_handlers_executed: false };
  surfaces.coverage.pending = surfaces.coverage.pending.filter(item => !item.startsWith('T2 '));
  const metadata = context.metadata();
  const files = new Map([
    ['surfaces.json', { ...metadata, ...surfaces }],
    ['ws-declarations.json', { ...metadata, ...ws }],
  ]);
  const serialized = [...files].map(([name, value]) => [name, `${JSON.stringify(value, null, 2)}\n`]);
  // mkdirを最後に行うので、採取途中の失敗では出力先さえ作らない。
  await mkdir(output);
  for (const [name, text] of serialized) await writeFile(join(output, name), text, { flag: 'wx' });
  process.stderr.write(`surfaces: profiles=${surfaces.registration_profiles.length} routes=${surfaces.routes.length} mcp=${surfaces.mcp_tools.length} packages=${surfaces.packages.manifests.length}\n`);
  process.stderr.write(`WS declarations: client=${ws.directions.client.variants.length} server=${ws.directions.server.variants.length} nodes=${Object.keys(ws.nodes).length} unsupported=${ws.unsupported.length} witnesses=${ws.witnesses.length}\n`);
}

main().catch(() => {
  // 原版例外にはpathや入力が含まれうるため、CLIからは生のstack/messageを出さない。
  process.stderr.write('API oracle failed (check arguments, new output directory, compiled source and dependencies)\n');
  process.exitCode = 1;
});
