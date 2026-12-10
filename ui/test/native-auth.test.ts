import {afterAll, describe, expect, it} from 'bun:test';

const originalFetch = globalThis.fetch;
let replies: {body?: unknown; status?: number; fail?: boolean; wait?: Promise<Response>}[] = [];
let calls: {url: string; init: RequestInit | undefined}[] = [];
globalThis.fetch = (async (url: string | URL | Request, init?: RequestInit) => {
  calls.push({url: String(url), init});
  const reply = replies.shift();
  if (!reply || reply.fail) throw new Error('network unavailable');
  if (reply.wait) return reply.wait;
  return new Response(JSON.stringify(reply.body ?? {}), {status: reply.status ?? 200});
}) as typeof fetch;
const {authStore} = await import('../src/stores/auth.js');
afterAll(() => { globalThis.fetch = originalFetch; });

describe('reused Vue authentication store', () => {
  it('does not resurrect the prior account from an access response arriving after logout', async () => {
    replies = [{body: {mode: 'accounts', user: {id: 'previous', role: 'administrator'}}}];
    await authStore.refresh();
    let release!: (value: Response) => void;
    replies = [{wait: new Promise(resolve => { release = resolve; })}, {body: {}}];
    const pending = authStore.refresh();
    await authStore.logout();
    release(new Response(JSON.stringify({mode: 'accounts', user: {id: 'previous', role: 'administrator'}})));
    await pending;
    expect(authStore.user).toBeUndefined();
    expect(authStore.needsLogin).toBe(true);
    expect(authStore.isAdmin).toBe(false);
    expect(authStore.identity).toBe('guest');
  });
  it('does not let an older failed access request clear a newer verified account', async () => {
    let reject!: (error: Error) => void;
    replies = [{wait: new Promise((_resolve, fail) => { reject = fail; })},
      {body: {mode: 'accounts', user: {id: 'current', role: 'user'}}}];
    const old = authStore.refresh();
    await authStore.refresh();
    reject(new Error('old unavailable request'));
    await old;
    expect(authStore.user?.username).toBe('current');
    expect(authStore.needsLogin).toBe(false);
  });
  it('retires a pending sign-in before sending logout and blocks a competing sign-in', async () => {
    calls = [];
    let release!: (value: Response) => void;
    replies = [{wait: new Promise(resolve => { release = resolve; })}, {body: {}}];
    const login = authStore.login('operator', 'synthetic password');
    const logout = authStore.logout();
    expect(await authStore.login('another', 'synthetic password')).toBe(false);
    expect(calls.map(call => call.url)).toEqual(['/api/access/sessions']);
    release(new Response('{}'));
    expect(await login).toBe(false);
    await logout;
    expect(calls.map(call => call.url)).toEqual(['/api/access/sessions', '/api/access/sessions/current']);
    expect(authStore.needsLogin).toBe(true);
  });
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
