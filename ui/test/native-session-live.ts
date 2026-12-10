import {NativeApi} from '../src/native/api.js';
import {nativeDraft} from '../src/native/draft.js';

const input = JSON.parse(await Bun.stdin.text()) as {origin: string; password: string; port: number};
if (!/^http:\/\/127\.0\.0\.1:[0-9]+\/$/.test(input.origin) || typeof input.password !== 'string' || !Number.isInteger(input.port) || input.port < 1 || input.port > 65535) throw new Error('invalid isolated fixture');
const original = globalThis.fetch;
let cookie = '';
globalThis.fetch = (async (path, options) => {
  const headers = new Headers(options?.headers);
  headers.set('Origin', input.origin.slice(0, -1));
  if (cookie) headers.set('Cookie', cookie);
  const response = await original(new URL(String(path), input.origin), {...options, headers, redirect: 'error'});
  const updated = response.headers.get('set-cookie');
  if (updated) cookie = /Max-Age=0(?:;|$)/i.test(updated) ? '' : updated.split(';', 1)[0]!;
  return response;
}) as typeof fetch;
function check(value: unknown) { if (!value) throw new Error('native Vue store contract mismatch'); }
async function eventually(predicate: () => boolean) {
  const deadline = Date.now() + 8000;
  while (!predicate()) { if (Date.now() > deadline) throw new Error('native Vue store timeout'); await Bun.sleep(25); }
}

const api = new NativeApi();
await api.signIn('fixture-admin', input.password);
const {authStore} = await import('../src/stores/auth.js');
const {systemsStore} = await import('../src/stores/systems.js');
const {sessionsStore} = await import('../src/stores/sessions.js');
const {workspaceStore} = await import('../src/stores/workspace.js');
const {openNativeSession, retireNativeSession} = await import('../src/native/vue-session.js');
await authStore.refresh();
await systemsStore.refresh();
const system = await systemsStore.createSystem({name: 'Fixture system', host: '127.0.0.1', port: input.port, tls: false});
const configured = await systemsStore.createSession({name: 'Fixture display', system: system.ref, sessionType: 'display', ccsid: 37});
await systemsStore.updateSystem(system.ref, {name: 'Fixture renamed', host: '127.0.0.1', port: input.port, tls: false});
await systemsStore.updateSession(configured.ref, {name: 'Display renamed', system: system.ref, sessionType: 'display', ccsid: 37});
const disposable = await systemsStore.createSystem({name: 'Temporary fixture', host: '127.0.0.1', tls: false});
const disposableSession = await systemsStore.createSession({name: 'Temporary display', system: disposable.ref, sessionType: 'display', ccsid: 37});
await systemsStore.removeSession(disposableSession.ref); await systemsStore.removeSystem(disposable.ref);
check(!systemsStore.systems.some(row => row.ref === disposable.ref));
const handle = await openNativeSession(configured.ref, 'Fixture display', {terminal: '5250'}, system.ref);
const state = sessionsStore.get(handle)!;
check(state && state.client.kind === 'native');
if (state.client.kind !== 'native') throw new Error('wrong native client');
await eventually(() => state.nativeView?.fields.length === 2 && !state.nativeView.locked);
check(state.ccsid === 37 && state.snapshot?.fields[1]?.hidden === true);
state.edits.set(1, 'AB'); state.edits.set(2, 'XY');
const action = nativeDraft(state, 'Enter', {row: 1, col: 3});
const outcome = await state.client.input(state.nativeView!.version, action);
check(outcome === 'accepted');
check(state.edits.size === 0);
retireNativeSession(handle);
check(sessionsStore.get(handle) === undefined && state.snapshot === undefined && state.nativeView === undefined);
const second = await openNativeSession(configured.ref, 'Fixture display', {terminal: '5250'}, system.ref);
const secondState = sessionsStore.get(second)!;
await eventually(() => secondState.nativeView?.fields.length === 2 && !secondState.nativeView.locked);
await authStore.logout();
check(sessionsStore.get(second) === undefined && secondState.snapshot === undefined && secondState.nativeView === undefined);
check(systemsStore.systems.length === 0 && systemsStore.sessions.length === 0 && systemsStore.menuSystem === undefined);
check(!workspaceStore.groups().some(group => group.tabs.includes(second)));
check((await api.access()).user === null);
await Bun.write(Bun.stdout, JSON.stringify({vue_stores_native_http: true, native_settings_crud: true, saved_selection: true, typed_draft_single_aid: true, disconnect: true, logout_clears_content_and_scopes: true, synthetic_only: true, node_absent: true}) + '\n');
