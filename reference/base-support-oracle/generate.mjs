/** 原版baseのpure契約だけを採取する。製品/通常Rust試験からは起動しない。 */
import { lstat, realpath, readFile, mkdir, writeFile } from 'node:fs/promises';
import { resolve, relative, dirname, basename, join, isAbsolute, sep } from 'node:path';
import { pathToFileURL } from 'node:url';
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';

const units = text => Array.from({ length: text.length }, (_, index) => text.charCodeAt(index));
const text = value => String.fromCharCode(...value);
const compare = (a, b) => a < b ? -1 : a > b ? 1 : 0;
const fromText = value => ({ kind: 'string', units: units(value) });

/** JSON自身で表せない数値/文字列/undefinedを、値の意味を変えずに保存する。 */
function tagged(value) {
  if (value === undefined) return { kind: 'undefined' };
  if (value === null) return { kind: 'null' };
  if (typeof value === 'string') return fromText(value);
  if (typeof value === 'boolean') return { kind: 'boolean', value };
  if (typeof value === 'number') {
    if (Number.isNaN(value)) return { kind: 'number', special: 'nan' };
    if (value === Infinity) return { kind: 'number', special: 'positive_infinity' };
    if (value === -Infinity) return { kind: 'number', special: 'negative_infinity' };
    if (Object.is(value, -0)) return { kind: 'number', special: 'negative_zero' };
    return { kind: 'number', value };
  }
  if (Array.isArray(value)) return { kind: 'array', items: value.map(tagged) };
  if (typeof value === 'object' && Object.getPrototypeOf(value) === Object.prototype) return {
    kind: 'object', entries: Object.entries(value).sort(([a], [b]) => compare(a, b))
      .map(([key, item]) => ({ key: units(key), value: tagged(item) })),
  };
  throw new Error('unsupported synthetic fixture value');
}

/** 操作列の保存値を元に戻し、期待結果を入力モデルから推測しない。 */
function restore(value) {
  switch (value.kind) {
    case 'undefined': return undefined;
    case 'null': return null;
    case 'string': return text(value.units);
    case 'boolean': return value.value;
    case 'number': {
      if (Object.hasOwn(value, 'value')) return value.value;
      switch (value.special) {
        case 'nan': return NaN;
        case 'positive_infinity': return Infinity;
        case 'negative_infinity': return -Infinity;
        case 'negative_zero': return -0;
        default: throw new Error('unknown synthetic number tag');
      }
    }
    case 'array': return value.items.map(restore);
    case 'object': return Object.fromEntries(value.entries.map(entry => [text(entry.key), restore(entry.value)]));
    default: throw new Error('unknown synthetic value tag');
  }
}

/** エラー文言もunit列で記録し、engine固有文言を本番の固定仕様へ拡張しない。 */
function observe(operation) {
  try { return { ok: operation() }; }
  catch (error) {
    if (!(error instanceof RangeError || error instanceof TypeError)) throw error;
    return { error: { name: error.name, message_units: units(error.message), message_scope: error instanceof TypeError ? 'Node engine wording' : 'original fixed validation message' } };
  }
}

/** deviceの値と、Rustの値型では再現しない参照identityを分離する。 */
function deviceCases(module) {
  const ccsids = [37, 273, 930, 5026, 939, 5035, 931, 1399, 0, 290, 1027, 1208, 300, 16684, 99999, 4294967295];
  const variants = [undefined, 'katakana', 'katakana-ex'];
  const cases = ccsids.flatMap(ccsid => variants.map(variant => {
    const result = module.deviceEnvFor(ccsid, variant);
    return { ccsid, variant: tagged(variant), expected: result === undefined ? null : {
      kbd_type: result.kbdType, code_page: result.codePage, char_set: result.charSet,
    }, scope: 'rust_replay' };
  }));
  const pairs = [
    ...ccsids.slice(0, 8).map(ccsid => [[ccsid, undefined], [ccsid, undefined]]),
    [[930, 'katakana'], [930, 'katakana']], [[930, undefined], [930, 'katakana-ex']],
    [[930, undefined], [930, 'katakana']], [[5026, undefined], [5026, 'katakana']],
    [[939, undefined], [939, 'katakana']], [[930, undefined], [5026, undefined]],
  ];
  return { cases, identity: { scope: 'js_reference_only', rust_replay: false,
    observations: pairs.map(([left, right]) => ({ left: { ccsid: left[0], variant: tagged(left[1]) }, right: { ccsid: right[0], variant: tagged(right[1]) }, same: module.deviceEnvFor(...left) === module.deviceEnvFor(...right) })),
    boundary: 'Rust DeviceEnv returns values; no shared mutable JS object identity claim' } };
}

