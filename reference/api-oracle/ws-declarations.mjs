/** WS宣言の閉包を保存する。実handlerの入力検証や実機での成功とは別の契約。 */
import { join, relative, resolve, sep } from 'node:path';
import { realpathSync } from 'node:fs';

const compare = (a, b) => a < b ? -1 : a > b ? 1 : 0;
const messageFile = 'packages/server/src/ws-messages.ts';

/** 原版のcompiler optionsを読み、型の省略規則を採取側で緩めない。 */
function compilerConfiguration(context) {
  const { ts } = context;
  const file = join(context.root, 'packages/server/tsconfig.json');
  const config = ts.readConfigFile(file, path => context.read(path));
  if (config.error) throw new Error('invalid reference compiler configuration');
  const parsed = ts.parseJsonConfigFileContent(config.config, {
    ...ts.sys, readFile: path => context.read(path),
  }, join(context.root, 'packages/server'), undefined, file);
  if (parsed.errors.length) throw new Error('invalid reference compiler options');
  // emitせず、仮想ファイルをrootDir制限の外部入力と誤判定させない。
  const options = {
    ...parsed.options, noEmit: true, composite: false, rootDir: undefined,
    declaration: false, declarationMap: false, sourceMap: false,
    incremental: false, tsBuildInfoFile: undefined,
  };
  return { rootNames: parsed.fileNames, options };
}

/** 型名の印字はpathを含むことがあるため、単純なsymbol名だけを保存する。 */
function simpleName(symbol) {
  const name = symbol?.getName();
  return name && /^[A-Za-z_$][\w$]*$/.test(name) && !name.startsWith('__') ? name : undefined;
}

