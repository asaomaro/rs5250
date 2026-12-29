/**
 * **サーバー側サービスの一覧**（`20260801-services-pane`）。
 *
 * Rust ネイティブ REST API（`/api/printers`, `/api/watches`）のみで一覧取得・起動・停止を行う。
 */
import { reactive, watch } from "vue";
import type { PrinterRow, ServiceState, WatchKind, WatchRow } from "@ts5250/server";
import { parseSettingsRef } from "../native/settings.js";
import { authStore } from "./auth.js";
import { systemsStore } from "./systems.js";
import { watchesStore } from "./watches.js";

interface NativePrinterItem {
  handle?: string;
  id?: string;
  ref?: string;
  session_ref?: string;
  session?: string;
  label?: string;
  name?: string;
  device?: string;
  state?: string;
  jobs?: unknown[] | number;
  evicted_jobs?: number;
  error?: string;
  failure?: string | null;
  service?: boolean;
  autoStart?: boolean;
  hasOutput?: boolean;
  held?: boolean;
  stale?: boolean;
  receivedTotal?: number;
  buffered?: number;
  warnings?: { at: number; message: string }[];
}

interface NativeWatchItem {
  id: string;
  ref?: string;
  kind: WatchKind;
  label?: string;
  system: string;
  library: string;
  name: string;
  interval_ms: number;
  state: string;
  event_count: number;
  created_at_ms: number;
  error?: string;
  hasWebhook?: boolean;
  undelivered?: number;
}

export interface CreateWatchInput {
  kind: WatchKind;
  system: string;
  library: string;
  name: string;
  label?: string;
  interval_ms?: number;
}

const state = reactive({
  printers: [] as PrinterRow[],
  watches: [] as WatchRow[],
  /** 操作できるか（サーバー設定を編集できる＝認証オフ or admin）。**ボタンの出し分け** */
  editable: false,
  loaded: false,
  error: "",
  /** 操作を送ってから一覧を引き直すまでの間。二重押しを止める */
  busy: ""
});

const watchMeta = new Map<string, NativeWatchItem>();
let timer: ReturnType<typeof setInterval> | undefined;
let servicesEpoch = 0;
let openSeq = 0;

/** 一覧の再取得間隔。 */
const POLL_MS = 4000;

function toServiceState(raw: string | undefined): ServiceState {
  const s = (raw ?? "").toLowerCase();
  if (
    s === "listening" ||
    s === "running" ||
    s === "active" ||
    s === "connected" ||
    s === "ready" ||
    s === "waiting_for_output" ||
    s === "resolving_output"
  ) {
    return "listening";
  }
  if (s === "reconnecting" || s === "connecting" || s === "starting") {
    return "reconnecting";
  }
  if (s === "error" || s === "failed") {
    return "error";
  }
  return "stopped";
}

function normalizePrinter(raw: NativePrinterItem, index: number): PrinterRow {
  const handle = raw.handle ?? raw.id;
  const ref = raw.ref ?? raw.session_ref ?? handle ?? `printer-${index}`;
  const name = raw.label ?? raw.name ?? raw.device ?? ref;
  const error = raw.error ?? (raw.failure ?? undefined);
  const held = raw.held === true || (raw.state ?? "").toLowerCase() === "waiting_for_output";
  const evicted = typeof raw.evicted_jobs === "number" && raw.evicted_jobs > 0 ? raw.evicted_jobs : 0;
  const jobsCount = Array.isArray(raw.jobs)
    ? raw.jobs.length + evicted
    : typeof raw.jobs === "number"
      ? raw.jobs + evicted
      : raw.receivedTotal;
  return {
    ref,
    name,
    state: toServiceState(raw.state),
    service: raw.service ?? true,
    autoStart: raw.autoStart ?? false,
    hasOutput: raw.hasOutput ?? false,
    ...(handle !== undefined ? { id: handle } : {}),
    ...(error !== undefined ? { error } : {}),
    ...(raw.stale ? { stale: true } : {}),
    ...(held ? { held: true } : {}),
    ...(jobsCount !== undefined ? { receivedTotal: jobsCount } : {}),
    ...(raw.buffered !== undefined
      ? { buffered: raw.buffered }
      : Array.isArray(raw.jobs)
        ? { buffered: raw.jobs.length }
        : {}),
    ...(raw.warnings !== undefined ? { warnings: raw.warnings } : {})
  };
}

function normalizeWatch(raw: NativeWatchItem): WatchRow {
  watchMeta.set(raw.id, raw);
  const targetLabel = `${raw.library}/${raw.name}`;
  return {
    ref: raw.ref ?? raw.id,
    id: raw.id,
    name: raw.label?.trim() ? raw.label : targetLabel,
    kind: raw.kind,
    label: targetLabel,
    state: toServiceState(raw.state),
    service: true,
    autoStart: false,
    received: raw.event_count,
    hasWebhook: Boolean(raw.hasWebhook),
    undelivered: typeof raw.undelivered === "number" ? raw.undelivered : 0,
    ...(raw.error !== undefined ? { error: raw.error } : {})
  };
}

