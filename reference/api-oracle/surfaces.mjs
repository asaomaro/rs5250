/** 実登録と構文の出所を別々に採り、一覧を互換実装済みと誤認させない。 */
import { pathToFileURL } from 'node:url';

const serverSource = 'packages/server/src/';
const compare = (a, b) => a < b ? -1 : a > b ? 1 : 0;
const routeKey = (method, path) => `${method} ${path}`;
const normalizePath = path => path === '*' ? '/*' : path;

/** 呼出しの所属関数を索引にする。無名の関数は推測して命名しない。 */
function enclosingFunction(ts, node) {
  for (let current = node.parent; current; current = current.parent) {
    if (ts.isFunctionDeclaration(current) && current.name) return current.name.text;
  }
  return null;
}

/** 登録条件はASTの表現を保持する。実際のprofile条件は実登録から別に得る。 */
function ancestorConditions(ts, node, source) {
  const conditions = [];
  for (let child = node, parent = node.parent; parent; child = parent, parent = parent.parent) {
    if (ts.isIfStatement(parent)) {
      conditions.unshift({ expression: parent.expression.getText(source), branch: parent.thenStatement === child ? 'then' : 'else' });
    }
  }
  return conditions;
}

/** method/pathが静的に分かる登録箇所と、動的で未解決の箇所を同じ索引へ残す。 */
function collectRouteIndex(context) {
  const { ts } = context;
  const entries = [];
  const methods = new Set(['get', 'post', 'put', 'patch', 'delete', 'head', 'options', 'all', 'use']);
  for (const path of context.tracked.filter(p => p.startsWith(serverSource) && p.endsWith('.ts')).sort(compare)) {
    const source = context.ast(path);
    function visit(node) {
      if (ts.isCallExpression(node) && ts.isPropertyAccessExpression(node.expression) &&
          node.expression.expression.getText(source) === 'app' && methods.has(node.expression.name.text)) {
        const method = node.expression.name.text;
        const first = node.arguments[0];
        const literal = first && ts.isStringLiteralLike(first) ? first.text : null;
        entries.push({
          file: path, line: source.getLineAndCharacterOfPosition(node.getStart(source)).line + 1,
          registrar: enclosingFunction(ts, node),
          registration_method: method,
          method: method === 'use' || method === 'all' ? 'ALL' : method.toUpperCase(),
          path: literal === null ? null : normalizePath(literal),
          path_expression: first?.getText(source) ?? null,
          syntactic_handler_count: Math.max(0, node.arguments.length - 1),
          conditions: ancestorConditions(ts, node, source),
          resolution: literal === null ? 'unresolved_dynamic_path' : 'literal_index',
        });
      }
      ts.forEachChild(node, visit);
    }
    visit(source);
  }
  return entries;
}

/** routeの用途を出所とpathで分類する。ALLだけではmiddlewareと判定しない。 */
function category(method, path, source) {
  if (path === '/healthz') return 'health';
  if (path === '/ws') return 'WS';
  if (path === '/mcp') return 'MCP';
  if (source.some(s => s.registration_method === 'use' && s.file === `${serverSource}auth.ts`)) return 'middleware';
  if (path === '/api/*') return 'fallback';
  if (['/assets/*', '/favicon.ico', '/favicon.svg', '/apple-touch-icon.png', '/embed.html'].includes(path)) return 'static';
  if (source.some(s => s.registration_method === 'use')) return 'middleware';
  if (path === '/*' || path === '/') return 'static';
  if (path.startsWith('/api/')) return 'REST';
  return 'unresolved';
}

