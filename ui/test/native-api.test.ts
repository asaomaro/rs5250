import {describe, expect, it} from 'bun:test';
import {NativeApi, NativeRequestError} from '../src/native/api';

const connection = 'a'.repeat(32);
function fixture(replies: unknown[], status = 200) {
  const calls: {url: string; init: RequestInit}[] = [];
  const transport = (async (url: string | URL | Request, init?: RequestInit) => {
    calls.push({url: String(url), init: init!});
    return new Response(JSON.stringify(replies.shift()), {status, headers: {'Content-Type': 'application/json'}});
  }) as typeof fetch;
  return {api: new NativeApi(transport), calls};
}
describe('current Rust API boundary', () => {
  it('writes the selected settings version once and preserves a conflict without fallback', async () => {
    const settings = {version: 'shown-version', configuration: {systems: [], sessions: []}};
    const success = fixture([{version: 'new-version', storage: 'persisted'}]);
    expect(await success.api.replaceSettings('personal', settings)).toBe('new-version');
    expect(success.calls[0]!.url).toBe('/api/settings?scope=personal');
    expect(success.calls[0]!.init.method).toBe('PUT');
    expect(JSON.parse(success.calls[0]!.init.body as string)).toEqual(settings);
    const conflict = fixture([{code: 'CONFLICT'}], 409);
    await expect(conflict.api.replaceSettings('shared', settings)).rejects.toBeInstanceOf(NativeRequestError);
    expect(conflict.calls).toHaveLength(1);
    expect(conflict.calls[0]!.url).toBe('/api/settings?scope=shared');
  });
  it('submits all field drafts and their AID as one versioned intent', async () => {
    const {api, calls} = fixture([{outcome: 'accepted'}]);
    const action = {type: 'commit_draft' as const, cursor: 2, aid: 'Enter', fields: [
      {start: 2, length: 4, edits: [{offset: 0, value: {kind: 'character' as const, character: 'A'}}]},
      {start: 8, length: 4, edits: [{offset: 0, value: {kind: 'retain' as const, source: 1, length: 2}}]},
    ]};
    await api.input(connection, '7', action);
    expect(calls).toHaveLength(1);
    expect(JSON.parse(calls[0]!.init.body as string)).toEqual({version: '7', action});
  });
  it('uses current access, settings and saved-terminal contracts, with no old API fallback', async () => {
    const {api, calls} = fixture([
      {mode: 'local', user: {role: 'local'}},
      {version: 'current', configuration: {systems: [], sessions: []}},
      {handle: connection},
      {state: 'open', view: {version: '7'}},
      {outcome: 'accepted'},
      {},
    ]);
    expect((await api.access()).user?.role).toBe('local');
    expect((await api.settings('shared')).version).toBe('current');
    expect(await api.open('terminal', 'shared')).toBe(connection);
    await api.snapshot(connection);
    await api.input(connection, '7', {type: 'text', text: 'A'});
    await api.close(connection);
    expect(calls.map(call => call.url)).toEqual([
      '/api/access', '/api/settings?scope=shared', '/api/terminals',
      '/api/terminals/' + connection, '/api/terminals/' + connection + '/input', '/api/terminals/' + connection,
    ]);
    expect(JSON.parse(calls[2]!.init.body as string)).toEqual({session: 'terminal', selection: {scope: 'shared'}});
    expect(JSON.parse(calls[4]!.init.body as string)).toEqual({version: '7', action: {type: 'text', text: 'A'}});
    expect(calls.every(call => call.init.credentials === 'same-origin' && call.init.signal instanceof AbortSignal)).toBe(true);
  });
  it('does not retry a rejected/stale operation or expose submitted contents', async () => {
    const {api, calls} = fixture([{code: 'STALE_DISPLAY', error: 'not for browser'}], 409);
    try {
      await api.input(connection, '3', {type: 'text', text: 'private input'});
      throw new Error('expected rejection');
    } catch (error) {
      expect(error).toBeInstanceOf(NativeRequestError);
      expect((error as NativeRequestError).code).toBe('STALE_DISPLAY');
      expect((error as Error).message).not.toContain('private input');
      expect((error as Error).message).not.toContain('not for browser');
    }
    expect(calls).toHaveLength(1);
  });
  it('rejects malformed access shapes and contradictory role/mode', async () => {
    for (const reply of [null, [], 'user', 42, {}, {mode: 'local', user: null},
      {mode: 'local', user: {id: null, role: 'local'}}, {mode: 'accounts', user: {id: 'user', role: ['user']}}, {mode: 'accounts', user: []}, {mode: 'accounts', user: {id: 'user', role: 'local'}}]) {
      await expect(fixture([reply]).api.access()).rejects.toBeInstanceOf(NativeRequestError);
    }
  });
  it('rejects invalid handles before performing any network operation', async () => {
    const {api, calls} = fixture([]);
    await expect(api.snapshot('../other')).rejects.toBeInstanceOf(NativeRequestError);
    await expect(api.input('x', '7', {type: 'aid', key: 'Enter'})).rejects.toBeInstanceOf(NativeRequestError);
    await expect(api.close('')).rejects.toBeInstanceOf(NativeRequestError);
    expect(calls).toHaveLength(0);
  });
  it('does not fall back to shared settings when personal settings are forbidden', async () => {
    const {api, calls} = fixture([{code: 'FORBIDDEN'}], 403);
    await expect(api.settings('personal')).rejects.toBeInstanceOf(NativeRequestError);
    expect(calls).toHaveLength(1);
    expect(calls[0]!.url).toBe('/api/settings?scope=personal');
  });
});
