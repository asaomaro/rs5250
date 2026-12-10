import {describe, expect, it} from 'bun:test';
import {NativeApi, NativeRequestError} from '../src/native/api.js';
import {NativePrinterClient} from '../src/native/printer-client.js';

const handle = '0123456789abcdef0123456789abcdef';
const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), {status, headers: {'Content-Type': 'application/json'}});

function summary(overrides: Record<string, unknown> = {}) {
  return {
    handle,
    state: 'waiting_for_output',
    failure: null,
    jobs: [{id: 1, format: 'scs', pages: 2, boundary: 'eoj', truncated: false, available: true, judgment: 'awaiting'}],
    evicted_jobs: 0,
    last_decision: null,
    abandoned_decision: null,
    ...overrides,
  };
}

describe('native 5250 printer client ownership and explicit EOJ decisions', () => {
  it('connects, exposes preview/file URLs, submits explicit decision, and closes cleanly', async () => {
    const calls: string[] = [];
    let decided = false;
    const api = new NativeApi((async (url, init) => {
      const target = String(url), method = init?.method ?? 'GET';
      calls.push(`${method} ${target}`);
      if (method === 'POST' && target === '/api/printers') return json({handle, state: 'connecting'}, 202);
      if (method === 'GET' && target === `/api/printers/${handle}`) {
        return json(decided ? summary({state: 'ready', jobs: [{id: 1, format: 'scs', pages: 2, boundary: 'eoj', truncated: false, available: true, judgment: 'written'}]}) : summary());
      }
      if (method === 'POST' && target === `/api/printers/${handle}/jobs/1/decision`) {
        decided = true;
        return json({job: 1, decision: 'written', accepted: true, delivery: 'flushed'});
      }
      if (method === 'DELETE' && target === `/api/printers/${handle}`) return json({state: 'closed'});
      throw new Error('unexpected ' + method + ' ' + target);
    }) as typeof fetch);

    const seen: number[] = [];
    const client = new NativePrinterClient({summary: s => seen.push(s.jobs.length), ended: () => {}}, api);
    const initial = await client.connect('prt01', 'personal');
    expect(initial.jobs).toHaveLength(1);
    expect(client.previewUrl(1)).toBe(`/api/printers/${handle}/jobs/1/preview`);
    expect(client.fileUrl(1)).toBe(`/api/printers/${handle}/jobs/1/file`);
    const receipt = await client.decide(1, 'written');
    expect(receipt).toEqual({job: 1, decision: 'written', accepted: true, delivery: 'flushed'});
    await client.close();
    expect(client.connection).toBeUndefined();
    expect(calls).toContain(`DELETE /api/printers/${handle}`);
    expect(seen.length).toBeGreaterThanOrEqual(2);
  });

  it('keeps printer open and does not retry on 409 conflict, and ignores late decision after close', async () => {
    const ended: string[] = [];
    let decisionCalls = 0;
    let release!: (r: Response) => void;
    const api = new NativeApi((async (url, init) => {
      const target = String(url), method = init?.method ?? 'GET';
      if (method === 'POST' && target === '/api/printers') return json({handle, state: 'connecting'}, 202);
      if (method === 'GET' && target === `/api/printers/${handle}`) return json(summary());
      if (method === 'POST' && target.endsWith('/decision')) {
        decisionCalls++;
        if (decisionCalls === 1) return json({code: 'STALE_JOB'}, 409);
        return new Promise<Response>(resolve => { release = resolve; });
      }
      if (method === 'DELETE') return json({state: 'closed'});
      throw new Error('unexpected');
    }) as typeof fetch);

    const client = new NativePrinterClient({summary: () => {}, ended: r => ended.push(r)}, api);
    await client.connect('prt01', 'personal');
    expect(await client.decide(1, 'cancel')).toBe('conflict');
    expect(ended).toEqual([]);
    expect(client.connection).toBe(handle);
    const pending = client.decide(1, 'written');
    await client.close();
    release(json({job: 1, decision: 'written', accepted: true, delivery: 'sent'}));
    await expect(pending).rejects.toBeInstanceOf(NativeRequestError);
    expect(decisionCalls).toBe(2);
  });
});
