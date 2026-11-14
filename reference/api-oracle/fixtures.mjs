/** 原版を空の合成構成で実行する。実session/ホスト/秘密/印刷には触れない。 */
import net from 'node:net';
import dgram from 'node:dgram';
import dns from 'node:dns';
import { syncBuiltinESMExports } from 'node:module';
import { mkdtemp, writeFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

const source = (file, symbol) => ({ file: `packages/server/src/${file}.ts`, symbol });
const compare = (a, b) => a < b ? -1 : a > b ? 1 : 0;

/** 登録元を指し、認証middleware等の横断処理の完全なcall graphとは区別する。 */
function httpSource(path) {
  if (path === '/api/admin/users') return source('admin', 'registerAdminRoutes');
  if (path === '/api/sessions') return source('session-routes', 'registerSessionRoutes');
  if (path === '/api/hllapi') return source('hllapi-routes', 'registerHllapiRoutes');
  if (path.startsWith('/api/systems') || path === '/api/sessions-config') return source('config-routes', 'registerConfigRoutes');
  return source('app', 'buildApp');
}

/** 例外をhandlerが捕まえても、network試行があれば採取全体を失敗させる。 */
export async function withNetworkDenied(collect) {
  const saved = [];
  const attempts = [];
  function deny(target, property, name) {
    const descriptor = Object.getOwnPropertyDescriptor(target, property);
    if (!descriptor || typeof descriptor.value !== 'function') throw new Error('network guard target unavailable');
    saved.push({ target, property, descriptor, name });
    Object.defineProperty(target, property, { ...descriptor, value() {
      attempts.push(name);
      throw new Error('network forbidden during API oracle collection');
    } });
  }
  let value;
  let failed = false;
  let failure;
  try {
    deny(net.Socket.prototype, 'connect', 'net.Socket.connect');
    deny(net.Server.prototype, 'listen', 'net.Server.listen');
    for (const name of ['bind', 'connect', 'send']) deny(dgram.Socket.prototype, name, `dgram.Socket.${name}`);
    for (const [object, prefix] of [[dns, 'dns'], [dns.promises, 'dns.promises'],
      [dns.Resolver.prototype, 'dns.Resolver'], [dns.promises.Resolver.prototype, 'dns.promises.Resolver']]) {
      for (const key of Object.getOwnPropertyNames(object).sort(compare)) {
        if (/^(?:lookup|resolve|reverse)/.test(key) && typeof object[key] === 'function') deny(object, key, `${prefix}.${key}`);
      }
    }
    syncBuiltinESMExports();
    value = await collect();
  } catch (error) {
    failed = true;
    failure = error;
  } finally {
    for (const entry of saved.toReversed()) Object.defineProperty(entry.target, entry.property, entry.descriptor);
    syncBuiltinESMExports();
  }
  if (attempts.length) throw new Error('network attempt detected during API oracle collection');
  if (failed) throw failure;
  return { value, network_guard: { attempt_count: 0, guarded_operations: saved.map(entry => entry.name).sort(compare) } };
}

/** 応答はJSON本文と安定したcontent-typeのみ。Cookie/Authorizationは保存しない。 */
async function httpRequest(app, request, token) {
  const headers = { ...(request.body !== undefined || request.raw_body !== undefined ? { 'content-type': 'application/json' } : {}) };
  if (token !== undefined) headers.authorization = `Bearer ${token}`;
  const response = await app.request(request.path, {
    method: request.method, headers,
    ...(request.raw_body !== undefined ? { body: request.raw_body } : request.body !== undefined ? { body: JSON.stringify(request.body) } : {}),
  });
  return { status: response.status, content_type: response.headers.get('content-type'), body: await response.json() };
}

/** API入力/出力に秘密を持たせない。漏れた場合は正規化で隠さず採取を止める。 */
function assertNoPrivateValues(value, forbiddenValues) {
  const text = JSON.stringify(value);
  if (forbiddenValues.some(secret => secret && text.includes(secret))) throw new Error('private value appeared in API fixture');
  function visit(item) {
    if (item === null || typeof item !== 'object') return;
    for (const [key, child] of Object.entries(item)) {
      if (/^(?:password|passwordEnc|passwordHash|token|tokenHashes|secretEnc|authorization|cookie|set-cookie)$/i.test(key)) {
        throw new Error('private field appeared in API fixture');
      }
      visit(child);
    }
  }
  visit(value);
}

/** 空構成の5APIを、既存Rust初期APIとの比較用に採取する。 */
async function collectBootstrap(modules) {
  const deps = modules.deps();
  try {
    const app = modules.buildApp(deps);
    const cases = [];
    for (const path of ['/healthz', '/api/me', '/api/version', '/api/systems', '/api/sessions-config']) {
      const request = { method: 'GET', path };
      cases.push({ id: `bootstrap:${path}`, role: 'off', surface: `GET ${path}`, request,
        response: await httpRequest(app, request), source: source('app', 'buildApp'), scope: 'empty in-memory configuration; version 0.1.0' });
    }
    return cases;
  } finally {
    await deps.sessions.closeAll();
  }
}

/** 合成server設定の可視性と編集権限を、所有する一時ファイルだけで観測する。 */
async function collectHttp(modules, temporary, auth, tokens) {
  const seed = {
    systems: [{ id: 'TESTSYS', name: 'TESTSYS', host: 'example.invalid', tls: false, signon: { user: 'USER' } }],
    sessions: [{ id: 'TESTSESSION', name: 'TESTSESSION', system: 'TESTSYS', sessionType: 'display' }],
  };
  const cases = [];
  for (const role of ['off', 'admin', 'user', 'unauthenticated']) {
    const path = join(temporary, `${role}.json`);
    await writeFile(path, JSON.stringify(seed), { mode: 0o600, flag: 'wx' });
    const store = modules.ServerConfigStore.fromFile(path);
    const deps = modules.deps(store, role === 'off' ? undefined : auth);
    try {
      const app = modules.buildApp(deps);
      const definitions = [
        ['me', 'GET', '/api/me', 'GET /api/me'],
        ['systems', 'GET', '/api/systems', 'GET /api/systems'],
        ['session-configs', 'GET', '/api/sessions-config', 'GET /api/sessions-config'],
        ['sessions', 'GET', '/api/sessions', 'GET /api/sessions'],
        ['admin-users', 'GET', '/api/admin/users', 'GET /api/admin/users'],
        ['unknown-api', 'GET', '/api/oracle-missing', 'ALL /api/*'],
        ['hllapi-empty-query', 'POST', '/api/hllapi', 'POST /api/hllapi', { function: 10 }],
        ['create-server-system', 'POST', '/api/systems', 'POST /api/systems', { source: 'server', name: 'TESTNEW', host: 'example.invalid', tls: false }],
        ['invalid-server-system', 'POST', '/api/systems', 'POST /api/systems', { source: 'server', name: '', host: 'example.invalid' }],
        ['update-server-system', 'PUT', '/api/systems/srv:TESTSYS', 'PUT /api/systems/:ref', { name: 'TESTSYS', host: 'example.invalid', tls: false }],
      ];
      for (const [label, method, route, surface, body] of definitions) {
        const request = { method, path: route, ...(body === undefined ? {} : { body }) };
        cases.push({ id: `http:${role}:${label}`, role, surface, request,
          response: await httpRequest(app, request, tokens[role]),
          source: httpSource(route),
          scope: 'synthetic server configuration; no secret value, host session, OS destination or encryption operation' });
      }
    } finally {
      await deps.sessions.closeAll();
    }
  }
  return { cases, setup: { server_configuration: seed, persistence: 'owned temporary directory, removed after collection',
    authentication: 'synthetic ADMIN/admin and USER/user; random API tokens and password hashes remain in memory only',
    secret_scope: 'signon presence and synthetic username only; actual encrypted-secret behavior is not exercised' } };
}

/** raw JSONは文字列として保存し、NodeとRustで表現できる文字列の差を隠さない。 */
async function collectWs(modules) {
  const loneRaw = '{"type":"key","key":"' + String.fromCharCode(92) + 'ud83d"}';
  const definitions = [
    ['invalid-json', '{'], ['missing-type', '{}'], ['unknown-type', '{"type":"oracle-unknown"}'],
    ['null', 'null'], ['array', '[]'], ['boolean', 'false'],
    ['open-without-target', '{"type":"open"}', 'open'],
    ['attach-missing-session', '{"type":"open","sessionId":"MISSING"}', 'open'],
    ['key-without-session', '{"type":"key","key":"Enter"}', 'key'],
    ['vt-input-without-session', '{"type":"vt-input","text":"synthetic"}', 'vt-input'],
    ['vt-resize-without-session', '{"type":"vt-resize","rows":24,"cols":80}', 'vt-resize'],
    ['activity', '{"type":"activity"}', 'activity'], ['pong', '{"type":"pong"}', 'pong'],
    ['close', '{"type":"close"}', 'close'],
    ['gui-select-without-session', '{"type":"gui-select","fieldId":1,"choiceIndex":0}', 'gui-select'],
    ['gui-submit-without-session', '{"type":"gui-submit","fieldId":1}', 'gui-submit'],
    ['lone-surrogate-key', loneRaw, 'key'],
  ];
  const cases = [];
  for (const [label, raw_json, message_type] of definitions) {
    const deps = modules.deps();
    const sent = [];
    const connection = new modules.WsConnection(deps, { send: text => sent.push(JSON.parse(text)), close() {} });
    try {
      await connection.handle(raw_json);
      // onSocketCloseもclosedを送る。操作の応答は後始末より前に切り離す。
      cases.push({ id: `ws:${label}`, role: 'off', raw_json, ...(message_type ? { message_type } : {}),
        messages: structuredClone(sent), source: source('ws-handler', 'WsConnection.handle'),
        ...(label === 'null' ? { message_scope: 'Node engine dependent TypeError wording; oracle_runtime.node identifies the observation' } : {}),
        scope: 'fresh WS connection; no active host session; cleanup messages excluded' });
    } finally {
      connection.onSocketClose();
      await deps.sessions.closeAll();
    }
  }
  const parsed = JSON.parse(loneRaw);
  if (parsed.key.length !== 1 || parsed.key.charCodeAt(0) !== 55357) throw new Error('unexpected Node surrogate representation');
  return { cases, representation_gaps: [{
    id: 'unpaired-surrogate-json-string', case_id: 'ws:lone-surrogate-key',
    node_observation: { json_parse_accepted: true, utf16_code_units: [55357], handler_result: 'see referenced WS messages; parsing is distinct from session availability' },
    rust_research: { target: 'serde_json::Value', accepted: false,
      source: '20261114-native-api-contracts research F11', scope: 'independent research evidence, not rerun by this Node collector' },
    status: 'open', follow_up: 'parent:T13', policy: 'retain raw JSON escape; no lossy conversion or claim of full JS string compatibility',
  }] };
}

/** WS全体の受理と混同せず、欄指定の純粋な境界関数を単独で観測する。 */
async function collectWsBoundaries(context) {
  const parsers = await context.load('ws-field-ref');
  const { As400Error } = await import(pathToFileURL(context.require.resolve('@ts5250/base')).href);
  const secretRef = { macroId: 'SYNTHETIC', step: 0, field: 0 };
  const definitions = {
    parseFieldRef: [
      ['positive', 1], ['zero', 0], ['negative', -1], ['fractional', 0.5], ['string', '1'], ['boolean', true], ['null', null],
      ['coordinates', { row: 1, col: 1 }], ['zero-row', { row: 0, col: 1 }],
      ['coordinates-extra-key', { row: 1, col: 1, extra: true }], ['coordinates-no-screen-bounds', { row: 999, col: 999 }],
    ],
    parseKeyFields: [['empty-array', []], ['array-unvalidated-entry', [null]], ['object', {}], ['string', 'synthetic'], ['null', null]],
    parseKeyFieldShape: [
      ['null', null], ['number', 1], ['string', 'synthetic'], ['boolean', true], ['array', []], ['missing-field', {}],
      ['null-value-has-value', { field: 1, value: null }],
      ['value-and-secret-ref', { field: 1, value: 'synthetic', secretRef }],
      ['secret-ref-only', { field: { row: 1, col: 1 }, secretRef }], ['invalid-field', { field: 0, value: 'synthetic' }],
    ],
    parseFieldId: [
      ['positive', 1], ['zero', 0], ['negative', -1], ['fractional', 0.5],
      ['safe-maximum', Number.MAX_SAFE_INTEGER], ['above-safe-maximum', Number.MAX_SAFE_INTEGER + 1],
      ['string', '1'], ['null', null], ['boolean', true],
    ],
    parseFieldValue: [['string', 'synthetic'], ['empty-string', ''], ['null', null], ['number', 1], ['boolean', true], ['object', {}], ['array', []]],
  };
  const cases = [];
  for (const [name, inputs] of Object.entries(definitions)) for (const [label, input] of inputs) {
    let outcome;
    try { outcome = { ok: structuredClone(parsers[name](input)) }; }
    catch (error) {
      if (!(error instanceof As400Error)) throw error;
      outcome = { error: { code: error.code, message: error.message } };
    }
    cases.push({ id: `ws-boundary:${name}:${label}`, function: name, input, outcome, source: source('ws-field-ref', name) });
  }
  return { scope: 'isolated pure boundary functions only; not complete key validation, WS message acceptance or screen-bound checks', cases };
}

/** SDKのoutput検証を有効にするためlistToolsを先行し、安全な固定操作だけを呼ぶ。 */
async function collectMcp(context, modules) {
  const { Client } = await import(pathToFileURL(context.require.resolve('@modelcontextprotocol/sdk/client/index.js')).href);
  const { InMemoryTransport } = await import(pathToFileURL(context.require.resolve('@modelcontextprotocol/sdk/inMemory.js')).href);
  const { McpError } = await import(pathToFileURL(context.require.resolve('@modelcontextprotocol/sdk/types.js')).href);
  const deps = modules.deps();
  const server = modules.buildMcpServer(deps);
  const client = new Client({ name: 'api-fixture-oracle', version: '0.0.0' });
  const [serverTransport, clientTransport] = InMemoryTransport.createLinkedPair();
  try {
    await server.connect(serverTransport);
    await client.connect(clientTransport);
    const listed = await client.listTools();
    if (!listed.tools.length || listed.nextCursor !== undefined) throw new Error('unexpected fixture MCP tool listing');
    const definitions = [
      ['sessions', 'list_sessions', {}], ['systems', 'list_systems', {}], ['session-configs', 'list_session_configs', {}],
      ['missing-session', 'get_screen', { sessionId: 'MISSING' }],
      ['invalid-session-id', 'get_screen', { sessionId: 42 }],
      ['unknown-tool', 'oracle_missing_tool', {}],
    ];
    const cases = [];
    for (const [label, name, arguments_] of definitions) {
      let outcome;
      try {
        const body = await client.callTool({ name, arguments: arguments_ });
        outcome = { kind: 'result', body, has_structured_content: Object.hasOwn(body, 'structuredContent') };
      } catch (error) {
        if (!(error instanceof McpError)) throw error;
        outcome = { kind: 'rpc_error', code: error.code, message: error.message };
      }
      cases.push({ id: `mcp:${label}`, tool: name, arguments: arguments_, outcome,
        source: name === 'oracle_missing_tool' ? source('mcp-server', 'buildMcpServer') : source('mcp-tools', 'registerTools'),
        scope: 'SDK client after tools/list; empty configuration; no host tool or session-open callback; invalid arguments may be rejected before callback' });
    }
    return { setup: { role: 'off', transport: 'SDK InMemoryTransport', list_tools_before_calls: true, listed_tool_count: listed.tools.length }, cases };
  } finally {
    try { await client.close(); } finally { try { await server.close(); } finally { await deps.sessions.closeAll(); } }
  }
}

/** strict requestの不適合と、未接続時のdispatch順序をHTTP/rc別に観測する。 */
async function collectHllapi(modules) {
  const definitions = [
    ['omitted-optionals', { function: 10 }], ['empty-optionals', { function: 10, dataB64: '', length: 0, pos: 0 }],
    ['unknown-unconnected', { function: 9999 }], ['function-zero', { function: 0 }],
    ['missing-function', {}], ['null-request', null], ['array-request', []],
    ['function-null', { function: null }], ['function-string', { function: '10' }], ['function-fraction', { function: 10.5 }],
    ['function-below', { function: -1 }], ['function-above', { function: 10000 }], ['extra-key', { function: 10, extra: true }],
    ['data-null', { function: 10, dataB64: null }], ['data-number', { function: 10, dataB64: 0 }],
    ['data-maximum', { function: 10, dataB64: 'A'.repeat(16384) }], ['data-above', { function: 10, dataB64: 'A'.repeat(16385) }],
    ['length-null', { function: 10, length: null }], ['length-string', { function: 10, length: '0' }],
    ['length-fraction', { function: 10, length: 0.5 }], ['length-below', { function: 10, length: -1 }],
    ['length-maximum', { function: 10, length: 8192 }], ['length-above', { function: 10, length: 8193 }],
    ['pos-null', { function: 10, pos: null }], ['pos-string', { function: 10, pos: '0' }],
    ['pos-fraction', { function: 10, pos: 0.5 }], ['pos-below', { function: 10, pos: -1 }],
    ['pos-maximum', { function: 10, pos: 1000000 }], ['pos-above', { function: 10, pos: 1000001 }],
  ];
  const deps = modules.deps();
  try {
    const app = modules.buildApp(deps);
    const cases = [];
    for (const [label, body] of definitions) {
      const request = { method: 'POST', path: '/api/hllapi', body };
      cases.push({ id: `hllapi:${label}`, role: 'off', surface: 'POST /api/hllapi', request,
        response: await httpRequest(app, request), source: source('hllapi-routes', 'registerHllapiRoutes'),
        scope: 'strict HTTP request and empty HLLAPI state; no PS connection or screen' });
    }
    const request = { method: 'POST', path: '/api/hllapi', raw_body: '{' };
    cases.push({ id: 'hllapi:invalid-json', role: 'off', surface: 'POST /api/hllapi', request,
      response: await httpRequest(app, request), source: source('hllapi-routes', 'registerHllapiRoutes'), scope: 'malformed JSON; empty HLLAPI state' });
    return cases;
  } finally {
    await deps.sessions.closeAll();
  }
}

/** 一覧の各入口から代表例へ辿れるようにし、未実行の入口も残す。 */
function fixtureCoverage(surfaces, ws, fixtures) {
  const httpCases = [...fixtures.bootstrap, ...fixtures.http.cases, ...fixtures.hllapi];
  return {
    scope: 'representative cases only; observed does not mean all fields, roles or host behavior are covered',
    routes: surfaces.routes.map(route => {
      const cases = httpCases.filter(item => item.surface === route.id).map(item => item.id);
      return { id: route.id, status: cases.length ? 'observed' : 'inventory_only', case_ids: cases };
    }),
    mcp_tools: surfaces.mcp_tools.map(tool => {
      const cases = fixtures.mcp.cases.filter(item => item.tool === tool.name).map(item => item.id);
      return { name: tool.name, status: cases.length ? 'observed' : 'schema_only', case_ids: cases };
    }),
    ws_variants: Object.entries(ws.directions).flatMap(([direction, descriptor]) => descriptor.variants.map(variant => {
      const cases = fixtures.ws.filter(item => direction === 'client' ? item.message_type === variant.type : item.messages.some(message => message.type === variant.type)).map(item => item.id);
      return { id: variant.id, status: cases.length ? 'observed' : 'declaration_only', case_ids: cases };
    })),
    ws_boundary_functions: [...new Set(fixtures.ws_boundaries.cases.map(item => item.function))].map(name => ({
      name, status: 'observed', scope: 'isolated pure function', case_ids: fixtures.ws_boundaries.cases.filter(item => item.function === name).map(item => item.id),
    })),
    hllapi: { case_ids: fixtures.hllapi.map(item => item.id), scope: 'validation and unconnected dispatch only; constant and case presence is not execution coverage' },
    remaining: ['unobserved REST and MCP handlers', 'active host/session/authorization combinations', 'WS server push and optional-field combinations', 'HLLAPI connected operations', 'parent:T13 unpaired-surrogate wire representation'],
  };
}

/** 全依存を明示構築し、一時状態を片付けてから採取結果を返す。 */
export async function collectFixtures(context, surfaces, wsDeclarations) {
  const names = ['app', 'session-manager', 'config-resolver', 'config-store', 'auth', 'audit', 'ws-handler', 'mcp-server'];
  const loaded = Object.fromEntries(await Promise.all(names.map(async name => [name, await context.load(name)])));
  const modules = Object.assign({}, ...Object.values(loaded));
  modules.deps = (store = new modules.ServerConfigStore(), auth) => ({
    sessions: new modules.SessionManager(), resolver: new modules.ConfigResolver(store, new modules.PersonalConfigStore()),
    version: '0.1.0', audit: new modules.AuditBuffer(), ...(auth === undefined ? {} : { auth }),
  });
  const users = new modules.UserStore([]);
  users.add('ADMIN', 'synthetic-only', 'admin');
  users.add('USER', 'synthetic-only', 'user');
  const tokens = { admin: users.issueToken('ADMIN'), user: users.issueToken('USER') };
  const auth = { enabled: true, users, sessions: new modules.SessionStore() };
  const temporary = await mkdtemp(join(tmpdir(), 'ts5250-api-oracle-'));
  try {
    const bootstrap = await collectBootstrap(modules);
    const http = await collectHttp(modules, temporary, auth, tokens);
    const ws = await collectWs(modules);
    const fixtures = {
      scope: 'original runtime observations with synthetic data; no host/protocol/ACS parity claim',
      bootstrap, http, ws: ws.cases, ws_boundaries: await collectWsBoundaries(context),
      mcp: await collectMcp(context, modules), hllapi: await collectHllapi(modules),
      representation_gaps: ws.representation_gaps,
      safety: { host_sessions_created: 0, secrets_saved: false, temporary_configuration: 'owned and removed in finally; no existing user configuration read' },
    };
    fixtures.coverage = fixtureCoverage(surfaces, wsDeclarations, fixtures);
    assertNoPrivateValues(fixtures, [context.root, temporary, ...Object.values(tokens), 'synthetic-only']);
    return fixtures;
  } finally {
    await rm(temporary, { recursive: true, force: true });
  }
}