/** Compiler APIが解決した型を、参照IDで循環も表せる辞書へ変換する。 */
function collectModel(context, program) {
  const { ts } = context;
  const checker = program.getTypeChecker();
  const source = program.getSourceFile(join(context.root, messageFile));
  if (!source) throw new Error('WS declaration source unavailable');
  const ids = new Map();
  const nodes = {};
  const unsupported = [];

  /** 出所はcompilerが実際に読んだ宣言を指し、同じ内容をfingerprintへ登録する。 */
  function sourceOf(declaration) {
    if (!declaration) return null;
    const file = declaration.getSourceFile();
    const path = relative(context.root, realpathSync(file.fileName)).split(sep).join('/');
    context.read(path);
    return { file: path, line: file.getLineAndCharacterOfPosition(declaration.getStart(file)).line + 1 };
  }

  /** 未対応の情報はnodeに紐付けて残し、通常試験が検知できるようにする。 */
  function unsupportedAt(id, reason) {
    unsupported.push({ node: id, reason });
  }

  /** プロパティの順序とunionの順序は原版checkerの結果を保つ。 */
  function visit(type) {
    if (ids.has(type)) return ids.get(type);
    const id = `n${String(ids.size).padStart(4, '0')}`;
    ids.set(type, id);
    const node = {};
    nodes[id] = node;
    const name = simpleName(type.aliasSymbol) ?? simpleName(type.getSymbol());
    if (name) node.name = name;
    if (type.flags & ts.TypeFlags.StringLiteral) Object.assign(node, { kind: 'literal', value: type.value });
    else if (type.flags & ts.TypeFlags.NumberLiteral) Object.assign(node, { kind: 'literal', value: type.value });
    else if (type.flags & ts.TypeFlags.BooleanLiteral) Object.assign(node, { kind: 'literal', value: type.intrinsicName === 'true' });
    else if (type.flags & ts.TypeFlags.String) node.kind = 'string';
    else if (type.flags & ts.TypeFlags.Number) node.kind = 'number';
    else if (type.flags & ts.TypeFlags.Boolean) node.kind = 'boolean';
    else if (type.flags & ts.TypeFlags.Null) node.kind = 'null';
    else if (type.flags & ts.TypeFlags.Undefined) node.kind = 'undefined';
    else if (type.isUnion()) Object.assign(node, { kind: 'union', members: type.types.map(visit) });
    else if (checker.isTupleType(type)) {
      Object.assign(node, { kind: 'unsupported', reason: 'tuple', type_arguments: checker.getTypeArguments(type).map(visit) });
      unsupportedAt(id, 'tuple');
    } else if (checker.isArrayType(type)) {
      const arguments_ = checker.getTypeArguments(type);
      if (arguments_.length !== 1) {
        Object.assign(node, { kind: 'unsupported', reason: 'array_type_arguments' });
        unsupportedAt(id, 'array_type_arguments');
      } else Object.assign(node, { kind: 'array', element: visit(arguments_[0]) });
    } else if (type.flags & ts.TypeFlags.Object || type.isIntersection()) {
      node.kind = 'object';
      if (checker.getSignaturesOfType(type, ts.SignatureKind.Call).length) unsupportedAt(id, 'call_signature');
      if (checker.getSignaturesOfType(type, ts.SignatureKind.Construct).length) unsupportedAt(id, 'construct_signature');
      if (checker.getIndexInfosOfType(type).length) unsupportedAt(id, 'index_signature');
      node.properties = checker.getPropertiesOfType(type).map(property => {
        const declaration = property.valueDeclaration ?? property.declarations?.[0];
        if (!declaration) {
          unsupportedAt(id, 'property_without_declaration');
          return { name: property.getName(), type: null, optional: !!(property.flags & ts.SymbolFlags.Optional), source: null };
        }
        return {
          name: property.getName(), type: visit(checker.getTypeOfSymbolAtLocation(property, declaration)),
          optional: !!(property.flags & ts.SymbolFlags.Optional), source: sourceOf(declaration),
        };
      });
    } else {
      Object.assign(node, { kind: 'unsupported', reason: 'type_flags', flags: type.flags });
      unsupportedAt(id, 'type_flags');
    }
    return id;
  }

  const directions = {};
  for (const [direction, unionName] of [['client', 'WsClientMessage'], ['server', 'WsServerMessage']]) {
    const declaration = source.statements.find(node => ts.isTypeAliasDeclaration(node) && node.name.text === unionName);
    if (!declaration) throw new Error('WS union declaration unavailable');
    const type = checker.getTypeAtLocation(declaration);
    if (!type.isUnion()) throw new Error('WS root must be a discriminated union');
    const root = visit(type);
    const variants = type.types.map(member => {
      const discriminator = member.getProperty('type');
      if (!discriminator) throw new Error('WS variant discriminator unavailable');
      const discriminatorType = checker.getTypeOfSymbolAtLocation(discriminator, declaration);
      if (!(discriminatorType.flags & ts.TypeFlags.StringLiteral)) throw new Error('WS discriminator must be a string literal');
      return {
        id: `${direction}:${discriminatorType.value}`, type: discriminatorType.value,
        node: visit(member), source: sourceOf(member.getSymbol()?.declarations?.[0] ?? discriminator.declarations?.[0]),
      };
    });
    if (new Set(variants.map(v => v.type)).size !== variants.length) throw new Error('duplicate WS discriminator');
    directions[direction] = { union: unionName, node: root, source: sourceOf(declaration), variants };
  }
  return { directions, nodes, unsupported };
}

/** 必須値だけの合成値を作る。これは受理の判定器ではなく、コンパイラへ渡す入力生成。 */
function minimalValue(nodes, id, active = new Set()) {
  const node = nodes[id];
  if (!node || active.has(id)) throw new Error('witness cannot synthesize required recursion');
  const next = new Set([...active, id]);
  switch (node.kind) {
    case 'literal': return node.value;
    case 'string': return 'synthetic';
    case 'number': return 0;
    case 'boolean': return false;
    case 'null': return null;
    case 'array': return [];
    case 'object': return Object.fromEntries(node.properties.filter(p => !p.optional).map(p => [p.name, minimalValue(nodes, p.type, next)]));
    case 'union': {
      for (const member of node.members) {
        if (nodes[member].kind === 'undefined') continue;
        try { return minimalValue(nodes, member, next); } catch { /* 次の表現可能なmemberを試す。 */ }
      }
      throw new Error('witness union has no JSON representation');
    }
    default: throw new Error('witness type is not representable');
  }
}

/** optional booleanには不在/false/true/nullを渡し、literal trueとの違いもTSに判定させる。 */
function hasBoolean(nodes, id) {
  const node = nodes[id];
  return node.kind === 'boolean' || (node.kind === 'literal' && typeof node.value === 'boolean') ||
    (node.kind === 'union' && node.members.some(member => hasBoolean(nodes, member)));
}