/** フォントの静的文字列を全部保存し、実環境の導入判定は行わない。 */
function fontCases(module) {
  return {
    standard_stack: module.STD_MONO_STACK,
    entries: module.EVIDENCE_FONTS.map(entry => ({ ...entry })),
    indexes: [undefined, '', ...module.EVIDENCE_FONTS.map(entry => entry.id), 'BIZUD', 'missing', ' system ']
      .map(id => ({ id: tagged(id), expected: module.evidenceFontIndex(id) })),
  };
}

const messages = [
  ['text', units(' SYNTHETIC\n')], ['empty', []], ['lone_high', [0xd800]], ['lone_low', [0xdc00]],
  ['supplementary', [0xd83d, 0xde00]], ['mixed', [65, 0xd800, 66, 0xd83d, 0xde00, 67, 0xdc00]],
];

/** codeもUTF16で保持し、未知の非整形式codeをlossyな別codeへ変えない。 */
function socketCases(module) {
  const codes = [
    ...['EHOSTUNREACH', 'ENETUNREACH', 'ETIMEDOUT', 'ECONNREFUSED', 'ENOTFOUND', 'EAI_AGAIN', 'ECONNRESET', 'EPIPE'].map(value => [value, value]),
    ['undefined', undefined], ['unknown', 'UNKNOWN'], ['empty', ''], ['lowercase', 'econnreset'], ['whitespace', ' ECONNRESET '],
    ['lone_high', text([0xd800])], ['lone_low', text([0xdc00])], ['paired', text([0xd83d, 0xde00])], ['mixed', 'EPIPE' + text([0xd800])], ['null', null],
  ];
  const allMessages = [...messages, ['already_hinted', units('SYNTHETIC — 接続が閉じられました')]];
  return { cases: codes.flatMap(([label, code]) => allMessages.map(([messageId, message_units]) => {
    const hint = module.describeSocketError(code);
    return { id: `${label}:${messageId}`, code: tagged(code), message_units,
      description_units: hint === undefined ? null : units(hint), expected_units: units(module.withSocketHint(text(message_units), code)),
      scope: code === null ? 'js_runtime_only' : 'rust_replay' };
  })) };
}