/** 12の依存構成で、listenせずHonoが持つ登録順を観測する。 */
async function collectRoutes(context, deps) {
  const { buildApp } = await context.load('app');
  const { UserStore, SessionStore } = await context.load('auth');
  const { AuditBuffer } = await context.load('audit');
  const index = collectRouteIndex(context);
  const registration_profiles = [];
  const routes = new Map();
  for (const auth of ['absent', 'disabled', 'enabled']) for (const audit of [false, true]) for (const webRoot of [false, true]) {
    const id = `auth-${auth}_audit-${audit}_web-${webRoot}`;
    const options = {
      ...deps,
      ...(auth !== 'absent' ? { auth: { enabled: auth === 'enabled', users: new UserStore([]), sessions: new SessionStore() } } : {}),
      ...(audit ? { audit: new AuditBuffer() } : {}),
      // 登録だけを観測する。既存のコードrootを渡せば不存在警告もファイル作成も不要。
      ...(webRoot ? { webRoot: context.root } : {}),
    };
    const app = buildApp(options);
    const registrations = app.routes.map((route, order) => {
      const key = routeKey(route.method, route.path);
      if (!routes.has(key)) {
        const source = index.filter(item => item.method === route.method && item.path === route.path);
        routes.set(key, {
          id: key, method: route.method, path: route.path,
          category: category(route.method, route.path, source),
          observed_profiles: [], source,
          source_resolution: source.length === 1 ? 'unique_ast_match' : source.length ? 'multiple_ast_candidates' : 'unresolved',
          contract_status: 'inventory_only', follow_up: 'parent:T13 server/API wiring; feature implementations also depend on T7/T9/T10/T11/T12',
        });
      }
      const item = routes.get(key);
      if (!item.observed_profiles.includes(id)) item.observed_profiles.push(id);
      return { order, method: route.method, path: route.path, handler_count: 1 };
    });
    registration_profiles.push({
      id, flags: { auth, audit, web_root: webRoot ? 'present' : 'absent' },
      registration_count: registrations.length,
      unique_method_path_count: new Set(registrations.map(r => routeKey(r.method, r.path))).size,
      registrations,
    });
  }
  return { registration_profiles, routes: [...routes.values()].sort((a, b) => compare(a.id, b.id)), route_source_index: index };
}

/** fakeは登録名だけ観測する。schemaを実SDKの出力へ代用しない。 */
async function collectMcp(context, deps) {
  const { ts } = context;
  const membership = new Map();
  const registrars = [];
  for (const [module, name] of [['mcp-tools', 'registerTools'], ['host-server-tools', 'registerHostServerTools']]) {
    const sourcePath = `${serverSource}${module}.ts`;
    const source = context.ast(sourcePath);
    const callSites = [];
    function visit(node) {
      if (ts.isCallExpression(node) && ts.isPropertyAccessExpression(node.expression) && node.expression.name.text === 'registerTool') {
        const first = node.arguments[0];
        callSites.push({
          file: sourcePath, line: source.getLineAndCharacterOfPosition(node.getStart(source)).line + 1,
          registrar: name,
          literal_name: first && ts.isStringLiteralLike(first) ? first.text : null,
          name_expression: first?.getText(source) ?? null,
        });
      }
      ts.forEachChild(node, visit);
    }
    visit(source);
    const names = [];
    const fake = { registerTool(toolName) {
      if (typeof toolName !== 'string' || membership.has(toolName)) throw new Error('duplicate or invalid MCP tool name');
      names.push(toolName);
      const exact = callSites.filter(site => site.literal_name === toolName);
      membership.set(toolName, {
        file: sourcePath, registrar: name,
        call_sites: exact.length ? exact : callSites.filter(site => site.literal_name === null),
        source_resolution: exact.length === 1 ? 'unique_literal_match' : 'dynamic_registrar_observation',
      });
      return {};
    } };
    const registrar = (await context.load(module))[name];
    registrar(fake, deps);
    registrars.push({ file: sourcePath, registrar: name, observed_names: names.sort(compare), ast_call_sites: callSites });
  }
  const { buildMcpServer } = await context.load('mcp-server');
  const { Client } = await import(pathToFileURL(context.require.resolve('@modelcontextprotocol/sdk/client/index.js')).href);
  const { InMemoryTransport } = await import(pathToFileURL(context.require.resolve('@modelcontextprotocol/sdk/inMemory.js')).href);
  const server = buildMcpServer(deps);
  const client = new Client({ name: 'api-contract-oracle', version: '0.0.0' });
  const [serverTransport, clientTransport] = InMemoryTransport.createLinkedPair();
  const tools = [];
  try {
    await server.connect(serverTransport);
    await client.connect(clientTransport);
    let cursor;
    do {
      const page = await client.listTools(cursor === undefined ? {} : { cursor });
      tools.push(...page.tools);
      cursor = page.nextCursor;
    } while (cursor !== undefined);
  } finally {
    await client.close();
    await server.close();
  }
  const names = tools.map(tool => tool.name).sort(compare);
  if (new Set(names).size !== names.length || JSON.stringify(names) !== JSON.stringify([...membership.keys()].sort(compare))) {
    throw new Error('MCP SDK and registrar name sets differ');
  }
  return {
    mcp_tools: tools.sort((a, b) => compare(a.name, b.name)).map(tool => ({
      ...tool, source: membership.get(tool.name), contract_status: 'schema',
      follow_up: 'parent:T13 MCP wiring; parent:T10/T11 feature implementations',
    })),
    mcp_registrars: registrars,
    mcp_set_check: { sdk_count: tools.length, registrar_count: membership.size, equal: true },
  };
}

