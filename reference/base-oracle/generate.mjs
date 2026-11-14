/** 原版の純粋関数へ合成値を渡す。通常のRust build/testからは呼ばない。 */
import { readFile, writeFile } from 'node:fs/promises';
import { resolve, join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { createHash } from 'node:crypto';
import { execFileSync } from 'node:child_process';

const [sourceArg, outputArg, ...extra] = process.argv.slice(2);
if (!sourceArg || !outputArg || extra.length) throw new Error('usage: generate.mjs <source-root> <output-json>');
const sourceRoot = resolve(sourceArg);
const source_commit = execFileSync('git', ['-C', sourceRoot, 'rev-parse', 'HEAD'], { encoding: 'utf8' }).trim();
const names = ['errors', 'identifier', 'csv-parse', 'split-statements', 'east-asian-width'];
const sources = {};
const modules = {};
const texts = {};
for (const name of names) {
  for (const [dir, ext] of [['src', 'ts'], ['dist', 'js']]) {
    const path = `packages/base/${dir}/${name}.${ext}`;
    const bytes = await readFile(join(sourceRoot, path));
    sources[path] = createHash('sha256').update(bytes).digest('hex');
    if (dir === 'src') texts[name] = bytes.toString('utf8');
  }
  modules[name] = await import(pathToFileURL(join(sourceRoot, `packages/base/dist/${name}.js`)));
}
const { isValidIdentifier, assertIdentifier } = modules.identifier;
const { parseCsv } = modules['csv-parse'];
const { splitSqlStatements, summarizeSql } = modules['split-statements'];
const { isFullWidth, isCertainWideGlyph } = modules['east-asian-width'];
const union = texts.errors.split('export type ErrorCode =')[1]?.split(';')[0];
if (!union) throw new Error('ErrorCode union not found');
const error_codes = [...union.matchAll(/\|\s*"([A-Z_]+)"/g)].map(m => m[1]);
if (!error_codes.length || new Set(error_codes).size !== error_codes.length) throw new Error('invalid ErrorCode union');
/** 異常系も値として固定し、エラーmessageを勝手に緩めない。 */
function observe(fn) {
  try { return { ok: fn() }; }
  catch (error) {
    if (!(error instanceof modules.errors.As400Error)) throw error;
    return { error: { code: error.code, message: error.message } };
  }
}
const identifierInputs = ['', 'a', '  test_1  ', '1234567890', '12345678901', '_$#@', '1A',
  'A B', 'A-B', 'A.B', '名前', 'ßﬃ', 'ıſ', 'ａｂ', '😀', '\uFEFFA\uFEFF', '\u0085A\u0085', '\u200BA'];
// trimの集合全体と、そのすぐ外を独立に観測する。
for (const cp of [9,10,11,12,13,32,0x85,0xa0,0x1680,0x180e,0x2000,0x2001,0x2002,0x2003,0x2004,
  0x2005,0x2006,0x2007,0x2008,0x2009,0x200a,0x200b,0x2028,0x2029,0x202f,0x205f,0x3000,0xfeff]) {
  identifierInputs.push(`${String.fromCodePoint(cp)}a${String.fromCodePoint(cp)}`);
}
const identifiers = identifierInputs.map(input => ({ input, what: '識別子', valid: isValidIdentifier(input), expected: observe(() => assertIdentifier(input, '識別子')) }));
const csvInputs = ['', '\n\r\n', '\uFEFF', '\uFEFF\uFEFFa\n1', 'a,b\n1,2\n3,4', 'a\n1\n',
  'a,b\r\n1,2', 'a,b\r1,2', '\uFEFFa,b\n1,2', 'a,b\n"x,y",z', 'a,b\n"1\n2",3',
  'a\n"say ""hi"""', 'a\n1\n\n2\n', 'a,b\n"",x', 'a\n""\nx', '""', ',', ',\n,',
  'a,b\n', 'a,b,c\n1,2', '名前\n日本語😀', 'a\n"x', 'a\nab"cd', 'a\n"ab"cd',
  'a\n1\n\nb"c', 'a\r\n\r\nb"c', 'a\n"x\ny"z', 'a\n"x\ry"z', 'a\n"x\r\ny"z', 'a\n"x" ', 'a,'];
const csv = csvInputs.map(input => ({ input, expected: observe(() => parseCsv(input)) }));
const sqlInputs = ['', ' \n\t ', '-- note', '/* note */', ';;;', 'SELECT 1; SELECT 2', 'SELECT 1; \n ',
  'SELECT 1;; SELECT 2', "SELECT 'It''s; ok'; SELECT 2", 'SELECT "MY;TABLE"; SELECT 2',
  'SELECT 1 -- ; comment\nFROM T; SELECT 2', 'SELECT 1 /* ; comment */ FROM T; SELECT 2',
  "SELECT '-- not ; comment'; SELECT 2", "SELECT 'abc; SELECT 2", 'SELECT 1; /* unclosed ; SELECT 2',
  'SELECT 1;\n  SELECT 2', 'SELECT 1\n FROM T\n;SELECT 2', "SELECT '😀'; SELECT 2", '\uFEFFSELECT 1;\uFEFFSELECT 2',
  'BEGIN UPDATE T SET A=1; DELETE FROM T; END; SELECT 2',
  'BEGIN IF A>0 THEN SET B=CASE WHEN A=1 THEN 0 ELSE A END; END IF; WHILE A>0 DO SET A=A-1; END WHILE; END; SELECT 2',
  'BEGIN DECLARE C CURSOR FOR SELECT ID FROM T; DECLARE CONTINUE HANDLER FOR SQLEXCEPTION SET X=1; OPEN C; END; SELECT 2',
  'BEGIN FOR R AS C CURSOR FOR SELECT ID FROM T DO INSERT INTO U VALUES(R.ID); END FOR; END; SELECT 2',
  'CREATE TRIGGER G AFTER INSERT ON T REFERENCING NEW AS N FOR EACH ROW MODE DB2SQL BEGIN INSERT INTO L VALUES(N.ID); END; SELECT 2',
  "SELECT CASE WHEN 1=1 THEN 'a' END FROM D; SELECT 2", 'END; SELECT 1; SELECT 2',
  'BEGIN LOOP SET A=1; END LOOP; REPEAT SET A=2; END REPEAT; END; SELECT 2',
  'BEGIN SET A=1; END /* tail */ IF; SELECT 2', 'BEGIN SET A=1; END -- tail\n IF; SELECT 2',
  'SELECT "x"";y"; SELECT 2', 'SELECT 1 -- CR only\r; SELECT 2', '/* */\u0085; SELECT 2'];
for (const word of ['UPDATE','READ','FETCH','BIT','SBCS','MIXED','GRAPHIC','DATA','EACH','SYSTEM','SQLEXCEPTION','SQLWARNING','SQLSTATE','NOT']) {
  sqlInputs.push(`SELECT X FOR /* gap */ ${word} Y; SELECT 2`);
}
const sql = sqlInputs.map(input => ({ input, expected: splitSqlStatements(input) }));
const summaries = [];
for (const input of ['', ' \n ', 'SELECT   1\n FROM T', '-- memo\nSELECT A FROM T', '/* memo */ SELECT B',
  '-- only', '/* only */', '/* unclosed', '-- x\n/* y */\n', '😀X', 'SELECT 1', '\uFEFF SELECT\u0085X \u2000 Y',
  'SELECT ABCDEFGHIJKLMNOPQRSTUVWXYZ FROM T']) {
  for (const limit of [null, -100, -2, -1, 0, 1, 2, 3, 8, 10, 30, 100]) {
    const value = limit === null ? summarizeSql(input) : summarizeSql(input, limit);
    summaries.push({ input, limit, expected: Array.from({ length: value.length }, (_, i) => value.charCodeAt(i)) });
  }
}
const codepoints = new Set([0,32,0x85,0x3000,0xa000,0xff61,0xfffd,0x1f600,0x20000,0x10ffff]);
for (const [, lo, hi] of texts['east-asian-width'].matchAll(/\[(0x[0-9a-f]+),\s*(0x[0-9a-f]+)\]/gi)) {
  for (const cp of [+lo - 1, +lo, +hi, +hi + 1]) if (cp >= 0 && cp <= 0x10ffff && !(cp >= 0xd800 && cp <= 0xdfff)) codepoints.add(cp);
}
const widthInputs = ['', 'A漢', '漢A', ...[...codepoints].sort((a,b) => a-b).map(cp => String.fromCodePoint(cp))];
const widths = widthInputs.map(input => ({ input, expected: { full: isFullWidth(input), certain: isCertainWideGlyph(input) } }));
await writeFile(resolve(outputArg), JSON.stringify({ schema_version: 1, source_commit, oracle_runtime: process.version,
  sources, error_codes, identifiers, csv, sql, summaries, widths }, null, 2) + '\n');
process.stderr.write(`fixtures: errors=${error_codes.length} identifiers=${identifiers.length} csv=${csv.length} sql=${sql.length} summaries=${summaries.length} widths=${widths.length}\n`);
