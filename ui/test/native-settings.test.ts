import {describe, expect, it} from 'bun:test';
import {NativeApi, NativeRequestError} from '../src/native/api.js';
import {settingsForVue, parseSettingsRef} from '../src/native/settings.js';

const configuration = {
  systems: [{id: 'host', label: '接続先', endpoint: {host: 'example.invalid', port: 23, security: 'plaintext'}}],
  sessions: [{id: 'display', label: '5250端末', system: 'host', kind: 'display', ccsid: 939, device: null}],
};
function api(value: unknown) {
  return new NativeApi((async () => new Response(JSON.stringify(value))) as typeof fetch);
}

describe('native settings for existing Vue menus', () => {
  it('keeps same-named systems and sessions in separate native scopes', async () => {
    const settings = await api({version: '7', configuration}).settings('personal');
    const personal = settingsForVue(settings, 'personal');
    const shared = settingsForVue(settings, 'shared');
    expect(personal.systems[0]!.ref).toBe('personal:host');
    expect(shared.systems[0]!.ref).toBe('shared:host');
    expect(personal.sessions[0]!.system).toBe('personal:host');
    expect(shared.sessions[0]!.system).toBe('shared:host');
    expect(personal.sessions[0]!.terminal).toBe('5250');
    expect(personal.sessions[0]!.ccsid).toBe(939);
    expect(personal.systems[0]!.autoSignon).toBe(false);
    expect(parseSettingsRef('personal:host')).toEqual({scope: 'personal', id: 'host'});
    expect(parseSettingsRef('own:host')).toBeUndefined();
    expect(parseSettingsRef('srv:host')).toBeUndefined();
  });
  it('refuses malformed settings and dangling/colliding identities before menus use them', async () => {
    const changes = [
      {systems: [{...configuration.systems[0], endpoint: {host: 'x', port: 0, security: 'plaintext'}}], sessions: []},
      {systems: [{...configuration.systems[0], endpoint: {host: 'x', port: 23, security: 'unknown'}}], sessions: []},
      {systems: configuration.systems, sessions: [{...configuration.sessions[0], system: 'missing'}]},
      {systems: [...configuration.systems, ...configuration.systems], sessions: []},
      {systems: configuration.systems, sessions: [...configuration.sessions, ...configuration.sessions]},
      {systems: configuration.systems, sessions: [{...configuration.sessions[0], kind: 'unrecognized'}]},
      {systems: configuration.systems, sessions: [{...configuration.sessions[0], ccsid: '939'}]},
      {systems: configuration.systems, sessions: [{...configuration.sessions[0], display_options: []}]},
    ];
    for (const configuration of changes) {
      await expect(api({version: '7', configuration}).settings('personal')).rejects.toBeInstanceOf(NativeRequestError);
    }
  });
});