/** Git追跡済みのproject manifestsだけを採り、利用者ファイルを探索しない。 */
function collectPackages(context) {
  const manifests = context.tracked.filter(path => path === 'package.json' || path.endsWith('/package.json')).sort(compare).map(path => {
    const manifest = JSON.parse(context.read(path));
    const entry = { file: path, name: manifest.name ?? null, private: manifest.private ?? false };
    for (const key of ['exports', 'bin', 'main', 'types']) if (Object.hasOwn(manifest, key)) entry[key] = manifest[key];
    return { ...entry, contract_status: 'inventory_only', follow_up: 'parent:T8 public API contract; parent:T13 distribution and integration' };
  });
  const file = `${serverSource}index.ts`;
  const source = context.ast(file);
  const named_exports = [];
  const unresolved_exports = [];
  for (const node of source.statements) {
    if (!context.ts.isExportDeclaration(node)) continue;
    const module = node.moduleSpecifier && context.ts.isStringLiteral(node.moduleSpecifier) ? node.moduleSpecifier.text : null;
    const line = source.getLineAndCharacterOfPosition(node.getStart(source)).line + 1;
    if (!node.exportClause || !context.ts.isNamedExports(node.exportClause)) {
      unresolved_exports.push({ file, line, module, expression: node.getText(source) });
      continue;
    }
    for (const item of node.exportClause.elements) named_exports.push({
      name: item.name.text, original_name: item.propertyName?.text ?? item.name.text,
      kind: node.isTypeOnly || item.isTypeOnly ? 'type_only' : 'value', module, file, line,
    });
  }
  return { manifests, server_named_exports: named_exports, unresolved_exports,
    scope: 'entry points and named exports only; class members and binary compatibility are not claimed' };
}

/** HF/HRCは実行定数、dispatchのcaseは構文索引として分けて保存する。 */
async function collectHllapi(context) {
  const { HF, HRC } = await context.load('hllapi-types');
  const file = `${serverSource}hllapi.ts`;
  const source = context.ast(file);
  const dispatch_cases = [];
  function visit(node) {
    if (context.ts.isCaseClause(node) && context.ts.isPropertyAccessExpression(node.expression) &&
        node.expression.expression.getText(source) === 'HF') {
      const name = node.expression.name.text;
      if (!Object.hasOwn(HF, name)) throw new Error('HLLAPI case missing constant');
      dispatch_cases.push({ name, number: HF[name], file,
        line: source.getLineAndCharacterOfPosition(node.getStart(source)).line + 1,
        function: enclosingFunction(context.ts, node), contract_status: 'inventory_only' });
    }
    context.ts.forEachChild(node, visit);
  }
  visit(source);
  return {
    HF, HRC, constants_source: { file: `${serverSource}hllapi-types.ts`, symbols: ['HF', 'HRC'] },
    request: { file: `${serverSource}hllapi-routes.ts`, symbol: 'requestSchema' },
    request_type: { file: `${serverSource}hllapi-types.ts`, symbol: 'HllapiRequest' },
    response_type: { file: `${serverSource}hllapi-types.ts`, symbol: 'HllapiResponse' },
    dispatch_cases,
    contract_status: 'inventory_only', follow_up: 'parent:T13 HLLAPI wiring; parent:T10 session feature implementation',
    scope: 'original project constants and dispatch syntax; neither ACS/standard validation nor execution coverage',
  };
}

/** 実sessionを作らない空のメモリ内依存だけを構築して登録面を採る。 */
export async function collectSurfaces(context) {
  const { SessionManager } = await context.load('session-manager');
  const { ConfigResolver } = await context.load('config-resolver');
  const { ServerConfigStore, PersonalConfigStore } = await context.load('config-store');
  const deps = {
    sessions: new SessionManager(),
    resolver: new ConfigResolver(new ServerConfigStore(), new PersonalConfigStore()),
    version: '0.1.0',
  };
  try {
    return {
      ...await collectRoutes(context, deps),
      ...await collectMcp(context, deps),
      packages: collectPackages(context),
      hllapi: await collectHllapi(context),
      coverage: {
        routes: { observation: 'Hono registrations in 12 synthetic dependency profiles', status: 'inventory_only', runtime_handlers_executed: false },
        mcp: { observation: 'SDK tools/list with independent registrar name-set check', status: 'schema', tool_handlers_executed: false },
        hllapi: { observation: 'compiled HF/HRC and dispatch AST', status: 'inventory_only' },
        packages: { observation: 'tracked package manifests and server index AST', status: 'inventory_only' },
        pending: ['T2 WS declarations and witnesses', 'T3 synthetic runtime fixtures', 'T4 Node-free saved-contract checks'],
      },
    };
  } finally {
    await deps.sessions.closeAll();
  }
}
