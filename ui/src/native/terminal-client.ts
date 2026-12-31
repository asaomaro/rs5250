/** One Vue tab owns one native handle. Requests never become old WebSocket frames. */
import {NativeApi, NativeRequestError, type NativeAction, type NativeMacroStepField, type NativeScope} from './api.js';
import {nativeView, type NativeView} from './screen.js';
import {nativeFrame, type NativeFrame} from './frame.js';

export type NativeDisplayPayload =
  | {protocol: 'tn5250'; view: NativeView}
  | {protocol: 'tn3270' | 'vt'; frame: NativeFrame};

export interface NativeTerminalEvents {
  view(view: NativeView, origin: 'host' | 'input'): void;
  frame?(protocol: 'tn3270' | 'vt', frame: NativeFrame, origin: 'host' | 'input'): void;
  ended(reason: 'closed' | 'failed' | 'unavailable'): void;
}

export class NativeTerminalClient {
  readonly kind = 'native' as const;
  private readonly lifetime = new AbortController();
  private reading: AbortController | undefined;
  private ws: WebSocket | undefined;
  private wsSeq = 0;
  private readonly wsPending = new Map<number, {resolve: (reply: Record<string, unknown>) => void; reject: (error: unknown) => void; timer: ReturnType<typeof setTimeout>}>();
  private eventSource: EventSource | undefined;
  private connectWaiter: {
    resolve: (payload: NativeDisplayPayload) => void;
    reject: (error: unknown) => void;
  } | undefined;
  private timer: ReturnType<typeof setTimeout> | undefined;
  private handle: string | undefined;
  private latest: NativeView | undefined;
  private latestFrame: NativeFrame | undefined;
  private protocol: 'tn5250' | 'tn3270' | 'vt' = 'tn5250';
  private etag: string | undefined;
  private epoch = 0;
  private phase: 'new' | 'connecting' | 'open' | 'closed' = 'new';
  private mutating = false;
  private vtPausedForPoll = false;
  private vtQueue: {
    action: NativeAction;
    resolve: (outcome: 'accepted' | 'rejected' | 'ignored' | 'stale' | 'interrupted') => void;
    reject: (error: unknown) => void;
    retried?: boolean;
  }[] = [];

  private isVtInputAction(action: NativeAction): boolean {
    return action.type === 'text' || action.type === 'paste' || action.type === 'key' || action.type === 'mouse';
  }

  constructor(private readonly events: NativeTerminalEvents, private readonly api = new NativeApi()) {}

  get connection(): string | undefined { return this.handle; }
  get version(): string | undefined { return this.latest?.version ?? this.latestFrame?.version; }
  get inputVersion(): string | undefined { return this.latestFrame?.input_version; }

  /** Initial acquisition has one deadline and one open request, including a close racing its reply. */
  async connect(session: string, scope: NativeScope): Promise<NativeView> {
    const payload = await this.connectDisplay(session, scope);
    if (payload.protocol !== 'tn5250') throw new NativeRequestError(0, 'INVALID_REPLY');
    return payload.view;
  }

  /** Acquire any saved display protocol (5250, TN3270, VT) under one bounded ownership lifecycle. */
  async connectDisplay(session: string, scope: NativeScope): Promise<NativeDisplayPayload> {
    if (this.phase !== 'new') throw new NativeRequestError(0, 'INVALID_STATE');
    this.phase = 'connecting';
    const epoch = this.epoch;
    try {
      const handle = await this.api.open(session, scope, this.lifetime.signal);
      if (!this.active(epoch)) {
        await this.api.close(handle);
        throw new NativeRequestError(0, 'CLOSED');
      }
      this.handle = handle;
      if (this.api.supportsWebSocket) {
        return await this.connectViaWebSocket(handle, epoch);
      }
      if (this.api.supportsEvents) {
        return await this.connectViaEvents(handle, epoch);
      }
      const deadline = Date.now() + 30000;
      while (this.active(epoch)) {
        const started = Date.now();
        const response = await this.api.poll(handle, this.etag, this.lifetime.signal, this.etag ? 5000 : undefined);
        if (!this.active(epoch)) break;
        this.etag = response.etag;
        const payload = this.consume(response.snapshot);
        if (payload) {
          this.phase = 'open';
          this.schedule(10);
          return payload;
        }
        if (Date.now() >= deadline) throw new NativeRequestError(0, 'CONNECT_TIMEOUT');
        if (Date.now() - started < 50) await this.pause(50);
      }
      throw new NativeRequestError(0, 'CLOSED');
    } catch (error) {
      await this.close().catch(() => {});
      throw error;
    }
  }