/** 49種の最小入力と、省略/false/nullを取り違えやすい宣言境界を合成する。 */
function createWitnesses(model) {
  const witnesses = [];
  for (const [direction, descriptor] of Object.entries(model.directions)) for (const variant of descriptor.variants) {
    let payload;
    try { payload = minimalValue(model.nodes, variant.node); }
    catch {
      witnesses.push({ id: `${variant.id}:minimal`, direction, variant: variant.type, kind: 'minimal',
        synthesis_status: 'unavailable', reason: 'unsupported_type_or_required_cycle' });
      continue;
    }
    witnesses.push({ id: `${variant.id}:minimal`, direction, variant: variant.type, kind: 'minimal', payload });
    for (const property of model.nodes[variant.node].properties) {
      if (!property.optional || !hasBoolean(model.nodes, property.type)) continue;
      for (const [label, value] of [['absent', undefined], ['false', false], ['true', true], ['null', null]]) {
        witnesses.push({
          id: `${variant.id}:${property.name}:${label}`, direction, variant: variant.type,
          kind: 'optional_boolean', field_path: [property.name], presence: label,
          payload: value === undefined ? structuredClone(payload) : { ...structuredClone(payload), [property.name]: value },
        });
      }
    }
  }
  const reserved = witnesses.find(w => w.id === 'server:reserved:minimal');
  if (reserved?.payload) for (const [label, value] of [['absent', undefined], ['string', 'synthetic'], ['null', null]]) {
    witnesses.push({ id: `server:reserved:by:${label}`, direction: 'server', variant: 'reserved',
      kind: 'optional_string', field_path: ['by'], presence: label,
      payload: value === undefined ? structuredClone(reserved.payload) : { ...structuredClone(reserved.payload), by: value } });
  }
  const frame = witnesses.find(w => w.id === 'server:vt-frame:minimal');
  if (frame?.payload) for (const [label, value] of [['absent', undefined], ['true', true], ['false', false], ['null', null]]) {
    const payload = structuredClone(frame.payload);
    payload.frame.styles = [value === undefined ? {} : { bold: value }];
    witnesses.push({ id: `server:vt-frame:bold:${label}`, direction: 'server', variant: 'vt-frame',
      kind: 'optional_literal_true', field_path: ['frame', 'styles', 0, 'bold'], presence: label, payload });
  }
  // 型宣言が実行時のキー/整数/排他条件より広い例も、宣言としてのみ観測する。
  for (const [id, direction, payload] of [
    ['error-internal-code', 'server', { type: 'error', code: 'INTERNAL_ERROR', message: 'synthetic', fatal: true }],
    ['vt-input-multiple', 'client', { type: 'vt-input', key: 'Enter', paste: 'synthetic' }],
    ['key-fractional-field', 'client', { type: 'key', key: 'Enter', fields: [{ field: 0.5, value: 'synthetic' }] }],
    ['history-client', 'client', { type: 'watch-history', watchId: 'synthetic' }],
    ['history-server-incomplete', 'server', { type: 'watch-history', watchId: 'synthetic' }],
  ]) witnesses.push({ id: `${direction}:${id}`, direction, variant: payload.type, kind: 'declaration_boundary', payload });
  return witnesses;
}

