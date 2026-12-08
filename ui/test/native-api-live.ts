import {NativeApi, NativeRequestError} from '../src/native/api';

// The Python authority fixture owns this loopback server and isolated synthetic account.
const {origin, password} = JSON.parse(await Bun.stdin.text());
if (typeof origin !== 'string' || !/^http:\/\/127\.0\.0\.1:[0-9]+\/$/.test(origin) || typeof password !== 'string') {
  throw new Error('invalid isolated fixture');
}
let cookie = '';
const transport = (async (path: string | URL | Request, options?: RequestInit) => {
  const headers = new Headers(options?.headers);
  headers.set('Origin', origin.replace(/\/$/, ''));
  if (cookie) headers.set('Cookie', cookie);
  const response = await fetch(new URL(String(path), origin), {...options, headers, redirect: 'error'});
  const updated = response.headers.get('set-cookie');
  if (updated) cookie = /Max-Age=0(?:;|$)/i.test(updated) ? '' : updated.split(';', 1)[0]!;
  return response;
}) as typeof fetch;
const api = new NativeApi(transport);
function check(value: unknown) { if (!value) throw new Error('native client contract mismatch'); }
check((await api.access()).user === null);
try { await api.settings('personal'); throw new Error('guest settings accepted'); }
catch (error) { check(error instanceof NativeRequestError && error.status === 401); }
await api.signIn('fixture-admin', password);
const access = await api.access();
check(access.user?.id === 'fixture-admin' && access.user.role === 'administrator');
const settings = await api.settings('personal');
check(settings.configuration.systems.length === 0 && settings.configuration.sessions.length === 0);
try { await api.open('not-configured', 'personal'); throw new Error('unknown saved session accepted'); }
catch (error) { check(error instanceof NativeRequestError && error.status === 404); }
await api.signOut();
check((await api.access()).user === null);
try { await api.settings('personal'); throw new Error('revoked settings accepted'); }
catch (error) { check(error instanceof NativeRequestError && error.status === 401); }
console.log(JSON.stringify({native_client_http: true, signin: true, settings: true, logout_revocation: true, no_node_path: true}));