/** TS宣言内の数値と、JSのboxing/null動作を区別して観測する。 */
function keepAliveCases(module) {
  const cases = [];
  function add(id, input, scope) {
    const encoded = tagged(input);
    cases.push({ id, input: encoded, scope, outcome: observe(() => module.tcpKeepAliveArgs(restore(encoded))) });
  }
  add('default_undefined', undefined, 'rust_replay');
  add('default_empty', {}, 'rust_replay');
  add('explicit', { initialDelayMs: 30000, intervalMs: 10000, count: 6 }, 'rust_replay');
  const values = [
    ['undefined', undefined], ['null', null], ['nan', NaN], ['positive_infinity', Infinity], ['negative_infinity', -Infinity],
    ['negative_zero', -0], ['zero', 0], ['negative', -1], ['below_time', 999], ['time_min', 1000], ['nonsecond', 1001],
    ['fractional_second', 1500], ['below_time_max', 32766000], ['time_max', 32767000], ['above_time_max', 32768000],
    ['fractional', 0.5], ['fractional_time', 1000.5], ['safe_max', Number.MAX_SAFE_INTEGER], ['above_safe_max', Number.MAX_SAFE_INTEGER + 1],
    ['one', 1], ['two', 2], ['count_below_max', 126], ['count_max', 127], ['count_above_max', 128],
    ['string', '1000'], ['boolean', true], ['array', []], ['object', {}],
  ];
  for (const field of ['initialDelayMs', 'intervalMs', 'count']) for (const [label, value] of values) {
    add(`${field}:${label}`, { [field]: value }, value === undefined || typeof value === 'number' ? 'rust_replay' : 'js_runtime_only');
  }
  add('priority_all_invalid', { initialDelayMs: 0, intervalMs: 0, count: 0 }, 'rust_replay');
  add('priority_interval_before_count', { initialDelayMs: 1000, intervalMs: 0, count: 0 }, 'rust_replay');
  add('priority_count_after_valid_times', { initialDelayMs: 1000, intervalMs: 1000, count: 0 }, 'rust_replay');
  add('null_fields_use_defaults', { initialDelayMs: null, intervalMs: null, count: null }, 'js_runtime_only');
  add('unknown_field_ignored', { extra: true }, 'js_runtime_only');
  for (const [label, value] of [['null', null], ['zero', 0], ['negative_zero', -0], ['nan', NaN], ['infinity', Infinity], ['boolean', false], ['array', []], ['string', 'SYNTHETIC']]) {
    add(`container:${label}`, value, 'js_runtime_only');
  }
  return { defaults: { ...module.TCP_KEEPALIVE_DEFAULTS }, cases,
    boundary: 'Only rust_replay rows map to typed Option<f64> options. Null/nonnumeric fields and undeclared containers remain JS observations for parent:T13.' };
}

/** callbackイベントをその場で値化し、後のbindings変更で過去の観測を変えない。 */
function eventSink(events, getIndex, name, enabled, factoryHook, methodHook) {
  return bindings => {
    events.push({ operation: getIndex(), kind: 'factory', sink: name, bindings: tagged(bindings) });
    factoryHook?.(bindings);
    const method = (level, message) => {
      events.push({ operation: getIndex(), kind: 'method', sink: name, method: level,
        ...(level === 'isDebugEnabled' ? { result: enabled } : { message_units: units(message) }) });
      methodHook?.(level, message);
      return enabled;
    };
    return { debug: m => { method('debug', m); }, info: m => { method('info', m); }, warn: m => { method('warn', m); }, error: m => { method('error', m); }, isDebugEnabled: () => method('isDebugEnabled') };
  };
}

