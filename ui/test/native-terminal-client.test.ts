import {describe, expect, it} from 'bun:test';
import {NativeApi, NativeRequestError} from '../src/native/api.js';
import {NativeTerminalClient} from '../src/native/terminal-client.js';

const handle = 'a'.repeat(32);
const page = (version = '7', message_waiting = false) => ({state: 'open', presentation: 'display', view: {
  ccsid: 37, version, rows: 24, cols: 80, cells: Array.from({length: 24 * 80}, () => [null, 1, 0, 0]),
  cell_kinds: Array(24 * 80).fill('null'), fields: [], cursor: 0, caret_position: 0,
  locked: false, insert: false, home: 0, cursor_input_only: false, command_attention: [],
  sysreq: false, error_message: false, message_waiting, alarm_count: 0,
  grid: [], windows: [], selections: [], scrollbars: [],
}});
const json = (value: unknown, etag?: string) => new Response(JSON.stringify(value), {headers: etag ? {ETag: etag} : {}});

describe('native terminal request ownership', () => {
  it('sends one captured version and rejects a stale draft before network input', async () => {
    const calls: {url: string; init: RequestInit | undefined}[] = [];
    const replies = [json({handle}), json(page(), '"v7"'), json({outcome: 'accepted', next: page('8')}), json({})];
    const api = new NativeApi((async (url, init) => { calls.push({url: String(url), init}); return replies.shift()!; }) as typeof fetch);
    const seen: string[] = [];
    const client = new NativeTerminalClient({view: view => seen.push(view.version), ended: () => {}}, api);
    await client.connect('display', 'personal');
    await expect(client.input('6', {type: 'aid', key: 'Enter'})).rejects.toBeInstanceOf(NativeRequestError);
    expect(calls).toHaveLength(2);
    expect(await client.input('7', {type: 'commit_draft', fields: [], cursor: 0, aid: 'Enter'})).toBe('accepted');
    expect(seen).toEqual(['7', '8']);
    expect(JSON.parse(calls[2]!.init!.body as string).version).toBe('7');
    await client.close();
    expect(calls.filter(call => call.url.endsWith('/input'))).toHaveLength(1);
    expect(client.connection).toBeUndefined();
  });
  it('retires an open reply that arrives after the tab was closed', async () => {
    let release!: (response: Response) => void;
    const calls: string[] = [];
    const api = new NativeApi((async (url, init) => {
      calls.push(init?.method + ' ' + String(url));
      if (init?.method === 'POST') return new Promise<Response>(resolve => { release = resolve; });
      return json({});
    }) as typeof fetch);
    const client = new NativeTerminalClient({view: () => { throw new Error('late view'); }, ended: () => {}}, api);
    const pending = client.connect('display', 'personal');
    await client.close();
    release(json({handle}));
    await expect(pending).rejects.toBeInstanceOf(NativeRequestError);
    expect(calls).toEqual(['POST /api/terminals', 'DELETE /api/terminals/' + handle]);
    expect(client.connection).toBeUndefined();
  });
  it('does not retry input after a lost response and retires its owned connection', async () => {
    let inputs = 0, deletes = 0;
    const api = new NativeApi((async (url, init) => {
      if (String(url).endsWith('/input')) { inputs++; throw new Error('synthetic response loss'); }
      if (init?.method === 'DELETE') { deletes++; return json({}); }
      return json(init?.method === 'POST' ? {handle} : page());
    }) as typeof fetch);
    const ended: string[] = [];
    const client = new NativeTerminalClient({view: () => {}, ended: reason => ended.push(reason)}, api);
    await client.connect('display', 'personal');
    await expect(client.input('7', {type: 'aid', key: 'Enter'})).rejects.toThrow();
    expect(inputs).toBe(1); expect(deletes).toBe(1);
    expect(ended).toEqual(['unavailable']);
    expect(client.version).toBeUndefined();
  });
  it('does not publish a late input response after close', async () => {
    let release!: (response: Response) => void;
    const api = new NativeApi((async (url, init) => {
      if (String(url).endsWith('/input')) return new Promise<Response>(resolve => { release = resolve; });
      return json(init?.method === 'POST' ? {handle} : init?.method === 'DELETE' ? {} : page());
    }) as typeof fetch);
    const versions: string[] = [];
    const client = new NativeTerminalClient({view: view => versions.push(view.version), ended: () => {}}, api);
    await client.connect('display', 'personal');
    const pending = client.input('7', {type: 'aid', key: 'Enter'});
    await client.close();
    release(json({outcome: 'accepted', next: page('8')}));
    await expect(pending).rejects.toBeInstanceOf(NativeRequestError);
    expect(versions).toEqual(['7']);
    expect(client.connection).toBeUndefined();
  });
  it('handles conditional reads without decoding a 304 body', async () => {
    let request: RequestInit | undefined;
    const api = new NativeApi((async (_url, init) => { request = init; return new Response(null, {status: 304}); }) as typeof fetch);
    expect(await api.poll(handle, '"v7"')).toEqual({etag: '"v7"', snapshot: null});
    expect(new Headers(request?.headers).get('If-None-Match')).toBe('"v7"');
  });
  it('keeps the live session open on server 409 STALE_DISPLAY and returns stale', async () => {
    const ended: string[] = [];
    let deletes = 0;
    const api = new NativeApi((async (url, init) => {
      if (String(url).endsWith('/input')) return new Response(JSON.stringify({error: 'STALE_DISPLAY'}), {status: 409, headers: {'Content-Type': 'application/json'}});
      if (init?.method === 'DELETE') { deletes++; return new Response(null, {status: 204}); }
      return json(init?.method === 'POST' ? {handle} : page('7'));
    }) as typeof fetch);
    const client = new NativeTerminalClient({view: () => {}, ended: reason => ended.push(reason)}, api);
    await client.connect('display', 'personal');
    expect(await client.input('7', {type: 'aid', key: 'Enter'})).toBe('stale');
    expect(ended).toEqual([]);
    expect(deletes).toBe(0);
    expect(client.connection).toBe(handle);
    await client.close();
  });
  it('uses VT input_version for text/key/paste and display version for resize', async () => {
    const sent: {version: string; type: string}[] = [];
    const vtPage = (version: string, inputVersion: string) => ({
      state: 'open', protocol: 'vt', view: {
        version, input_version: inputVersion, rows: 24, cols: 80,
        cells: Array.from({length: 1920}, () => [null, 1, null, null, 0]),
        cursor: 0, input_masked: false, locked: false, insert: false, alternate: false,
      },
    });
    const api = new NativeApi((async (url, init) => {
      if (String(url).endsWith('/input')) {
        const body = JSON.parse(String(init?.body)) as {version: string; action: {type: string}};
        sent.push({version: body.version, type: body.action.type});
        return json({outcome: 'accepted', next: vtPage('8', 'vt-10')});
      }
      if (init?.method === 'DELETE') return new Response(null, {status: 204});
      return json(init?.method === 'POST' ? {handle} : vtPage('7', 'vt-9'));
    }) as typeof fetch);
    const client = new NativeTerminalClient({view: () => {}, frame: () => {}, ended: () => {}}, api);
    const payload = await client.connectDisplay('vt-shell', 'personal');
    expect(payload.protocol).toBe('vt');
    expect(client.version).toBe('7');
    expect(client.inputVersion).toBe('vt-9');
    await expect(client.input('7', {type: 'text', text: 'a'})).rejects.toBeInstanceOf(NativeRequestError);
    expect(await client.input('vt-9', {type: 'text', text: 'a'})).toBe('accepted');
    expect(await client.input('8', {type: 'resize', rows: 30, columns: 100})).toBe('accepted');
    expect(sent).toEqual([{version: 'vt-9', type: 'text'}, {version: '8', type: 'resize'}]);
    await client.close();
  });

  it('uses WebSocket for push/input, treats in-flight pushed snapshots as input origin, guards version rollback, and answers ping', async () => {
    const sentFrames: string[] = [];
    let activeWs: FakeWebSocket | undefined;
    class FakeWebSocket {
      static readonly CONNECTING = 0;
      static readonly OPEN = 1;
      static readonly CLOSING = 2;
      static readonly CLOSED = 3;
      readyState = FakeWebSocket.OPEN;
      onmessage: ((ev: MessageEvent) => void) | null = null;
      onclose: (() => void) | null = null;
      constructor(public readonly url: string) { activeWs = this; }
      send(data: string): void { sentFrames.push(data); }
      close(): void { this.readyState = FakeWebSocket.CLOSED; }
      emitMessage(payload: unknown): void {
        this.onmessage?.({data: JSON.stringify(payload)} as MessageEvent);
      }
    }

    const origWs = globalThis.WebSocket;
    const origLoc = globalThis.location;
    const origFetch = globalThis.fetch;
    (globalThis as unknown as {WebSocket: typeof FakeWebSocket}).WebSocket = FakeWebSocket;
    (globalThis as unknown as {location: {protocol: string; host: string}}).location = {protocol: 'http:', host: '127.0.0.1:18525'};
    (globalThis as unknown as {fetch: typeof fetch}).fetch = (async (_url, init) => {
      if (init?.method === 'POST') return json({handle});
      return new Response(null, {status: 204});
    }) as typeof fetch;

    try {
      const seen: {version: string; origin: 'host' | 'input'}[] = [];
      const api = new NativeApi();
      expect(api.supportsWebSocket).toBe(true);
      const client = new NativeTerminalClient({
        view: (view, origin) => seen.push({version: view.version, origin}),
        ended: () => {},
      }, api);

      const connectPromise = client.connect('display', 'personal');
      // Wait a microtask for POST /terminals + WebSocket creation
      await new Promise(r => setTimeout(r, 0));
      expect(activeWs?.url).toBe(`ws://127.0.0.1:18525/api/terminals/${handle}/ws`);
      activeWs!.emitMessage({type: 'snapshot', etag: '"v7"', snapshot: page('7')});
      const initial = await connectPromise;
      expect(initial.version).toBe('7');

      // Heartbeat ping -> pong
      activeWs!.emitMessage({type: 'ping'});
      expect(sentFrames).toContain('{"type":"pong"}');

      // Start an input request over WebSocket; host pushes new snapshot ('8') BEFORE input_reply arrives.
      const inputPromise = client.input('7', {type: 'aid', key: 'Enter'});
      const req = JSON.parse(sentFrames[sentFrames.length - 1]!) as {type: string; id: number; version: string};
      expect(req.type).toBe('input');
      expect(req.version).toBe('7');

      activeWs!.emitMessage({type: 'snapshot', etag: '"v8"', snapshot: page('8')});
      // Late input_reply carries older version '7' -> must NOT roll back version '8'
      activeWs!.emitMessage({type: 'input_reply', id: req.id, ok: true, reply: {outcome: 'accepted', next: page('7')}});
      expect(await inputPromise).toBe('accepted');
      expect(client.version).toBe('8');

      // Unsolicited host push while idle MUST have origin === 'host'
      activeWs!.emitMessage({type: 'snapshot', etag: '"v9"', snapshot: page('9')});
      expect(seen).toEqual([
        {version: '8', origin: 'input'},
        {version: '9', origin: 'host'},
      ]);
      await client.close();
    } finally {
      (globalThis as unknown as {WebSocket: typeof WebSocket}).WebSocket = origWs;
      (globalThis as unknown as {location: Location}).location = origLoc;
      (globalThis as unknown as {fetch: typeof fetch}).fetch = origFetch;
    }
  });
});