/** 仮想sourceの代入診断を観測する。import/解決エラーはケースの拒否としてごまかさない。 */
function checkWitnesses(context, configuration, originalProgram, witnesses) {
  const { ts } = context;
  const virtualFile = join(context.root, 'packages/server/src/__api_contract_witness__.ts');
  if (ts.sys.fileExists(virtualFile)) throw new Error('virtual WS witness name already exists');
  let text = 'import type { WsClientMessage, WsServerMessage } from "./ws-messages.js";\n';
  const ranges = [];
  for (const witness of witnesses) {
    if (!Object.hasOwn(witness, 'payload')) continue;
    const start = text.length;
    const type = witness.direction === 'client' ? 'WsClientMessage' : 'WsServerMessage';
    text += `const witness_${ranges.length}: ${type} = ${JSON.stringify(witness.payload)};\n`;
    ranges.push({ start, end: text.length, witness });
  }
  const host = ts.createCompilerHost(configuration.options);
  host.getCurrentDirectory = () => context.root;
  const defaultGetSourceFile = host.getSourceFile.bind(host);
  const defaultReadFile = host.readFile.bind(host);
  const defaultFileExists = host.fileExists.bind(host);
  const canonical = path => {
    const value = resolve(path).split(sep).join('/');
    return ts.sys.useCaseSensitiveFileNames ? value : value.toLowerCase();
  };
  const samePath = path => canonical(path) === canonical(virtualFile);
  host.fileExists = path => samePath(path) || defaultFileExists(path);
  host.readFile = path => samePath(path) ? text : defaultReadFile(path);
  host.getSourceFile = (path, languageVersion, onError, shouldCreateNewSourceFile) => samePath(path)
    ? ts.createSourceFile(path, text, languageVersion, true)
    : defaultGetSourceFile(path, languageVersion, onError, shouldCreateNewSourceFile);
  const program = ts.createProgram([...configuration.rootNames, virtualFile], configuration.options, host, originalProgram);
  const source = program.getSourceFile(virtualFile);
  if (!source) throw new Error('virtual WS witness source unavailable');
  const diagnostics = ts.getPreEmitDiagnostics(program);
  const caseDiagnostics = new Map(ranges.map(range => [range.witness.id, []]));
  // これらは型代入の不適合。名前解決/構文/設定の問題は安全な拒否例に数えない。
  const assignmentCodes = new Set([2322, 2353, 2375, 2739, 2740, 2741]);
  for (const diagnostic of diagnostics) {
    const range = diagnostic.file === source && diagnostic.start !== undefined
      ? ranges.find(item => diagnostic.start >= item.start && diagnostic.start < item.end) : undefined;
    if (!range || !assignmentCodes.has(diagnostic.code)) throw new Error('WS witness compiler infrastructure diagnostic');
    caseDiagnostics.get(range.witness.id).push(diagnostic.code);
  }
  for (const range of ranges) {
    const codes = [...new Set(caseDiagnostics.get(range.witness.id))].sort((a, b) => a - b);
    Object.assign(range.witness, { synthesis_status: 'generated', observation: 'typescript_assignment', accepted: codes.length === 0, diagnostic_codes: codes });
  }
  // TSが読み込んだ宣言とsourceも記録する。仮想sourceは存在せず、fingerprint対象にしない。
  for (const file of program.getSourceFiles()) if (!samePath(file.fileName)) context.read(file.fileName);
}

/** 型閉包とwitnessを採り、metadata確定は呼出元に委ねる。 */
export async function collectWsDeclarations(context) {
  const configuration = compilerConfiguration(context);
  const host = context.ts.createCompilerHost(configuration.options);
  // @typesの探索も参照rootへ固定し、CLIを起動したdirectoryへ依存させない。
  host.getCurrentDirectory = () => context.root;
  const program = context.ts.createProgram(configuration.rootNames, configuration.options, host);
  if (context.ts.getPreEmitDiagnostics(program).length) throw new Error('reference WS compiler baseline is not clean');
  const model = collectModel(context, program);
  const witnesses = createWitnesses(model);
  checkWitnesses(context, configuration, program, witnesses);
  return {
    scope: 'declaration-only; synthetic fresh object literal assignments, not runtime handler or host observations',
    text_model: {
      declaration_strings: 'TypeScript string; no narrowing or lossy conversion is applied',
      witness_strings: 'well-formed Unicode synthetic text only',
      unpaired_surrogates: 'not covered by these payload witnesses; raw JSON observations belong to work:T3 and compatibility to parent:T13',
    },
    compiler_options: {
      strict: configuration.options.strict,
      exact_optional_property_types: configuration.options.exactOptionalPropertyTypes,
      no_unchecked_indexed_access: configuration.options.noUncheckedIndexedAccess,
    },
    directions: model.directions, nodes: model.nodes,
    unsupported: model.unsupported.sort((a, b) => compare(`${a.node}:${a.reason}`, `${b.node}:${b.reason}`)),
    witnesses,
    coverage: {
      declarations: 'TypeChecker closure of both WS unions',
      witnesses: 'TypeScript semantic diagnostics for synthetic JSON values; no default insertion',
      runtime_handlers_executed: false, host_observed: false,
      follow_up: 'work:T3 runtime fixtures; parent:T10/T11/T12/T13 feature and server implementation',
    },
  };
}
