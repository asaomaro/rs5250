import {afterAll, describe, expect, it} from 'bun:test';
import {NativeRequestError, type NativeSettings} from '../src/native/api.js';

const originalFetch = globalThis.fetch;
const scopes: Record<'personal' | 'shared', NativeSettings> = {
  personal: {version: '0', configuration: {
    systems: [{id: 'existing', label: 'Original', endpoint: {host: '127.0.0.1', port: 23, security: 'plaintext'}}],
    sessions: [{id: 'mainframe', label: 'Other protocol', system: 'existing', kind: 'tn3270', ccsid: null, device: null,
      display_options: {protocol: 'tn3270', model: 5, host_profile: 'generic'}}],
  }},
  shared: {version: '0', configuration: {systems: [], sessions: []}},
};
const writes: {url: string; body: NativeSettings}[] = [];
globalThis.fetch = (async (path, options) => {
  const url = String(path), method = options?.method;
  if (url === '/api/access') return Response.json({mode: 'local', user: {role: 'local'}});
  if (!url.startsWith('/api/settings?scope=')) throw new Error('unexpected non-native route');
  const scope = url.endsWith('shared') ? 'shared' : 'personal';
  if (method === 'GET') return Response.json(scopes[scope]);
  if (method !== 'PUT') throw new Error('unexpected settings method');
  const body = JSON.parse(options!.body as string) as NativeSettings;
  writes.push({url, body});
  if (body.version !== scopes[scope].version) return Response.json({code: 'CONFLICT'}, {status: 409});
  const version = String(Number(body.version) + 1);
  scopes[scope] = {version, configuration: body.configuration};
  return Response.json({version, storage: 'persisted'});
}) as typeof fetch;
const {authStore} = await import('../src/stores/auth.js');
const {systemsStore} = await import('../src/stores/systems.js');
afterAll(() => { globalThis.fetch = originalFetch; });