/** 保存した操作列を原版へ実行し、factory回数も出力から独立して記録する。 */
function loggerSequence(module) {
  const initial_bindings = {
    main: tagged({ component: 'early', count: 42, enabled: false, nullable: null, optional: undefined,
      raw: text([0xd800, 65, 0xdc00]), special: NaN,
      nested: { array: ['nested', text([0xdc00]), true, 7, null], value: 'SYNTHETIC' } }),
    empty: tagged({}),
  };
  const operations = [
    { op: 'create', handle: 'early', bindings: 'main' },
    { op: 'emit', handle: 'early', level: 'debug', message_units: units('silent-before-set') },
    { op: 'query', handle: 'early' }, { op: 'set', sink: 'A' },
    { op: 'create', handle: 'late', bindings: 'main' }, { op: 'create', handle: 'empty', bindings: 'empty' },
    { op: 'extract', handle: 'early', level: 'debug', function: 'saved_debug' },
    { op: 'query', handle: 'early' },
    ...['debug', 'info', 'warn', 'error'].map(level => ({ op: 'emit', handle: 'early', level, message_units: units(`level-${level}`) })),
    { op: 'mutate', bindings: 'main', key: units('component'), value: fromText('changed') },
    { op: 'mutate', bindings: 'main', key: units('count'), value: tagged(-0) },
    { op: 'mutate', bindings: 'main', key: units('nested'), value: tagged({ text: text([0xdc00]), value: true }) },
    { op: 'mutate', bindings: 'main', key: units('nullable'), remove: true },
    { op: 'set', sink: 'B' }, { op: 'query', handle: 'late' },
    { op: 'call_extracted', function: 'saved_debug', message_units: [0xd800] },
    ...['debug', 'info', 'warn', 'error'].flatMap(level => messages.map(([label, message_units], index) => ({ op: 'emit', handle: index % 2 ? 'early' : 'late', level, message_units, case: label }))),
    { op: 'emit', handle: 'empty', level: 'warn', message_units: units('empty-bindings') },
    { op: 'emit', handle: 'default', level: 'info', message_units: [0xdc00] },
    { op: 'query', handle: 'default' }, { op: 'reset' },
    { op: 'call_extracted', function: 'saved_debug', message_units: units('silent-after-reset') },
    { op: 'emit', handle: 'early', level: 'error', message_units: [0xd800] }, { op: 'query', handle: 'early' },
    { op: 'set', sink: 'A' }, { op: 'call_extracted', function: 'saved_debug', message_units: [0xd83d, 0xde00] },
  ];
  const bindings = Object.fromEntries(Object.entries(initial_bindings).map(([key, value]) => [key, restore(value)]));
  const handles = new Map([['default', module.log]]);
  const extracted = new Map();
  const events = [];
  const results = [];
  let operation = -1;
  const sinks = { A: eventSink(events, () => operation, 'A', true), B: eventSink(events, () => operation, 'B', false) };
  module.resetLogSink();
  try {
    for (const [index, step] of operations.entries()) {
      operation = index;
      const before = events.filter(event => event.kind === 'factory').length;
      let query;
      switch (step.op) {
        case 'create': handles.set(step.handle, module.childLog(bindings[step.bindings])); break;
        case 'set': module.setLogSink(sinks[step.sink]); break;
        case 'reset': module.resetLogSink(); break;
        case 'emit': handles.get(step.handle)[step.level](text(step.message_units)); break;
        case 'query': query = handles.get(step.handle).isDebugEnabled(); break;
        case 'extract': extracted.set(step.function, handles.get(step.handle)[step.level]); break;
        case 'call_extracted': extracted.get(step.function)(text(step.message_units)); break;
        case 'mutate': {
          const object = bindings[step.bindings];
          if (step.remove) delete object[text(step.key)];
          else object[text(step.key)] = restore(step.value);
          break;
        }
        default: throw new Error('unknown synthetic logger operation');
      }
      results.push({ operation: index, factory_calls: events.filter(event => event.kind === 'factory').length - before,
        ...(step.op === 'query' ? { query } : {}) });
    }
    return { id: 'live-factory-and-bindings', scope: 'rust_replay', initial_bindings,
      sinks: { A: { debug_enabled: true }, B: { debug_enabled: false } }, operations, events, results };
  } finally {
    module.resetLogSink();
  }
}

/** JSの例外identityはRust panicと同一視せず、原版の伝播を別観測にする。 */
function loggerExceptions(module) {
  const observations = [];
  const marker = new Error(text([83, 89, 78, 0xd800]));
  for (const mode of ['factory_throws', 'method_throws']) {
    const events = [];
    const outcomes = [];
    let operation = -1;
    const logger = module.childLog({ component: 'exception' });
    module.resetLogSink();
    module.setLogSink(bindings => {
      events.push({ operation, kind: 'factory', bindings: tagged(bindings) });
      if (mode === 'factory_throws') throw marker;
      const fail = method => {
        events.push({ operation, kind: 'method', method });
        throw marker;
      };
      return { debug: () => fail('debug'), info: () => fail('info'), warn: () => fail('warn'), error: () => fail('error'), isDebugEnabled: () => fail('isDebugEnabled') };
    });
    try {
      for (const [index, method] of ['debug', 'info', 'warn', 'error', 'isDebugEnabled'].entries()) {
        operation = index;
        let error;
        try { logger[method](text([0xdc00])); }
        catch (caught) { if (caught !== marker) throw caught; error = { same_marker: true, name: caught.name, message_units: units(caught.message) }; }
        outcomes.push({ method, ...(method !== 'isDebugEnabled' ? { message_units: [0xdc00] } : {}), error: error ?? null });
      }
      observations.push({ id: mode, scope: 'original_exception_observation', rust_replay: false, events, outcomes,
        boundary: 'JS Error identity/exception propagation; Rust callback panic is tested separately' });
    } finally {
      module.resetLogSink();
    }
  }
  return observations;
}

