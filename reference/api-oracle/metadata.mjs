/** 参照採取の入力を指紋化する。製品や通常のRust試験からは呼ばない。 */
import { readFileSync, existsSync, realpathSync } from 'node:fs';
import { resolve, relative, dirname, join, isAbsolute, sep } from 'node:path';
import { createRequire } from 'node:module';
import { pathToFileURL } from 'node:url';
import { createHash } from 'node:crypto';
import { execFileSync } from 'node:child_process';

/** 親プロセスの秘密や運用設定を、原版モジュールへ継承しない。 */
export function isolateEnvironment() {
  const allowed = new Set(['PATH', 'SYSTEMROOT', 'WINDIR']);
  // WindowsはPath/windir等の表記でも同じ変数。綴りで探索経路を消さない。
  for (const key of Object.keys(process.env)) if (!allowed.has(key.toUpperCase())) delete process.env[key];
  process.env.LOG_LEVEL = 'silent';
}

/** 読んだコードと依存versionを、絶対pathを含めずに記録する。 */
export function createOracleContext(sourceRoot) {
  const root = realpathSync(sourceRoot);
  const require = createRequire(join(root, 'packages/server/package.json'));
  const ts = require('typescript');
  const sources = new Map();
  const visited = new Set();
  const sourceCommit = execFileSync('git', ['-C', root, 'rev-parse', 'HEAD'], { encoding: 'utf8' }).trim();
  const tracked = execFileSync('git', ['-C', root, 'ls-files', '-z'], { encoding: 'utf8' }).split('\0').filter(Boolean);

  /** 入力をリポジトリ内のコード資産に限定し、秘密ファイルを誤記録しない。 */
  function localPath(path) {
    const absolute = realpathSync(resolve(root, path));
    const rel = relative(root, absolute).split(sep).join('/');
    if (isAbsolute(rel) || rel === '..' || rel.startsWith('../') || rel.split('/').some(p => p.startsWith('.env'))) {
      throw new Error('oracle input must be repository code');
    }
    if (!/\.(?:ts|mts|cts|js|mjs|cjs|json)$/.test(rel)) throw new Error('unsupported oracle input extension');
    return { absolute, rel };
  }

  /** 全ての明示的なファイル読取を、相対pathとSHA256に結び付ける。 */
  function read(path) {
    const { absolute, rel } = localPath(path);
    const bytes = readFileSync(absolute);
    sources.set(rel, createHash('sha256').update(bytes).digest('hex'));
    return bytes.toString('utf8');
  }

  /** AST索引の行番号は記録した同一ソースから求める。 */
  function ast(path) {
    return ts.createSourceFile(path, read(path), ts.ScriptTarget.Latest, true);
  }

  /** 原版のcompiled import閉包と対応src/宣言を記録する。依存vendorの全ソースは対象外。 */
  function fingerprintModule(path) {
    const { absolute, rel } = localPath(path);
    if (visited.has(rel)) return;
    visited.add(rel);
    const source = ast(rel);
    if (rel.includes('/dist/') && rel.endsWith('.js')) {
      for (const paired of [rel.replace('/dist/', '/src/').replace(/\.js$/, '.ts'), rel.replace(/\.js$/, '.d.ts')]) {
        if (existsSync(join(root, paired))) read(paired);
      }
    }
    const from = createRequire(absolute);
    const imports = [];
    function walk(node) {
      if ((ts.isImportDeclaration(node) || ts.isExportDeclaration(node)) && node.moduleSpecifier && ts.isStringLiteral(node.moduleSpecifier)) {
        imports.push(node.moduleSpecifier.text);
      } else if (ts.isCallExpression(node) && node.expression.kind === ts.SyntaxKind.ImportKeyword && node.arguments.length === 1 && ts.isStringLiteral(node.arguments[0])) {
        imports.push(node.arguments[0].text);
      }
      ts.forEachChild(node, walk);
    }
    walk(source);
    for (const specifier of imports) {
      if (!specifier.startsWith('.') && !specifier.startsWith('@ts5250/')) continue;
      const target = from.resolve(specifier);
      if (/\.(?:js|mjs|cjs|json)$/.test(target)) fingerprintModule(target);
    }
  }

  /** 実行に使うcompiledファイルを、出所の記録後にimportする。 */
  async function load(name) {
    const path = `packages/server/dist/${name}.js`;
    fingerprintModule(path);
    return import(pathToFileURL(join(root, path)).href);
  }

  /** package exportsにpackage.jsonがなくても、解決済み入口から実versionを辿る。 */
  function dependencyVersion(name, entry) {
    let directory = dirname(require.resolve(entry));
    for (;;) {
      const manifest = join(directory, 'package.json');
      if (existsSync(manifest)) {
        const value = JSON.parse(read(manifest));
        if (value.name === name) return value.version;
      }
      const parent = dirname(directory);
      if (parent === directory) throw new Error(`dependency version unavailable: ${name}`);
      directory = parent;
    }
  }

  const versions = {
    node: process.version,
    typescript: dependencyVersion('typescript', 'typescript'),
    mcp_sdk: dependencyVersion('@modelcontextprotocol/sdk', '@modelcontextprotocol/sdk/client/index.js'),
    hono: dependencyVersion('hono', 'hono'),
    zod: dependencyVersion('zod', 'zod'),
  };

  return {
    root, require, ts, tracked, read, ast, load,
    metadata() {
      return {
        schema_version: 1,
        source_commit: sourceCommit,
        oracle_runtime: versions,
        sources: Object.fromEntries([...sources].sort(([a], [b]) => a < b ? -1 : a > b ? 1 : 0)),
      };
    },
  };
}
