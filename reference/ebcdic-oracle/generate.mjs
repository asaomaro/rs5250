/** 原版の純粋EBCDIC変換だけを採取する。製品/通常試験からは起動しない。 */
import { readFile, lstat, realpath, mkdir, writeFile } from 'node:fs/promises';
import { resolve, relative, join, dirname, basename, isAbsolute, sep } from 'node:path';
import { pathToFileURL } from 'node:url';
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';

const sortPairs = map => [...map].sort(([a], [b]) => a - b);
const units = text => Array.from({ length: text.length }, (_, i) => text.charCodeAt(i));
const fromUnits = value => String.fromCharCode(...value);
const bytesOf = result => ({ bytes: [...result.bytes], substituted: result.substituted });
const sha256 = bytes => createHash('sha256').update(bytes).digest('hex');

/** 原版の失敗を記録する。UTFの文言はNode/ICUに依存し、意味の分類とは別にする。 */
function observe(operation, transform = value => value) {
  try { return { ok: transform(operation()) }; }
  catch (error) {
    if (!(error instanceof RangeError || error instanceof TypeError)) throw error;
    return { error: { kind: error instanceof TypeError ? 'InvalidText' : /decode only/.test(error.message) ? 'DecodeOnly' : 'UnsupportedCcsid',
      name: error.name, message: error.message, message_scope: 'original Node/ICU runtime wording' } };
  }
}