describe('reused settings store writes native versioned resources', () => {
  it('creates/updates systems and sessions while preserving unrelated native options', async () => {
    await authStore.refresh(); await systemsStore.refresh();
    const system = await systemsStore.createSystem({name: 'New system', host: '127.0.0.1', tls: false});
    const session = await systemsStore.createSession({name: 'Display', system: system.ref, sessionType: 'display', ccsid: 37});
    await systemsStore.updateSystem(system.ref, {name: 'Renamed', host: '127.0.0.1', port: 2323, tls: false});
    await systemsStore.updateSession(session.ref, {name: 'Renamed display', system: system.ref, sessionType: 'display', ccsid: 939});
    expect(scopes.personal.configuration.sessions.find(row => row.id === 'mainframe')!.display_options).toEqual({protocol: 'tn3270', model: 5, host_profile: 'generic'});
    expect(systemsStore.systems.find(row => row.ref === system.ref)!.port).toBe(2323);
    expect(systemsStore.sessions.find(row => row.ref === session.ref)!.ccsid).toBe(939);
    expect(writes.map(write => write.body.version)).toEqual(['0', '1', '2', '3']);
    expect(writes.every(write => write.url === '/api/settings?scope=personal')).toBe(true);
    const before = writes.length;
    await expect(systemsStore.removeSystem(system.ref)).rejects.toBeInstanceOf(NativeRequestError);
    expect(writes).toHaveLength(before);
    await systemsStore.removeSession(session.ref); await systemsStore.removeSystem(system.ref);
    expect(systemsStore.systems.some(row => row.ref === system.ref)).toBe(false);
  });
  it('returns a settings conflict without fetching a new version and overwriting it', async () => {
    await systemsStore.refresh();
    scopes.personal.version = '100';
    const before = writes.length;
    await expect(systemsStore.updateSystem('personal:existing', {name: 'Stale edit', host: '127.0.0.1'})).rejects.toBeInstanceOf(NativeRequestError);
    expect(writes).toHaveLength(before + 1);
    expect(scopes.personal.configuration.systems[0]!.label).toBe('Original');
  });
  it('rejects cross-scope session references and conflicting printer associations before writing', async () => {
    await systemsStore.refresh();
    const before = writes.length;
    await expect(systemsStore.updateSession('personal:mainframe', {name: 'Invalid', system: 'shared:existing', sessionType: 'display'})).rejects.toBeInstanceOf(NativeRequestError);
    await expect(systemsStore.createSession({name: 'Conflict', system: 'personal:existing', sessionType: 'display', associatedPrinter: 'PRT01', associatedPrinterSession: 'personal:prt'})).rejects.toBeInstanceOf(NativeRequestError);
    expect(writes).toHaveLength(before);
  });
  it('supports parity-expanded session options (deviceNameRetry, dtaqwatch, transformTo, shift_jis, model3270=5)', async () => {
    await systemsStore.refresh();
    const retry = await systemsStore.createSession({name: 'Retry5250', system: 'personal:existing', sessionType: 'display', deviceNameRetry: true});
    const watch = await systemsStore.createSession({name: 'Watch', system: 'personal:existing', sessionType: 'dtaqwatch'});
    const hpt = await systemsStore.createSession({name: 'Hpt', system: 'personal:existing', sessionType: 'printer', transformTo: '*HP4'});
    const vtSjis = await systemsStore.createSession({name: 'VtSjis', system: 'personal:existing', sessionType: 'display', terminal: 'vt', vtEncoding: 'shift_jis'});
    const m5 = await systemsStore.createSession({name: 'M5', system: 'personal:existing', sessionType: 'display', terminal: '3270', model3270: 5});
    expect(scopes.personal.configuration.sessions.find(r => r.label === 'Retry5250')?.display_options).toMatchObject({device_name_retry: true});
    expect(scopes.personal.configuration.sessions.find(r => r.label === 'Watch')?.kind).toBe('dtaq_watch');
    expect(scopes.personal.configuration.sessions.find(r => r.label === 'Hpt')?.printer_options).toMatchObject({transform_to: '*HP4'});
    expect(scopes.personal.configuration.sessions.find(r => r.label === 'VtSjis')?.display_options).toMatchObject({protocol: 'vt', vt_encoding: 'shift_jis'});
    expect(scopes.personal.configuration.sessions.find(r => r.label === 'M5')?.display_options).toMatchObject({protocol: 'tn3270', model: 5});
    await systemsStore.removeSession(retry.ref);
    await systemsStore.removeSession(watch.ref);
    await systemsStore.removeSession(hpt.ref);
    await systemsStore.removeSession(vtSjis.ref);
    await systemsStore.removeSession(m5.ref);
  });
  it('creates and updates TN3270, VT, and 5250 printer sessions while preserving native options and rejecting kind changes', async () => {
    await systemsStore.refresh();
    const s3270 = await systemsStore.createSession({name: 'Mainframe', system: 'personal:existing', sessionType: 'display', terminal: '3270', model3270: 2});
    const svt = await systemsStore.createSession({name: 'Shell', system: 'personal:existing', sessionType: 'display', terminal: 'vt', vtEncoding: 'utf-8'});
    const sprt = await systemsStore.createSession({name: 'Printer', system: 'personal:existing', sessionType: 'printer', deviceName: 'PRT01', ccsid: 939});
    expect(scopes.personal.configuration.sessions.find(r => r.label === 'Mainframe')?.kind).toBe('tn3270');
    expect(scopes.personal.configuration.sessions.find(r => r.label === 'Shell')?.kind).toBe('vt');
    expect(scopes.personal.configuration.sessions.find(r => r.label === 'Printer')).toMatchObject({kind: 'printer', device: 'PRT01', ccsid: 939});
    await systemsStore.updateSession('personal:mainframe', {name: 'Updated 3270', system: 'personal:existing', sessionType: 'display', terminal: '3270', model3270: 2});
    expect(scopes.personal.configuration.sessions.find(r => r.id === 'mainframe')?.display_options).toEqual({protocol: 'tn3270', model: 2, host_profile: 'generic'});
    await systemsStore.updateSession(svt.ref, {name: 'Updated VT', system: 'personal:existing', sessionType: 'display', terminal: 'vt', vtEncoding: 'utf-8'});
    await systemsStore.updateSession(sprt.ref, {name: 'Updated Printer', system: 'personal:existing', sessionType: 'printer', deviceName: 'PRT02', ccsid: 37});
    expect(scopes.personal.configuration.sessions.find(r => r.label === 'Updated Printer')).toMatchObject({kind: 'printer', device: 'PRT02', ccsid: 37});
    await expect(systemsStore.updateSession(s3270.ref, {name: 'Bad', system: 'personal:existing', sessionType: 'display', terminal: 'vt'})).rejects.toBeInstanceOf(NativeRequestError);
    await systemsStore.removeSession(s3270.ref);
    await systemsStore.removeSession(svt.ref);
    await systemsStore.removeSession(sprt.ref);
  });
});
