/** One Vue printer tab owns one native /api/printers handle, with explicit EOJ decisions and no auto-retry. */
import {NativeApi, NativeRequestError, type NativePrinterReceipt, type NativePrinterSummary, type NativeScope} from './api.js';

export interface NativePrinterEvents {
  summary(summary: NativePrinterSummary): void;
  ended(reason: 'closed' | 'failed' | 'unavailable'): void;
}

function isLivePhase(state: NativePrinterSummary['state']): boolean {
  return state === 'ready' || state === 'waiting_for_output' || state === 'resolving_output';
}

export class NativePrinterClient {
  readonly kind = 'native-printer' as const;
  private readonly lifetime = new AbortController();
  private reading: AbortController | undefined;
  private timer: ReturnType<typeof setTimeout> | undefined;
  private handle: string | undefined;
  private owned = true;
  private epoch = 0;
  private phase: 'new' | 'connecting' | 'open' | 'closed' = 'new';
  private deciding = false;

  constructor(private readonly events: NativePrinterEvents, private readonly api = new NativeApi()) {}

  get connection(): string | undefined { return this.handle; }

  previewUrl(jobId: number): string | undefined {
    return this.handle ? `/api/printers/${this.handle}/jobs/${jobId}/preview` : undefined;
  }

  fileUrl(jobId: number): string | undefined {
    return this.handle ? `/api/printers/${this.handle}/jobs/${jobId}/file` : undefined;
  }

  pdfUrl(jobId: number): string | undefined {
    return this.handle ? `/api/printers/${this.handle}/jobs/${jobId}/pdf` : undefined;
  }

  async connect(session: string, scope: NativeScope): Promise<NativePrinterSummary> {
    if (this.phase !== 'new') throw new NativeRequestError(0, 'INVALID_STATE');
    this.phase = 'connecting';
    const epoch = this.epoch;
    try {
      const handle = await this.api.openPrinter(session, scope, this.lifetime.signal);
      if (!this.active(epoch)) {
        await this.api.closePrinter(handle);
        throw new NativeRequestError(0, 'CLOSED');
      }
      this.handle = handle;
      const deadline = Date.now() + 30000;
      while (this.active(epoch)) {
        const summary = await this.api.printerSnapshot(handle, this.lifetime.signal);
        if (!this.active(epoch)) break;
        if (isLivePhase(summary.state)) {
          this.phase = 'open';
          this.events.summary(summary);
          this.schedule();
          return summary;
        }
        if (summary.state === 'closing' || summary.state === 'closed' || summary.state === 'failed') {
          this.events.ended(summary.state === 'failed' ? 'failed' : 'closed');
          throw new NativeRequestError(0, 'CONNECTION_ENDED');
        }
        if (Date.now() >= deadline) throw new NativeRequestError(0, 'CONNECT_TIMEOUT');
        await this.pause(100);
      }
      throw new NativeRequestError(0, 'CLOSED');
    } catch (error) {
      await this.close().catch(() => {});
      throw error;
    }
  }

  /** Attach to a display-owned associated printer handle without taking DELETE ownership. */
  async attach(existingHandle: string): Promise<NativePrinterSummary> {
    if (this.phase !== 'new') throw new NativeRequestError(0, 'INVALID_STATE');
    this.owned = false;
    this.phase = 'connecting';
    this.handle = existingHandle;
    const epoch = this.epoch;
    try {
      const summary = await this.api.printerSnapshot(existingHandle, this.lifetime.signal);
      if (!this.active(epoch)) throw new NativeRequestError(0, 'CLOSED');
      if (summary.state === 'closing' || summary.state === 'closed' || summary.state === 'failed') {
        this.events.ended(summary.state === 'failed' ? 'failed' : 'closed');
        throw new NativeRequestError(0, 'CONNECTION_ENDED');
      }
      this.phase = 'open';
      this.events.summary(summary);
      this.schedule();
      return summary;
    } catch (error) {
      await this.close().catch(() => {});
      throw error;
    }
  }

  /** Submit one explicit EOJ decision. 409 conflict does not retry or close the live printer. */
  async decide(job: number, decision: 'written' | 'cancel'): Promise<NativePrinterReceipt | 'conflict'> {
    if (this.phase !== 'open' || !this.handle || this.deciding) throw new NativeRequestError(0, 'INVALID_STATE');
    this.deciding = true;
    this.cancelRead();
    const epoch = ++this.epoch;
    try {
      const receipt = await this.api.printerDecision(this.handle, job, decision, this.lifetime.signal);
      if (!this.active(epoch)) throw new NativeRequestError(0, 'CLOSED');
      const summary = await this.api.printerSnapshot(this.handle, this.lifetime.signal).catch(() => undefined);
      if (summary && this.active(epoch)) this.consume(summary);
      return receipt;
    } catch (error) {
      if (error instanceof NativeRequestError && error.status === 409) {
        return 'conflict';
      }
      if (this.active(epoch)) this.events.ended('unavailable');
      await this.close().catch(() => {});
      throw error;
    } finally {
      this.deciding = false;
      this.schedule();
    }
  }

  async close(keepalive = false): Promise<void> {
    if (this.phase === 'closed') return;
    this.phase = 'closed';
    this.epoch++;
    this.cancelRead();
    this.lifetime.abort();
    const handle = this.handle;
    this.handle = undefined;
    if (handle && this.owned) await this.api.closePrinter(handle, undefined, keepalive);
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
  private consume(summary: NativePrinterSummary): void {
    if (summary.state === 'closing' || summary.state === 'closed' || summary.state === 'failed') {
      void this.close().catch(() => {});
      this.events.ended(summary.state === 'failed' ? 'failed' : 'closed');
      return;
    }
    if (isLivePhase(summary.state)) this.events.summary(summary);
  }
  private schedule(): void {
    if (this.phase !== 'open' || this.deciding || this.timer !== undefined) return;
    this.timer = setTimeout(() => { this.timer = undefined; void this.read(); }, 250);
  }
  private async read(): Promise<void> {
    if (this.phase !== 'open' || this.deciding || !this.handle) return;
    const epoch = this.epoch, controller = new AbortController();
    this.reading = controller;
    try {
      const summary = await this.api.printerSnapshot(this.handle, AbortSignal.any([controller.signal, this.lifetime.signal]));
      if (!this.active(epoch) || controller.signal.aborted) return;
      this.consume(summary);
    } catch {
      if (!this.active(epoch) || controller.signal.aborted) return;
      this.events.ended('unavailable');
      await this.close().catch(() => {});
    } finally {
      if (this.reading === controller) this.reading = undefined;
      this.schedule();
    }
  }
}