async function fetchJson<T>(url: string, init?: RequestInit): Promise<T> {
  const res = await fetch(url, {
    credentials: "same-origin",
    cache: "no-store",
    ...init
  });
  const body = await res.json().catch(() => null);
  if (!res.ok) {
    const msg =
      body && typeof body === "object" && "error" in body && typeof (body as { error?: unknown }).error === "string"
        ? (body as { error: string }).error
        : `HTTP ${res.status}`;
    throw new Error(msg);
  }
  return body as T;
}

export const servicesStore = reactive({
  get printers(): PrinterRow[] {
    return state.printers;
  },
  get watches(): WatchRow[] {
    return state.watches;
  },
  get editable(): boolean {
    return state.editable;
  },
  get loaded(): boolean {
    return state.loaded;
  },
  get error(): string {
    return state.error;
  },
  get busy(): string {
    return state.busy;
  },

  /** 一覧を引き直す。**押した結果はここでしか確かめない** */
  async refresh(): Promise<void> {
    const epoch = servicesEpoch;
    try {
      const [pRaw, wRaw] = await Promise.all([
        fetchJson<NativePrinterItem[] | { printers?: NativePrinterItem[]; editable?: boolean }>("/api/printers"),
        fetchJson<{ watches?: NativeWatchItem[]; editable?: boolean }>("/api/watches")
      ]);
      if (epoch !== servicesEpoch) return;
      const printerItems = Array.isArray(pRaw) ? pRaw : (pRaw?.printers ?? []);
      const watchItems = Array.isArray(wRaw?.watches) ? wRaw.watches : [];

      // 保存済みプリンター設定と稼働中のハンドル一覧を統合し、停止中のプリンターも ref 付きで一覧に出す
      const savedPrinters = systemsStore.sessions.filter((s) => s.sessionType === "printer");
      const matchedRunning = new Set<number>();
      const combinedPrinters: PrinterRow[] = [];

      for (const saved of savedPrinters) {
        const parsed = parseSettingsRef(saved.ref);
        const matchesSaved = (item: NativePrinterItem, idx: number): boolean => {
          if (matchedRunning.has(idx)) return false;
          if (item.ref === saved.ref || item.session_ref === saved.ref) return true;
          if (parsed && item.session === parsed.id) return true;
          if (item.label !== undefined && item.label === saved.name) return true;
          return false;
        };
        const isActive = (item: NativePrinterItem): boolean => {
          const st = toServiceState(item.state);
          return st === "listening" || st === "reconnecting";
        };
        let matchIdx = printerItems.findIndex((item, idx) => matchesSaved(item, idx) && isActive(item));
        if (matchIdx < 0) {
          matchIdx = printerItems.findIndex((item, idx) => matchesSaved(item, idx));
        }
        const hasOutput = saved.hasOutput ?? Boolean(saved.printer?.autoPdfDir || saved.printer?.autoPrint);
        if (matchIdx >= 0) {
          matchedRunning.add(matchIdx);
          const running = normalizePrinter(printerItems[matchIdx]!, matchIdx);
          combinedPrinters.push({
            ...running,
            ref: saved.ref,
            name: saved.name,
            service: saved.service ?? running.service,
            autoStart: saved.autoStart !== false,
            hasOutput: hasOutput || running.hasOutput
          });
        } else {
          combinedPrinters.push({
            ref: saved.ref,
            name: saved.name,
            state: "stopped",
            service: saved.service ?? true,
            autoStart: saved.autoStart !== false,
            hasOutput
          });
        }
      }

      for (let i = 0; i < printerItems.length; i++) {
        if (!matchedRunning.has(i)) {
          combinedPrinters.push(normalizePrinter(printerItems[i]!, i));
        }
      }

      // 保存済み監視設定と稼働中の監視一覧を統合し、未起動の監視も ref 付きで一覧に出す
      const savedWatches = systemsStore.sessions.filter(
        (s) => s.sessionType === "dtaqwatch" || s.sessionType === "msgwatch"
      );
      const matchedRunningWatches = new Set<number>();
      const combinedWatches: WatchRow[] = [];

      for (const saved of savedWatches) {
        const matchIdx = watchItems.findIndex(
          (item, idx) => !matchedRunningWatches.has(idx) && item.ref === saved.ref
        );
        if (matchIdx >= 0) {
          matchedRunningWatches.add(matchIdx);
          const running = normalizeWatch(watchItems[matchIdx]!);
          combinedWatches.push({
            ...running,
            ref: saved.ref,
            name: saved.name,
            autoStart: saved.autoStart !== false,
            hasWebhook: Boolean(saved.webhook?.url) || Boolean(running.hasWebhook)
          });
        } else {
          const queue = saved.sessionType === "msgwatch" ? saved.msgWatch : saved.dtaqWatch;
          const label = queue ? `${queue.library}/${queue.name}` : undefined;
          combinedWatches.push({
            ref: saved.ref,
            name: saved.name,
            kind: saved.sessionType === "msgwatch" ? "msgq" : "dtaq",
            ...(label !== undefined ? { label } : {}),
            state: "stopped",
            service: true,
            autoStart: saved.autoStart !== false,
            hasWebhook: Boolean(saved.webhook?.url),
            undelivered: 0,
            received: 0
          });
        }
      }

      for (let i = 0; i < watchItems.length; i++) {
        if (!matchedRunningWatches.has(i)) {
          combinedWatches.push(normalizeWatch(watchItems[i]!));
        }
      }

      state.printers = combinedPrinters;
      state.watches = combinedWatches;
      state.editable = Boolean(wRaw?.editable ?? (!Array.isArray(pRaw) ? pRaw?.editable : false));
      state.loaded = true;
      state.error = "";
    } catch (e) {
      if (epoch !== servicesEpoch) return;
      state.error = e instanceof Error ? e.message : String(e);
    }
  },

  /** ペインを開いたとき。定期的に引き直す（サーバー側の変化は push で来ないため） */
  async open(): Promise<void> {
    const epoch = servicesEpoch;
    const seq = ++openSeq;
    state.error = "";
    await this.refresh();
    if (epoch !== servicesEpoch || seq !== openSeq) return;
    timer ??= setInterval(() => void this.refresh(), POLL_MS);
  },

  /** ペインを閉じたとき。定期取得を止める */
  close(): void {
    openSeq++;
    if (timer !== undefined) clearInterval(timer);
    timer = undefined;
  },

  /** プリンターを開始する（設定参照があれば `POST /api/printers`）。 */
  async startPrinter(row: PrinterRow): Promise<void> {
    const parsed = parseSettingsRef(row.ref);
    if (!parsed) {
      state.error = "このプリンターはランチャーから開いてください";
      return;
    }
    await this.operate(row.ref, async () => {
      const created = await fetchJson<{ handle?: string }>("/api/printers", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ session: parsed.id, selection: { scope: parsed.scope } })
      });
      if (typeof created?.handle === "string" && created.handle.length > 0) {
        await fetchJson(`/api/printers/${encodeURIComponent(created.handle)}`);
      }
    });
  },

  /** 稼働中のプリンターを停止する（`DELETE /api/printers/{handle}`）。 */
  async stopPrinter(row: PrinterRow): Promise<void> {
    if (row.id === undefined) return;
    const handle = encodeURIComponent(row.id);
    await this.operate(row.ref, async () => {
      await fetchJson(`/api/printers/${handle}`, { method: "DELETE" });
    });
  },

  /** 新規の監視を登録して開始する（`POST /api/watches`）。 */
  async createWatch(input: CreateWatchInput): Promise<void> {
    const key = `${input.kind}:${input.library}/${input.name}`;
    await this.operate(key, async () => {
      await fetchJson("/api/watches", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify(input)
      });
    });
  },

  /** 停止中の監視を再開する（`POST /api/watches/{id}/resume`）、または未起動の保存済み監視を開始する。 */
  async startWatch(row: WatchRow): Promise<void> {
    if (row.id !== undefined) {
      const id = encodeURIComponent(row.id);
      await this.operate(row.ref, async () => {
        await fetchJson(`/api/watches/${id}/resume`, { method: "POST" });
      });
      return;
    }
    await this.operate(row.ref, async () => {
      await watchesStore.start(row.ref);
      if (watchesStore.error) throw new Error(watchesStore.error);
    });
  },

  /** 稼働中の監視を停止する（`POST /api/watches/{id}/stop`）。 */
  async stopWatch(row: WatchRow): Promise<void> {
    if (row.id === undefined) return;
    const id = encodeURIComponent(row.id);
    await this.operate(row.ref, async () => {
      await fetchJson(`/api/watches/${id}/stop`, { method: "POST" });
    });
  },

  async operate(ref: string, action: () => Promise<void>): Promise<void> {
    const epoch = servicesEpoch;
    state.error = "";
    state.busy = ref;
    try {
      await action();
      if (epoch !== servicesEpoch) return;
      await this.refresh();
    } catch (e) {
      if (epoch !== servicesEpoch) return;
      state.error = e instanceof Error ? e.message : String(e);
    } finally {
      if (epoch === servicesEpoch) state.busy = "";
    }
  },

  /** テスト用の初期化 */
  reset(): void {
    servicesEpoch++;
    openSeq++;
    state.printers = [];
    state.watches = [];
    state.editable = false;
    state.loaded = false;
    state.error = "";
    state.busy = "";
    watchMeta.clear();
    if (timer !== undefined) clearInterval(timer);
    timer = undefined;
  }
});

watch(
  () => authStore.identity,
  () => {
    servicesStore.reset();
  },
  { flush: "sync" }
);