  /** Capture the draft's original publication. Aborting a GET never retries an AID. */
  async input(version: string, action: NativeAction): Promise<'accepted' | 'rejected' | 'ignored' | 'stale' | 'interrupted'> {
    if (this.phase !== 'open' || !this.handle) throw new NativeRequestError(0, 'INVALID_STATE');
    if (this.protocol === 'vt' && (this.mutating || this.vtPausedForPoll || this.vtQueue.length > 0)) {
      return new Promise((resolve, reject) => {
        this.vtQueue.push({action, resolve, reject});
      });
    }
    if (this.mutating) throw new NativeRequestError(0, 'INVALID_STATE');
    return this.executeInput(version, action);
  }

  private async executeInput(version: string, action: NativeAction, vtRetried = false): Promise<'accepted' | 'rejected' | 'ignored' | 'stale' | 'interrupted'> {
    if (this.phase !== 'open' || !this.handle) throw new NativeRequestError(0, 'INVALID_STATE');
    const expected = this.protocol === 'vt' && this.isVtInputAction(action)
      ? this.latestFrame?.input_version
      : this.version;
    if (version !== expected) throw new NativeRequestError(409, 'STALE_DISPLAY');
    this.mutating = true;
    this.cancelRead();
    const epoch = ++this.epoch;
    let triggerImmediatePoll = false;
    try {
      const reply = this.hasOpenWebSocket()
        ? await this.sendWsRequest({type: 'input', version, action})
        : await this.api.input(this.handle, version, action, this.lifetime.signal);
      if (!this.active(epoch)) throw new NativeRequestError(0, 'CLOSED');
      const outcome = reply.outcome;
      if (typeof outcome !== 'string' || !['accepted', 'rejected', 'ignored', 'stale', 'interrupted'].includes(outcome)) throw new NativeRequestError(0, 'INVALID_REPLY');
      this.etag = undefined;
      const hasNext = reply.next !== null && reply.next !== undefined;
      if (hasNext) this.consume(reply.next, 'input');
      if (outcome === 'stale' && !hasNext && this.protocol === 'vt') {
        this.vtPausedForPoll = true;
        triggerImmediatePoll = true;
        if (!vtRetried) {
          return new Promise((resolve, reject) => {
            this.vtQueue.unshift({action, resolve, reject, retried: true});
          });
        }
        return 'stale';
      }
      if (outcome === 'interrupted') {
        this.events.ended('unavailable');
        await this.close().catch(() => {});
      }
      return outcome as 'accepted' | 'rejected' | 'ignored' | 'stale' | 'interrupted';
    } catch (error) {
      if (error instanceof NativeRequestError && error.status === 409 && error.code === 'STALE_DISPLAY') {
        // Server rejected before admitting input; keep the live handle and fetch the newer view.
        this.etag = undefined;
        if (this.protocol === 'vt') {
          this.vtPausedForPoll = true;
          triggerImmediatePoll = true;
          if (!vtRetried) {
            return new Promise((resolve, reject) => {
              this.vtQueue.unshift({action, resolve, reject, retried: true});
            });
          }
        }
        return 'stale';
      }
      if (error instanceof NativeRequestError && error.status === 400 && error.code === 'INVALID_INPUT') {
        return 'rejected';
      }
      // The server might have accepted the AID. Close this owned handle without another input.
      if (this.active(epoch)) this.events.ended('unavailable');
      await this.close().catch(() => {});
      throw error;
    } finally {
      this.mutating = false;
      if (triggerImmediatePoll && this.phase === 'open' && !this.hasLivePush()) {
        void this.read();
      } else {
        this.flushVtQueue();
        if (!this.hasLivePush()) this.schedule(0);
      }
    }
  }