/** 途中のsink交換が現在callを移し替えず、次/再入callへ反映することを観測する。 */
function loggerReentry(module) {
  const observations = [];
  for (const mode of ['factory', 'method']) {
    const events = [];
    let operation = 0;
    const logger = module.childLog({ component: 'reentry' });
    const next = eventSink(events, () => operation, 'B', false);
    const reenter = () => { module.setLogSink(next); logger.info(text([78, 0xdc00])); };
    module.resetLogSink();
    module.setLogSink(eventSink(events, () => operation, 'A', true,
      mode === 'factory' ? reenter : undefined,
      mode === 'method' ? method => { if (method === 'debug') reenter(); } : undefined));
    try {
      logger.debug(text([79, 0xd800]));
      operation = 1;
      logger.warn(text([70, 0xd83d, 0xde00]));
      observations.push({ id: `${mode}_reentry`, scope: 'original_synchronous_reentry',
        behavior: `A ${mode} replaces sink with B, emits nested info, then next top-level call observes B`,
        calls: [{ method: 'debug', message_units: [79, 0xd800] }, { method: 'warn', message_units: [70, 0xd83d, 0xde00] }],
        nested_message_units: [78, 0xdc00], events });
    } finally {
      module.resetLogSink();
    }
  }
  return observations;
}

/** 全ての文字列が整形式JSON文字列であり、非finiteや秘密の混入がないことを検査する。 */
function checkSerializable(value, sourceRoot, output) {
  function visit(item) {
    if (typeof item === 'number' && !Number.isFinite(item)) throw new Error('untagged nonfinite number');
    if (typeof item === 'number' && Object.is(item, -0)) throw new Error('untagged negative zero');
    if (typeof item === 'string') {
      if (item.includes(sourceRoot) || item.includes(output)) throw new Error('absolute path in fixture');
      for (let i = 0; i < item.length; i++) {
        const unit = item.charCodeAt(i);
        if (unit >= 0xd800 && unit <= 0xdbff) {
          const next = item.charCodeAt(++i);
          if (!(next >= 0xdc00 && next <= 0xdfff)) throw new Error('raw surrogate in fixture string');
        } else if (unit >= 0xdc00 && unit <= 0xdfff) throw new Error('raw surrogate in fixture string');
      }
    } else if (item && typeof item === 'object') {
      for (const [key, child] of Object.entries(item)) { visit(key); visit(child); }
    }
  }
  visit(value);
}

