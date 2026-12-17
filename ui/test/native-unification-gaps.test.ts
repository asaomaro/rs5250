import {describe, expect, it} from 'bun:test';
import {NativeApi, NativeRequestError, type NativeSettings} from '../src/native/api.js';
import {NativePrinterClient} from '../src/native/printer-client.js';
import {settingsForVue} from '../src/native/settings.js';
import {screenForVue, type NativeView} from '../src/native/screen.js';

const HANDLE_A = '0123456789abcdef0123456789abcdef';
const HANDLE_P = 'fedcba9876543210fedcba9876543210';

function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {status, headers: {'content-type': 'application/json'}});
}

describe('Vue unification gaps: associated printer, borrowed printer handle, attached scrollbars', () => {
  it('parses GET /api/terminals/{handle}/printer states and rejects invalid payloads', async () => {
    const replies: unknown[] = [
      {state: 'none'},
      {state: 'device'},
      {state: 'connecting'},
      {state: 'unavailable', reason: 'failed'},
      {state: 'unavailable', reason: 'timeout'},
      {state: 'ready', handle: HANDLE_P, label: 'AssocPRT'},
      {state: 'unavailable', reason: 'bogus'},
    ];
    let idx = 0;
    const api = new NativeApi((async () => jsonResponse(replies[idx++])) as unknown as typeof fetch);

    expect(await api.associatedPrinter(HANDLE_A)).toEqual({state: 'none'});
    expect(await api.associatedPrinter(HANDLE_A)).toEqual({state: 'device'});
    expect(await api.associatedPrinter(HANDLE_A)).toEqual({state: 'connecting'});
    expect(await api.associatedPrinter(HANDLE_A)).toEqual({state: 'unavailable', reason: 'failed'});
    expect(await api.associatedPrinter(HANDLE_A)).toEqual({state: 'unavailable', reason: 'timeout'});
    expect(await api.associatedPrinter(HANDLE_A)).toEqual({state: 'ready', handle: HANDLE_P, label: 'AssocPRT'});
    await expect(api.associatedPrinter(HANDLE_A)).rejects.toBeInstanceOf(NativeRequestError);
  });

  it('attaches to an associated printer handle without sending DELETE on close', async () => {
    const calls: {method: string; url: string}[] = [];
    const api = new NativeApi((async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = typeof input === 'string' ? input : input instanceof URL ? input.toString() : input.url;
      calls.push({method: init?.method ?? 'GET', url});
      return jsonResponse({
        handle: HANDLE_P,
        state: 'ready',
        failure: null,
        jobs: [],
        evicted_jobs: 0,
        last_decision: null,
        abandoned_decision: null,
      });
    }) as unknown as typeof fetch);

    const summaries: string[] = [];
    const client = new NativePrinterClient({
      summary(s) { summaries.push(s.handle); },
      ended() {},
    }, api);

    const summary = await client.attach(HANDLE_P);
    expect(summary.handle).toBe(HANDLE_P);
    expect(summaries).toEqual([HANDLE_P]);
    await client.close();
    expect(calls.some(c => c.method === 'DELETE')).toBe(false);
  });

  it('maps display_options.associated_printer into Vue session configs', () => {
    const settings: NativeSettings = {
      version: 'v1',
      configuration: {
        systems: [{id: 'sys1', label: 'Sys1', endpoint: {host: '127.0.0.1', port: 23, security: 'plaintext'}}],
        sessions: [
          {
            id: 'd1', label: 'D1', system: 'sys1', kind: 'display', ccsid: 37, device: null,
            display_options: {protocol: 'tn5250', associated_printer: {kind: 'device', name: 'PRT01'}},
          },
          {
            id: 'd2', label: 'D2', system: 'sys1', kind: 'display', ccsid: 37, device: null,
            display_options: {protocol: 'tn5250', associated_printer: {kind: 'session', session: 'p1'}},
          },
          {id: 'p1', label: 'P1', system: 'sys1', kind: 'printer', ccsid: 37, device: null},
        ],
      },
    };
    const vue = settingsForVue(settings, 'personal');
    expect(vue.sessions[0]!.associatedPrinter).toBe('PRT01');
    expect(vue.sessions[1]!.associatedPrinterSession).toBe('personal:p1');
  });

  it('projects both standalone and selection-attached scrollbars for ScreenGrid', () => {
    const view: NativeView = {
      version: 'v1',
      rows: 24,
      cols: 80,
      ccsid: 37,
      cursor: 0,
      keyboard_locked: false,
      message_waiting: false,
      error_message: null,
      cells: Array.from({length: 24 * 80}, () => [' ', 0, 0x20, 0] as [string, number, number, number]),
      cell_kinds: Array.from({length: 24 * 80}, () => 'sbcs' as const),
      privacy_spans: [],
      fields: [],
      grid: [],
      windows: [],
      selections: [{
        kind: 'single',
        choices: [{origin: 80, text_start: 80, text_length: 4, selected: false, focused: true, available: true}],
        bar: {cells: [{at: 90, click: true, drag: false}, {at: 170, click: true, drag: true}, {at: 250, click: true, drag: false}]},
      }],
      scrollbars: [{cells: [{at: 79, click: true, drag: false}, {at: 159, click: true, drag: true}]}],
    };
    const snap = screenForVue(HANDLE_A, view);
    expect(snap.gui?.scrollBars).toHaveLength(2);
    expect(snap.gui?.scrollBars[0]!.id).toBe(0);
    expect(snap.gui?.scrollBars[1]!.id).toBe(1);
    expect(snap.gui?.scrollBars[1]!.sliderPos).toBe(1);
  });
});