  private flushVtQueue(): void {
    if (this.protocol !== 'vt' || this.phase !== 'open' || this.mutating || this.vtPausedForPoll || this.vtQueue.length === 0) return;
    const next = this.vtQueue.shift()!;
    const nextVersion = this.isVtInputAction(next.action)
      ? this.latestFrame?.input_version
      : this.version;
    if (!nextVersion) {
      next.reject(new NativeRequestError(0, 'INVALID_STATE'));
      this.flushVtQueue();
      return;
    }
    void this.executeInput(nextVersion, next.action, next.retried === true).then(next.resolve, next.reject);
  }

  /** Execute one TN5250 macro step with optional server-resolved secret references. */
  async macroStep(
    version: string,
    aid: string,
    cursor: number,
    fields: NativeMacroStepField[]
  ): Promise<'accepted' | 'rejected' | 'ignored' | 'stale' | 'interrupted'> {
    if (this.phase !== 'open' || !this.handle || this.mutating) throw new NativeRequestError(0, 'INVALID_STATE');
    if (version !== this.version) throw new NativeRequestError(409, 'STALE_DISPLAY');
    this.mutating = true;
    this.cancelRead();
    const epoch = ++this.epoch;
    try {
      const reply = this.hasOpenWebSocket()
        ? await this.sendWsRequest({type: 'macro_step', version, aid, cursor, fields})
        : await this.api.macroStep(this.handle, {version, aid, cursor, fields}, this.lifetime.signal);
      if (!this.active(epoch)) throw new NativeRequestError(0, 'CLOSED');
      const outcome = reply.outcome;
      if (typeof outcome !== 'string' || !['accepted', 'rejected', 'ignored', 'stale', 'interrupted'].includes(outcome)) {
        throw new NativeRequestError(0, 'INVALID_REPLY');
      }
      this.etag = undefined;
      if (reply.next !== null && reply.next !== undefined) this.consume(reply.next, 'input');
      if (outcome === 'interrupted') {
        this.events.ended('unavailable');
        await this.close().catch(() => {});
      }
      return outcome as 'accepted' | 'rejected' | 'ignored' | 'stale' | 'interrupted';
    } catch (error) {
      if (error instanceof NativeRequestError && error.status === 409 && error.code === 'STALE_DISPLAY') {
        this.etag = undefined;
        return 'stale';
      }
      if (error instanceof NativeRequestError && (error.status === 400 || error.status === 403 || error.status === 404 || error.status === 409)) {
        // Rejected before admitting input (invalid draft, missing macro, missing key, etc.): keep session alive.
        throw error;
      }
      if (this.active(epoch)) this.events.ended('unavailable');
      await this.close().catch(() => {});
      throw error;
    } finally {
      this.mutating = false;
      if (!this.hasLivePush()) this.schedule(0);
    }
  }

  /** Retire local ownership before DELETE, so a late read/input cannot publish into another tab. */
  async close(keepalive = false): Promise<void> {
    if (this.phase === 'closed') return;
    this.phase = 'closed';
    this.epoch++;
    this.vtPausedForPoll = false;
    this.stopWebSocket();
    this.stopEventStream();
    this.cancelRead();
    this.lifetime.abort();
    if (this.connectWaiter) {
      const waiter = this.connectWaiter;
      this.connectWaiter = undefined;
      waiter.reject(new NativeRequestError(0, 'CLOSED'));
    }
    const pending = this.vtQueue.splice(0, this.vtQueue.length);
    for (const item of pending) item.reject(new NativeRequestError(0, 'CLOSED'));
    this.latest = undefined;
    this.latestFrame = undefined;
    const handle = this.handle;
    this.handle = undefined;
    if (handle) await this.api.close(handle, undefined, keepalive);
  }

  private active(epoch: number): boolean { return this.phase !== 'closed' && this.epoch === epoch; }
  private cancelRead(): void {
    this.reading?.abort(); this.reading = undefined;
    if (this.timer !== undefined) clearTimeout(this.timer);
    this.timer = undefined;
  }
  private async pause(ms: number): Promise<void> {
    await new Promise<void>(resolve => {
      const timer = setTimeout(done, ms);
      const signal = this.lifetime.signal;
      function done() { clearTimeout(timer); signal.removeEventListener('abort', done); resolve(); }
      if (signal.aborted) done(); else signal.addEventListener('abort', done, {once: true});
    });
  }
  private isOlderVersion(incoming: string, current: string | undefined): boolean {
    if (current === undefined) return false;
    const inc = Number(incoming);
    const cur = Number(current);
    return Number.isFinite(inc) && Number.isFinite(cur) && inc < cur;
  }