/** 原版外の新規snapshotへ、全採取成功後にだけ書く。 */
async function main() {
  const [sourceArg, outputArg, ...extra] = process.argv.slice(2);
  if (!sourceArg || !outputArg || extra.length) throw new Error('usage');
  for (const key of Object.keys(process.env)) if (!['PATH', 'SYSTEMROOT', 'WINDIR'].includes(key.toUpperCase())) delete process.env[key];
  const root = await realpath(resolve(sourceArg));
  const requested = resolve(outputArg);
  const output = join(await realpath(dirname(requested)), basename(requested));
  const local = relative(root, output);
  if (!local || (!isAbsolute(local) && local !== '..' && !local.startsWith(`..${sep}`))) throw new Error('output inside original');
  try { await lstat(output); throw new Error('output exists'); } catch (error) { if (error.code !== 'ENOENT') throw error; }
  const source_commit = execFileSync('git', ['-C', root, 'rev-parse', 'HEAD'], { encoding: 'utf8' }).trim();
  const tracked = execFileSync('git', ['-C', root, 'ls-files', '-z'], { encoding: 'utf8' }).split('\0');
  const originals = tracked.filter(path => path.startsWith('packages/base/src/') && path.endsWith('.ts')).sort();
  if (!originals.length) throw new Error('reference source unavailable');
  const paths = ['packages/base/package.json', ...originals.flatMap(path => [path,
    path.replace('/src/', '/dist/').replace(/\.ts$/, '.js'), path.replace('/src/', '/dist/').replace(/\.ts$/, '.d.ts')])].sort();
  const sources = {};
  for (const path of paths) {
    const actual = await realpath(join(root, path));
    const rel = relative(root, actual);
    if (isAbsolute(rel) || rel === '..' || rel.startsWith(`..${sep}`)) throw new Error('source outside original');
    sources[path] = createHash('sha256').update(await readFile(actual)).digest('hex');
  }
  const load = name => import(pathToFileURL(join(root, `packages/base/dist/${name}.js`)).href);
  const device = await load('device-env');
  const fonts = await load('evidence-fonts');
  const errors = await load('errors');
  const tcp = await load('tcp-keepalive');
  const logger = await load('log');
  let fixture;
  try {
    fixture = {
      schema_version: 1, source_commit, oracle_runtime: { node: process.version }, sources,
      scope: 'original pure base support; no host/socket operation, user configuration, app logger, font installation or ACS execution',
      references: {
        device: { file: 'packages/base/src/device-env.ts', symbols: ['deviceEnvFor'] },
        fonts: { file: 'packages/base/src/evidence-fonts.ts', symbols: ['EVIDENCE_FONTS', 'STD_MONO_STACK', 'evidenceFontIndex'] },
        socket: { file: 'packages/base/src/errors.ts', symbols: ['describeSocketError', 'withSocketHint'] },
        keepalive: { file: 'packages/base/src/tcp-keepalive.ts', symbols: ['TCP_KEEPALIVE_DEFAULTS', 'tcpKeepAliveArgs'] },
        logger: { file: 'packages/base/src/log.ts', symbols: ['childLog', 'log', 'setLogSink', 'resetLogSink'] },
      },
      value_model: { strings: 'UTF16 units; no lossy conversion', numbers: 'finite number or explicit nan/infinity/negative_zero special',
        objects: 'sorted entries with UTF16 key units and tagged values; acyclic fixed-key synthetic records only',
        boundaries: 'JS prototype/property-key/function/symbol FFI and JS object identity are not claimed as Rust behavior' },
      device: deviceCases(device), fonts: fontCases(fonts), socket: socketCases(errors), keepalive: keepAliveCases(tcp),
      logger: { sequence: loggerSequence(logger), exceptions: loggerExceptions(logger), reentry: loggerReentry(logger),
        boundary: 'Original single-thread callbacks only; Rust thread/Arc Drop/panic safety is verified by separate native tests' },
    };
  } finally {
    logger.resetLogSink();
  }
  checkSerializable(fixture, root, output);
  const serialized = JSON.stringify(fixture, null, 2) + '\n';
  await mkdir(output);
  await writeFile(join(output, 'fixtures.json'), serialized, { flag: 'wx' });
  process.stderr.write(`base support oracle: device=${fixture.device.cases.length} fonts=${fixture.fonts.entries.length} socket=${fixture.socket.cases.length} keepalive=${fixture.keepalive.cases.length} logger_operations=${fixture.logger.sequence.operations.length} sources=${paths.length}\n`);
}

main().catch(() => { process.stderr.write('Base support oracle failed (check compiled source and a new output directory outside the original)\n'); process.exitCode = 1; });