/** 新規かつ原版外の出力先へ、全計算成功後にだけsnapshotを書く。 */
async function main() {
  const [sourceArg, outputArg, ...extra] = process.argv.slice(2);
  if (!sourceArg || !outputArg || extra.length) throw new Error('usage');
  for (const key of Object.keys(process.env)) if (!['PATH', 'SYSTEMROOT', 'WINDIR'].includes(key.toUpperCase())) delete process.env[key];
  const root = await realpath(resolve(sourceArg));
  const requested = resolve(outputArg);
  const output = join(await realpath(dirname(requested)), basename(requested));
  const rel = relative(root, output);
  if (!rel || (!isAbsolute(rel) && rel !== '..' && !rel.startsWith(`..${sep}`))) throw new Error('output inside original');
  try { await lstat(output); throw new Error('output exists'); } catch (error) { if (error.code !== 'ENOENT') throw error; }
  const source_commit = execFileSync('git', ['-C', root, 'rev-parse', 'HEAD'], { encoding: 'utf8' }).trim();
  const tracked = execFileSync('git', ['-C', root, 'ls-files', '-z'], { encoding: 'utf8' }).split('\0');
  const sourceFiles = tracked.filter(path => path.startsWith('packages/ebcdic/src/') && path.endsWith('.ts')).sort();
  if (!sourceFiles.length || !process.versions.icu) throw new Error('reference source or ICU unavailable');
  const paths = ['packages/ebcdic/package.json', ...sourceFiles.flatMap(path => [path,
    path.replace('/src/', '/dist/').replace(/\.ts$/, '.js'), path.replace('/src/', '/dist/').replace(/\.ts$/, '.d.ts')])].sort();
  const sources = {};
  for (const path of paths) {
    const actual = await realpath(join(root, path));
    const local = relative(root, actual);
    if (isAbsolute(local) || local === '..' || local.startsWith(`..${sep}`)) throw new Error('source outside original');
    sources[path] = sha256(await readFile(actual));
  }
  const load = name => import(pathToFileURL(join(root, `packages/ebcdic/dist/${name}.js`)).href);
  const codecModule = await load('codec');
  const pureModule = await load('pure-dbcs');
  const textModule = await load('ccsid-text');
  const katakana = await load('katakana');
  const catalog = await load('ccsid-catalog');
  const diff = await load('ccsid300');
  const oem = await load('oem-tables');
  const tables = {};
  for (const ccsid of [37, 273, 930, 939, 1399]) {
    const value = (await load(`tables/ibm${ccsid}`))[`ibm${ccsid}`];
    const sbcs = value.sbcs ?? value;
    tables[ccsid] = { name: value.name, sbcs: { decode: [...sbcs.ebcdicToUnicode], encode: sortPairs(sbcs.unicodeToEbcdic), sub: sbcs.sub },
      ...(value.dbcs ? { dbcs: { decode: sortPairs(value.dbcs.ebcdicToUnicode), encode: sortPairs(value.dbcs.unicodeToEbcdic), sub: value.dbcs.sub } } : {}) };
  }
  const unitInputs = [[], [0], [65], [65, 10, 66, 0x85], [0xfffd], [0x6f22, 0x5b57], [0xff71, 0xff72],
    [0xff0d, 0xff5e, 0xffe4, 0x2015, 0x2225], [0x2212, 0x301c, 0xa6, 0x2014, 0x2016],
    [0xd840, 0xdc0b], [0xd83d, 0xde00], [0xd800], [0xdc00], [0xd800, 65, 0xdc00], [0xd800, 0xd800, 0xdc00],
    [0xdbff, 0xdfff], [0xfeff, 65], [0x6f22, 0xd800, 0x5b57], [0x0e, 0x0f]];
  const byteInputs = [[], [0], [0xc1, 0xc2], [0x0e], [0x0f], [0x0e, 0x0e, 0x0f], [0x0e, 0x42],
    [0x0e, 0x42, 0x0e], [0x0e, 0x42, 0x0f], [0x0e, 0x42, 0x60], [0x0e, 0x42, 0x60, 0x0f],
    [0x0e, 0x0e, 0x42, 0x60, 0x0f, 0x0f], [0xc1, 0x0e, 0x42, 0x60, 0x42, 0x6a, 0x0f, 0xc2],
    [0x0e, 0xff, 0xff, 0x0f], [0x42, 0x60], [0x42, 0x60, 0x42], [0x0e, 0x0f], [0x15, 0x25, 0x15],
    [0x0e, 0x42, 0x60, 0x0f, 0x0e, 0x42, 0x6a, 0x0f]];
  const codecs = {};
  const codecObjects = new Map();
  for (const [family, ccsids] of [['codec', [37, 273, 290, 1027, 930, 939, 1399]], ['pure', [16684, 300]]]) for (const ccsid of ccsids) {
    const value = family === 'pure' ? pureModule.pureDbcsCodecForCcsid(ccsid) : codecModule.codecForCcsid(ccsid);
    codecObjects.set(`${family}:${ccsid}`, value);
    const sbcs = value.table.sbcs ?? (family === 'codec' && !value.isDbcs ? value.table : undefined);
    const dbcs = value.table.dbcs ?? value.table.part;
    const cps = [...new Set([...(sbcs?.unicodeToEbcdic.keys() ?? []), ...(dbcs?.unicodeToEbcdic.keys() ?? [])])].sort((a, b) => a - b);
    codecs[`${family}:${ccsid}`] = {
      ccsid: value.ccsid, is_dbcs: value.isDbcs,
      decode_byte: Array.from({ length: 256 }, (_, b) => value.decodeByte(b)),
      ...(value.isDbcs ? {
        decode_pairs: Array.from({ length: 65536 }, (_, pair) => value.decodeDbcsPair(pair >>> 8, pair & 255)),
        encode_dbcs: [...dbcs.unicodeToEbcdic.keys()].sort((a, b) => a - b).map(cp => [cp, value.encodeDbcsChar(cp) ?? null]),
        dbcs_lookup_cases: [0, 0x41, 0xfffd, 0xffff, 0xd800, 0x1f600, 0x2000b, 0x10ffff, 0x110000].map(cp => [cp, value.encodeDbcsChar(cp) ?? null]),
      } : {}),
      encode_codepoints: cps.map(cp => { const encoded = value.encode(String.fromCodePoint(cp)); return [cp, [...encoded.bytes], encoded.substituted]; }),
      decode_cases: byteInputs.map(input => ({ input, original_units: units(value.decode(Uint8Array.from(input))) })),
      encode_cases: unitInputs.map(input => ({ input, expected: bytesOf(value.encode(fromUnits(input))) })),
    };
  }
  const factory_results = [];
  for (const family of ['codec', 'pure']) for (const requested of [37, 273, 290, 1027, 930, 939, 1399, 931, 5035, 5026, 16684, 300, 0, 99999]) {
    factory_results.push({ family, requested, outcome: observe(() => family === 'codec' ? codecModule.codecForCcsid(requested) : pureModule.pureDbcsCodecForCcsid(requested),
      value => {
        const observations_ref = `${family}:${value.ccsid}`;
        if (value.table !== codecObjects.get(observations_ref)?.table) throw new Error('factory canonical table differs');
        return { ccsid: value.ccsid, is_dbcs: value.isDbcs, observations_ref };
      }) });
  }
  const supplementary_differences = tables[1399].dbcs.decode.filter(([, cp]) => cp > 0xffff).map(([pair, code_point]) => {
    const b = [pair >>> 8, pair & 255];
    const corrected_units = units(String.fromCodePoint(code_point));
    const observations = ['codec:1399', 'pure:16684', 'pure:300'].map(id => {
      const input = id.startsWith('codec:') ? [0x0e, ...b, 0x0f] : b;
      return { codec: id, input, original_units: units(codecObjects.get(id).decode(Uint8Array.from(input))) };
    });
    return { pair, code_point, corrected_units, observations,
      original_text_1399: (() => { const r = textModule.decodeCcsidText(1399, Uint8Array.from([0x0e, ...b, 0x0f])); return { units: units(r.text), newline: r.newline }; })(),
      corrected_text_1399: { units: corrected_units, newline: 'lf' }, decision: '20261114-native-ebcdic D2' };
  });
  if (supplementary_differences.length !== 303 || supplementary_differences.some(item => item.observations.some(o => o.original_units.length !== 1 || o.original_units[0] !== (item.code_point & 0xffff)))) throw new Error('supplementary observations changed');
  const textIds = [37, 273, 290, 1027, 930, 939, 1399, 931, 5035, 5026, 1208, 819, 850, 437, 1252, 5348, 1200, 13488, 17584, 1202, 13490, 932, 943];
  const textOutcome = result => ({ units: units(result.text), newline: result.newline });
  const single_byte = {};
  for (const ccsid of textIds) single_byte[ccsid] = Array.from({ length: 256 }, (_, b) => observe(() => textModule.decodeCcsidText(ccsid, Uint8Array.of(b)), textOutcome));
  const utfInputs = [[], [0x41], [0, 0x41], [0x41, 0], [0xef, 0xbb, 0xbf], [0xef, 0xbb, 0xbf, 0xef, 0xbb, 0xbf, 0x41],
    [0x41, 0xef, 0xbb, 0xbf], [0xff, 0xfe], [0xfe, 0xff], [0xfe, 0xff, 0, 0x41], [0xff, 0xfe, 0x41, 0],
    [0xd8, 0x40], [0xdc, 0x0b], [0xd8, 0x40, 0xdc, 0x0b], [0x40, 0xd8, 0x0b, 0xdc],
    [0xdc, 0x0b, 0xd8, 0x40], [0xd8, 0x40, 0, 0x41], [0xc0, 0xaf], [0xed, 0xa0, 0x80],
    [0xe2, 0x82], [0xe2, 0x82, 0xac], [0xf0, 0x9f, 0x98, 0x80], [0xf4, 0x90, 0x80, 0x80],
    [0x15], [0x15, 0x15, 0x25], [0x15, 0x25], [0x25, 0x25, 0x15], [0x0e, 0x42, 0x15, 0x0f],
    [0xc2, 0x85], [0xc2, 0x85, 0x0a, 0xc2, 0x85], [0, 0x85, 0, 0x0a, 0, 0x85], [0x85, 0, 0x0a, 0, 0x85, 0],
    [0xfe, 0xff, 0xfe, 0xff, 0, 0x41], [0xff, 0xfe, 0xff, 0xfe, 0x41, 0],
    [0, 0x41, 0xfe, 0xff], [0x41, 0, 0xff, 0xfe], [0x0b, 0xdc, 0x40, 0xd8]];
  const decode_cases = [];
  for (const ccsid of [...textIds, 0, 300, 16684, 99999]) for (const input of utfInputs) decode_cases.push({ ccsid, input,
    outcome: observe(() => textModule.decodeCcsidText(ccsid, Uint8Array.from(input)), textOutcome) });
  const encode_cases = [];
  for (const ccsid of [...textIds, 0, 300, 16684, 99999]) for (const input of unitInputs) for (const newline of ['omitted', 'lf', 'nel']) encode_cases.push({ ccsid, input, newline,
    outcome: observe(() => newline === 'omitted' ? textModule.encodeCcsidText(ccsid, fromUnits(input)) : textModule.encodeCcsidText(ccsid, fromUnits(input), { newline }), bytesOf) });
  const shift_jis = {};
  for (const ccsid of [932, 943]) {
    const decode = input => {
      try { return units(textModule.decodeCcsidText(ccsid, Uint8Array.from(input)).text); }
      catch (error) { if (!(error instanceof TypeError)) throw error; return null; }
    };
    shift_jis[ccsid] = { index: 'byte or packed high-byte-first pair; null means fatal InvalidText',
      single: Array.from({ length: 256 }, (_, byte) => decode([byte])),
      pairs: Array.from({ length: 65536 }, (_, pair) => decode([pair >>> 8, pair & 255])) };
  }
  const oem_tables = Object.fromEntries([...oem.OEM_TABLES].map(([ccsid, high]) => [ccsid, {
    decode: Array.from({ length: 256 }, (_, b) => units(oem.decodeOem(high, Uint8Array.of(b)))[0]), encode: sortPairs(oem.reverseOem(high)),
  }]));
  const fixture = {
    schema_version: 1, source_commit, oracle_runtime: { node: process.version, icu: process.versions.icu }, sources,
    scope: 'original pure functions and public numeric tables; no host/ACS execution or Node product dependency',
    array_layout: { decode_byte: 'index is byte 0..255', decode_pairs: 'index is (b1<<8)|b2, 0..65535',
      encode_codepoints: '[code point, encoded byte array, substituted count]', map: '[key,value], sorted numeric key',
      strings: 'UTF16 unit arrays, including isolated units; JSON strings are never used for codec input/output' },
    constants: { SO: codecModule.SO, SI: codecModule.SI }, tables, oem_tables,
    ccsid300_differences: { decode: diff.CCSID300_TO_UNICODE, encode: diff.CCSID300_FROM_UNICODE },
    factory_results, codecs, supplementary_differences,
    katakana: {
      chars: Array.from({ length: 256 }, (_, b) => units(katakana.katakanaChar(b))),
      latin: Array.from({ length: 256 }, (_, b) => units(katakana.latinChar(b))),
      ccsids: [undefined, 290, 930, 931, 939, 5026, 5035, 1399, 0].map(ccsid => ({ ccsid: ccsid ?? null, expected: katakana.isKatakanaCcsid(ccsid) })),
      invalid: [[], ...['[', ']', '^', '`', '{', '}', '~', '¢', 'A', 'ｱ', '[]', '[A'].map(units), [0xd800], [0xd83d, 0xde00]].map(input => ({ input, expected: katakana.isKatakana290InvalidChar(fromUnits(input)) })),
    },
    catalog: { entries: catalog.TEXT_CCSIDS, labels: [...textIds, 0, 99999].map(ccsid => ({ ccsid, label: catalog.ccsidLabel(ccsid) })) },
    text: { capabilities: [...textIds, 0, 300, 16684, 99999].map(ccsid => ({ ccsid, decode: textModule.canDecodeCcsid(ccsid), encode: textModule.canEncodeCcsid(ccsid), ebcdic: textModule.isEbcdicCcsid(ccsid), pure_dbcs: pureModule.isPureDbcsCcsid(ccsid) })),
      single_byte, decode_cases, encode_cases, shift_jis },
  };
  // 大量の数値配列はcompact、上位の節は改行して索引できるようにする。
  const serialized = '{\n' + Object.entries(fixture).map(([key, value]) => `  ${JSON.stringify(key)}: ${JSON.stringify(value)}`).join(',\n') + '\n}\n';
  await mkdir(output);
  await writeFile(join(output, 'fixtures.json'), serialized, { flag: 'wx' });
  process.stderr.write(`EBCDIC oracle: tables=${Object.keys(tables).length} codecs=${Object.keys(codecs).length} supplementary=${supplementary_differences.length} shift_jis_pairs=131072 sources=${paths.length}\n`);
}

main().catch(() => { process.stderr.write('EBCDIC oracle failed (check compiled source, ICU and a new output directory outside the original)\n'); process.exitCode = 1; });