  private consume(snapshot: unknown, origin: 'host' | 'input' = 'host'): NativeDisplayPayload | undefined {
    if (snapshot === null) return undefined;
    if (!snapshot || typeof snapshot !== 'object' || Array.isArray(snapshot)) throw new NativeRequestError(0, 'INVALID_REPLY');
    const value = snapshot as Record<string, unknown>;
    if (value.state === 'connecting') return undefined;
    if (value.state === 'closed' || value.state === 'failed') {
      const state = value.state;
      const rawReason = typeof value.reason === 'string' ? value.reason : typeof value.failure === 'string' ? value.failure : undefined;
      const failure = rawReason && /^[a-z0-9_]{1,32}$/.test(rawReason)
        ? `CONNECTION_FAILED_${rawReason.toUpperCase()}`
        : 'CONNECTION_ENDED';
      if (this.connectWaiter) {
        const waiter = this.connectWaiter;
        this.connectWaiter = undefined;
        waiter.reject(new NativeRequestError(0, failure));
      }
      void this.close().catch(() => {});
      this.events.ended(state);
      throw new NativeRequestError(0, failure);
    }
    if (value.state !== 'open') throw new NativeRequestError(0, 'INVALID_REPLY');
    if (value.view === null) return undefined;
    if (value.protocol === 'tn3270' || value.protocol === 'vt') {
      this.protocol = value.protocol;
      const frame = nativeFrame(value.view);
      if (origin === 'input' && this.isOlderVersion(frame.version, this.latestFrame?.version)) {
        return {protocol: value.protocol, frame: this.latestFrame!};
      }
      this.latest = undefined;
      this.latestFrame = frame;
      const payload: NativeDisplayPayload = {protocol: value.protocol, frame};
      if (this.connectWaiter) {
        this.phase = 'open';
        const waiter = this.connectWaiter;
        this.connectWaiter = undefined;
        waiter.resolve(payload);
        return payload;
      }
      this.events.frame?.(value.protocol, frame, origin);
      return payload;
    }
    this.protocol = 'tn5250';
    const view = nativeView(value.view);
    if (origin === 'input' && this.isOlderVersion(view.version, this.latest?.version)) {
      return {protocol: 'tn5250', view: this.latest!};
    }
    // A changed ETag can carry only indicators. The store preserves drafts when the version is unchanged.
    this.latestFrame = undefined;
    this.latest = view;
    const payload: NativeDisplayPayload = {protocol: 'tn5250', view};
    if (this.connectWaiter) {
      this.phase = 'open';
      const waiter = this.connectWaiter;
      this.connectWaiter = undefined;
      waiter.resolve(payload);
      return payload;
    }
    this.events.view(view, origin);
    return payload;
  }

  private hasLivePush(): boolean {
    return this.ws !== undefined || this.eventSource !== undefined;
  }

  private hasOpenWebSocket(): boolean {
    return this.ws !== undefined && this.ws.readyState === WebSocket.OPEN;
  }

  private rejectWsPending(error: unknown): void {
    for (const [id, entry] of this.wsPending) {
      clearTimeout(entry.timer);
      this.wsPending.delete(id);
      entry.reject(error);
    }
  }

  private stopWebSocket(): void {
    const ws = this.ws;
    this.ws = undefined;
    this.rejectWsPending(new NativeRequestError(0, 'CLOSED'));
    if (ws) {
      try { ws.close(1000); } catch { /* ignore */ }
    }
  }

