import {afterAll, describe, expect, it} from 'bun:test';

const originalFetch = globalThis.fetch;
let replies: {body?: unknown; status?: number; fail?: boolean}[] = [];
let calls: {url: string; init: RequestInit | undefined}[] = [];
globalThis.fetch = (async (url: string | URL | Request, init?: RequestInit) => {
  calls.push({url: String(url), init});
  const reply = replies.shift();
  if (!reply || reply.fail) throw new Error('network unavailable');
  return new Response(JSON.stringify(reply.body ?? {}), {status: reply.status ?? 200});
}) as typeof fetch;
const {authStore} = await import('../src/stores/auth.js');
afterAll(() => { globalThis.fetch = originalFetch; });

describe('reused Vue authentication store', () => {
  it('keeps authentication required when access cannot be verified', async () => {
    replies = [{body: {mode: 'accounts', user: {id: 'operator', role: 'administrator'}}}];
    await authStore.refresh();
    expect(authStore.isAdmin).toBe(true);
    replies = [{fail: true}];
    await authStore.refresh();
    expect(authStore.enabled).toBe(true);
    expect(authStore.needsLogin).toBe(true);
    expect(authStore.user).toBeUndefined();
    expect(authStore.isAdmin).toBe(false);
  });
  it('uses current native sign-in and logout resources', async () => {
    calls = [];
    replies = [{body: {}}, {body: {mode: 'accounts', user: {id: 'operator', role: 'user'}}}, {body: {}}];
    expect(await authStore.login('operator', 'synthetic password')).toBe(true);
    expect(authStore.user?.role).toBe('user');
    await authStore.logout();
    expect(authStore.needsLogin).toBe(true);
    expect(calls.map(call => call.url)).toEqual(['/api/access/sessions', '/api/access', '/api/access/sessions/current']);
    expect(calls[2]!.init?.method).toBe('DELETE');
  });
  it('recognizes native local mode and clears a previous account', async () => {
    replies = [{body: {mode: 'local', user: {role: 'local'}}}];
    await authStore.refresh();
    expect(authStore.needsLogin).toBe(false);
    expect(authStore.enabled).toBe(false);
    expect(authStore.user).toBeUndefined();
    expect(authStore.hasToken).toBe(false);
  });
});