  private sendWsRequest(payload: Record<string, unknown>): Promise<Record<string, unknown>> {
    const ws = this.ws;
    if (!ws || ws.readyState !== WebSocket.OPEN) {
      return Promise.reject(new NativeRequestError(0, 'UNAVAILABLE'));
    }
    const id = ++this.wsSeq;
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        if (this.wsPending.delete(id)) {
          reject(new NativeRequestError(0, 'TIMEOUT'));
        }
      }, 10000);
      this.wsPending.set(id, {resolve, reject, timer});
      try {
        ws.send(JSON.stringify({...payload, id}));
      } catch (error) {
        clearTimeout(timer);
        this.wsPending.delete(id);
        reject(error);
      }
    });
  }

  private startWebSocket(handle: string): void {
    this.stopWebSocket();
    const ws = new WebSocket(this.api.wsUrl(handle));
    this.ws = ws;
    ws.onmessage = (ev: MessageEvent) => {
      if (this.phase === 'closed' || this.ws !== ws) return;
      let msg: unknown;
      try {
        msg = JSON.parse(String(ev.data));
      } catch {
        return;
      }
      if (!msg || typeof msg !== 'object' || Array.isArray(msg)) return;
      const row = msg as Record<string, unknown>;
      if (row.type === 'ping') {
        if (ws.readyState === WebSocket.OPEN) {
          try { ws.send('{"type":"pong"}'); } catch { /* ignore */ }
        }
        return;
      }
      if (row.type === 'input_reply') {
        const id = typeof row.id === 'number' ? row.id : -1;
        const pending = this.wsPending.get(id);
        if (!pending) return;
        clearTimeout(pending.timer);
        this.wsPending.delete(id);
        if (row.ok === true && row.reply && typeof row.reply === 'object' && !Array.isArray(row.reply)) {
          pending.resolve(row.reply as Record<string, unknown>);
        } else {
          const status = typeof row.status === 'number' ? row.status : 503;
          const code = typeof row.code === 'string' ? row.code : 'REQUEST_FAILED';
          pending.reject(new NativeRequestError(status, code));
        }
        return;
      }
      if (row.type === 'snapshot') {
        if (typeof row.etag === 'string' && row.etag.length > 0) this.etag = row.etag;
        try {
          // While an input/macro-step request is in flight, a pushed host snapshot is the
          // response to that submission rather than an unsolicited host overwrite.
          this.consume(row.snapshot, this.mutating ? 'input' : 'host');
          if (this.vtPausedForPoll) {
            this.vtPausedForPoll = false;
            this.flushVtQueue();
          }
        } catch (error) {
          if (error instanceof NativeRequestError && error.code === 'CONNECTION_ENDED') return;
          if (this.ws === ws) {
            this.stopWebSocket();
            if (this.connectWaiter) {
              const waiter = this.connectWaiter;
              this.connectWaiter = undefined;
              waiter.reject(error);
            } else {
              this.events.ended('unavailable');
              void this.close().catch(() => {});
            }
          }
        }
      }
    };
    ws.onclose = () => {
      if (this.ws !== ws) return;
      this.ws = undefined;
      this.rejectWsPending(new NativeRequestError(0, 'UNAVAILABLE'));
      if (this.phase === 'closed') return;
      if (this.connectWaiter) {
        const waiter = this.connectWaiter;
        this.connectWaiter = undefined;
        waiter.reject(new NativeRequestError(0, 'UNAVAILABLE'));
      } else if (this.phase === 'open') {
        // Fall back to SSE / polling to check whether the session is still alive on the server.
        if (this.api.supportsEvents && this.handle) {
          this.startEventStream(this.handle);
        } else {
          this.schedule(0);
        }
      }
    };
  }

  private connectViaWebSocket(handle: string, epoch: number): Promise<NativeDisplayPayload> {
    return new Promise<NativeDisplayPayload>((resolve, reject) => {
      const timeout = setTimeout(() => {
        if (this.connectWaiter) {
          this.connectWaiter = undefined;
          reject(new NativeRequestError(0, 'CONNECT_TIMEOUT'));
        }
      }, 30000);
      const onAbort = () => {
        clearTimeout(timeout);
        if (this.connectWaiter) {
          this.connectWaiter = undefined;
          reject(new NativeRequestError(0, 'CLOSED'));
        }
      };
      this.lifetime.signal.addEventListener('abort', onAbort, {once: true});
      this.connectWaiter = {
        resolve: (payload) => {
          clearTimeout(timeout);
          this.lifetime.signal.removeEventListener('abort', onAbort);
          if (!this.active(epoch)) {
            reject(new NativeRequestError(0, 'CLOSED'));
            return;
          }
          resolve(payload);
        },
        reject: (error) => {
          clearTimeout(timeout);
          this.lifetime.signal.removeEventListener('abort', onAbort);
          reject(error);
        },
      };
      this.startWebSocket(handle);
    });
  }

  private stopEventStream(): void {
    if (this.eventSource) {
      this.eventSource.close();
      this.eventSource = undefined;
    }
  }

  private startEventStream(handle: string): void {
    this.stopEventStream();
    const es = new EventSource(this.api.eventsUrl(handle));
    this.eventSource = es;
    es.addEventListener('snapshot', (ev: Event) => {
      if (this.phase === 'closed' || this.eventSource !== es) return;
      const msg = ev as MessageEvent;
      if (typeof msg.lastEventId === 'string' && msg.lastEventId.length > 0) {
        this.etag = msg.lastEventId;
      }
      try {
        const snapshot: unknown = JSON.parse(String(msg.data));
        this.consume(snapshot, this.mutating ? 'input' : 'host');
        if (this.vtPausedForPoll) {
          this.vtPausedForPoll = false;
          this.flushVtQueue();
        }
      } catch (error) {
        if (error instanceof NativeRequestError && error.code === 'CONNECTION_ENDED') return;
        if (this.eventSource === es) {
          this.stopEventStream();
          if (this.connectWaiter) {
            const waiter = this.connectWaiter;
            this.connectWaiter = undefined;
            waiter.reject(error);
          } else {
            this.events.ended('unavailable');
            void this.close().catch(() => {});
          }
        }
      }
    });
    es.onerror = () => {
      if (this.phase === 'closed' || this.eventSource !== es) return;
      // Only fall back / fail when EventSource gives up (CLOSED); transient CONNECTING auto-reconnects.
      if (es.readyState === EventSource.CLOSED) {
        this.stopEventStream();
        if (this.connectWaiter) {
          const waiter = this.connectWaiter;
          this.connectWaiter = undefined;
          waiter.reject(new NativeRequestError(0, 'UNAVAILABLE'));
        } else if (this.phase === 'open') {
          this.schedule(0);
        }
      }
    };
  }

  private connectViaEvents(handle: string, epoch: number): Promise<NativeDisplayPayload> {
    return new Promise<NativeDisplayPayload>((resolve, reject) => {
      const timeout = setTimeout(() => {
        if (this.connectWaiter) {
          this.connectWaiter = undefined;
          reject(new NativeRequestError(0, 'CONNECT_TIMEOUT'));
        }
      }, 30000);
      const onAbort = () => {
        clearTimeout(timeout);
        if (this.connectWaiter) {
          this.connectWaiter = undefined;
          reject(new NativeRequestError(0, 'CLOSED'));
        }
      };
      this.lifetime.signal.addEventListener('abort', onAbort, {once: true});
      this.connectWaiter = {
        resolve: (payload) => {
          clearTimeout(timeout);
          this.lifetime.signal.removeEventListener('abort', onAbort);
          if (!this.active(epoch)) {
            reject(new NativeRequestError(0, 'CLOSED'));
            return;
          }
          resolve(payload);
        },
        reject: (error) => {
          clearTimeout(timeout);
          this.lifetime.signal.removeEventListener('abort', onAbort);
          reject(error);
        },
      };
      this.startEventStream(handle);
    });
  }

  private schedule(delayMs = 0): void {
    if (this.phase !== 'open' || this.mutating || this.hasLivePush() || this.timer !== undefined) return;
    this.timer = setTimeout(() => { this.timer = undefined; void this.read(); }, delayMs);
  }
  private async read(): Promise<void> {
    if (this.phase !== 'open' || this.mutating || !this.handle) return;
    const epoch = this.epoch, controller = new AbortController();
    this.reading = controller;
    const started = Date.now();
    let gotSnapshot = false;
    try {
      const response = await this.api.poll(
        this.handle,
        this.etag,
        AbortSignal.any([controller.signal, this.lifetime.signal]),
        this.etag ? 15000 : undefined,
      );
      if (!this.active(epoch) || controller.signal.aborted) return;
      this.etag = response.etag;
      gotSnapshot = response.snapshot !== null;
      this.consume(response.snapshot);
    } catch {
      if (!this.active(epoch) || controller.signal.aborted) return;
      this.events.ended('unavailable');
      await this.close().catch(() => {});
    } finally {
      if (this.reading === controller) this.reading = undefined;
      if (this.vtPausedForPoll) {
        this.vtPausedForPoll = false;
        this.flushVtQueue();
      }
      // Immediately start the next long-poll unless a 304 returned instantaneously (e.g. mock/legacy).
      this.schedule(gotSnapshot || Date.now() - started >= 50 ? 0 : 50);
    }
  }
}
