/**
 * データ待ち行列・メッセージ待ち行列の**常駐監視**の状態。
 *
 * Rust ネイティブ REST API（`/api/watches`, `/api/watches/{id}/events`,
 * `POST /api/watches/{id}/{stop,resume}`, `DELETE /api/watches/{id}`）のポーリングで
 * サーバー側の監視レジストリと同期する。
 */
import { reactive, watch } from "vue";
import type { ServiceState, WatchEntryView, WatchKind, WatchView } from "@ts5250/server";
import { authStore } from "./auth.js";
import { hostCredentialsStore } from "./hostCredentials.js";
import { systemsStore } from "./systems.js";
import type { CreateWatchRequest } from "../native/api.js";
import { parseSettingsRef } from "../native/settings.js";

/** 履歴の保持件数（画面側）。サーバー側の上限（200）と同じにして食い違いを作らない */
const HISTORY_LIMIT = 200;
const POLL_MS = 3000;

interface NativeWatchRow {
  id: string;
  kind: WatchKind;
  ref?: string;
  label?: string;
  system: string;
  library: string;
  name: string;
  interval_ms?: number;
  state: string;
  event_count?: number;
  received?: number;
  created_at_ms?: number;
  startedAt?: string;
  error?: string;
  stale?: boolean;
  undelivered?: number;
  hasWebhook?: boolean;
}

interface NativeWatchEvent {
  seq?: number;
  at?: number;
  timestamp_ms?: number;
  text?: string;
  summary?: string;
  bytes?: number;
  sender?: string;
  message?: WatchEntryView["message"];
}

const state = reactive({
  /** サーバーが持っている監視の一覧 */
  watches: [] as WatchView[],
  /** 監視ごとの履歴（`watchId` → 到着順） */
  histories: new Map<string, WatchEntryView[]>(),
  /** 監視ごとの未読（タブを開いたら 0 に戻す） */
  unread: new Map<string, number>(),
  /** 直近のエラー（開始に失敗した等）。画面に出す */
  error: "",
  connected: false
});

let pollTimer: ReturnType<typeof setInterval> | undefined;
let polling = false;
let watchesEpoch = 0;
const lastReceived = new Map<string, number>();

function toWatchState(raw: string | undefined): ServiceState {
  const s = (raw ?? "").toLowerCase();
  if (s === "listening" || s === "running" || s === "active") return "listening";
  if (s === "reconnecting" || s === "connecting" || s === "starting") return "reconnecting";
  if (s === "error" || s === "failed") return "error";
  return "stopped";
}

function normalizeWatch(raw: NativeWatchRow): WatchView {
  const label = raw.label?.trim() ? raw.label : `${raw.library}/${raw.name}`;
  const received = raw.event_count ?? raw.received ?? 0;
  const startedAt =
    raw.startedAt ??
    (raw.created_at_ms !== undefined ? new Date(raw.created_at_ms).toISOString() : "");
  return {
    id: raw.id,
    kind: raw.kind,
    ref: raw.ref ?? raw.id,
    label,
    state: toWatchState(raw.state),
    received,
    startedAt,
    ...(raw.error !== undefined ? { error: raw.error } : {}),
    ...(raw.stale ? { stale: true } : {}),
    ...(raw.undelivered !== undefined ? { undelivered: raw.undelivered } : {}),
    ...(raw.hasWebhook !== undefined ? { hasWebhook: raw.hasWebhook } : {})
  };
}

function normalizeEvent(raw: NativeWatchEvent, index: number): WatchEntryView {
  const text = raw.text ?? raw.summary ?? "";
  return {
    seq: raw.seq ?? index + 1,
    at: raw.at ?? raw.timestamp_ms ?? 0,
    text,
    bytes: raw.bytes ?? text.length,
    ...(raw.sender !== undefined ? { sender: raw.sender } : {}),
    ...(raw.message !== undefined ? { message: raw.message } : {})
  };
}

async function fetchJson<T>(url: string, init?: RequestInit): Promise<T> {
  const res = await fetch(url, {
    credentials: "same-origin",
    cache: "no-store",
    ...init
  });
  const body = res.status === 204 ? null : await res.json().catch(() => null);
  if (!res.ok) {
    const msg =
      body && typeof body === "object" && "error" in body && typeof (body as { error?: unknown }).error === "string"
        ? (body as { error: string }).error
        : `HTTP ${res.status}`;
    throw new Error(msg);
  }
  return body as T;
}

async function fetchEvents(id: string): Promise<void> {
  const epoch = watchesEpoch;
  const encoded = encodeURIComponent(id);
  let events: NativeWatchEvent[] = [];
  try {
    const res = await fetch(`/api/watches/${encoded}/events`, {
      credentials: "same-origin",
      cache: "no-store"
    });
    if (epoch !== watchesEpoch) return;
    if (res.status === 404) {
      // Fallback to GET /api/watches/{id} returning { watch, events }
      const detail = await fetchJson<{ events?: NativeWatchEvent[] }>(`/api/watches/${encoded}`);
      if (epoch !== watchesEpoch) return;
      events = Array.isArray(detail?.events) ? detail.events : [];
    } else if (res.ok) {
      const body = (await res.json().catch(() => null)) as NativeWatchEvent[] | { events?: NativeWatchEvent[] } | null;
      if (epoch !== watchesEpoch) return;
      events = Array.isArray(body) ? body : (body?.events ?? []);
    } else {
      return;
    }
  } catch {
    return;
  }
  if (epoch !== watchesEpoch) return;
  const normalized = events.slice(-HISTORY_LIMIT).map(normalizeEvent);
  state.histories.set(id, normalized);
}

async function refresh(): Promise<void> {
  if (polling) return;
  const epoch = watchesEpoch;
  polling = true;
  try {
    const data = await fetchJson<{ watches?: NativeWatchRow[] } | NativeWatchRow[]>("/api/watches");
    if (epoch !== watchesEpoch) return;
    const rows = Array.isArray(data) ? data : (data?.watches ?? []);
    const next = rows.map(normalizeWatch);
    const ids = new Set(next.map((w) => w.id));

    // 消えた監視の履歴・未読は捨てる
    const tracked = new Set([
      ...state.histories.keys(),
      ...state.unread.keys(),
      ...lastReceived.keys(),
    ]);
    for (const id of tracked) {
      if (!ids.has(id)) {
        state.histories.delete(id);
        state.unread.delete(id);
        lastReceived.delete(id);
      }
    }

    const toFetchEvents: string[] = [];
    for (const w of next) {
      const prev = lastReceived.get(w.id);
      if (prev !== undefined && w.received > prev) {
        state.unread.set(w.id, (state.unread.get(w.id) ?? 0) + (w.received - prev));
        if (state.histories.has(w.id)) toFetchEvents.push(w.id);
      }
      lastReceived.set(w.id, w.received);
    }

    state.watches = next;
    state.connected = true;
    state.error = "";

    if (toFetchEvents.length > 0) {
      await Promise.all(toFetchEvents.map((id) => fetchEvents(id)));
      if (epoch !== watchesEpoch) return;
    }
  } catch (e) {
    if (epoch !== watchesEpoch) return;
    state.error = e instanceof Error ? e.message : String(e);
  } finally {
    if (epoch === watchesEpoch) polling = false;
  }
}

export const watchesStore = reactive({
  get watches(): WatchView[] {
    return state.watches;
  },
  get error(): string {
    return state.error;
  },
  get connected(): boolean {
    return state.connected;
  },

  /** その監視の履歴（新しいものが後ろ） */
  historyOf(id: string | undefined): WatchEntryView[] {
    return id === undefined ? [] : (state.histories.get(id) ?? []);
  },

  /** 履歴をまだ持っていなければ取り寄せる */
  ensureHistory(id: string | undefined): void {
    if (id !== undefined && !state.histories.has(id)) {
      void fetchEvents(id);
    }
  },

  /** その監視の未読件数（一覧の行に出す） */
  unreadOf(id: string): number {
    return state.unread.get(id) ?? 0;
  },

  /** 全監視の未読合計 */
  get totalUnread(): number {
    let n = 0;
    for (const v of state.unread.values()) n += v;
    return n;
  },

  /** REST ポーリングを開始して一覧を同期する（冪等） */
  async connect(): Promise<void> {
    const epoch = watchesEpoch;
    await refresh();
    if (epoch !== watchesEpoch) return;
    pollTimer ??= setInterval(() => void refresh(), POLL_MS);
  },

  /** ポーリングタイマーを停止して切断状態にする */
  disconnect(): void {
    watchesEpoch++;
    polling = false;
    if (pollTimer !== undefined) {
      clearInterval(pollTimer);
      pollTimer = undefined;
    }
    state.connected = false;
  },

  /** セッション設定参照から監視を始める（`POST /api/watches`） */
  async start(ref: string): Promise<void> {
    const epoch = watchesEpoch;
    state.error = "";
    try {
      if (!state.connected) {
        await refresh();
        if (epoch !== watchesEpoch) return;
      }
      const existing = state.watches.find((w) => w.ref === ref);
      if (existing) {
        if (existing.state === "stopped" || existing.state === "error") {
          await this.resume(existing.id);
          if (epoch !== watchesEpoch) return;
        }
        return;
      }
      const saved = systemsStore.sessions.find((s) => s.ref === ref);
      const parsedSys = saved ? parseSettingsRef(saved.system) : undefined;
      const parsedSession = saved ? parseSettingsRef(saved.ref) : undefined;
      const sys = saved ? systemsStore.systems.find((x) => x.ref === saved.system) : undefined;
      const creds = saved && hostCredentialsStore.isReady(saved.system)
        ? hostCredentialsStore.forSystem(saved.system)
        : undefined;
      const credUser = creds?.user.trim() || undefined;
      const credPassword = creds && !creds.useStored && creds.password.length > 0 ? creds.password : undefined;
      const webhookOptions: Partial<CreateWatchRequest> = saved?.webhook?.url
        ? {
            webhook_url: saved.webhook.url,
            ...(saved.webhook.secretHeader ? { webhook_secret_header: saved.webhook.secretHeader } : {}),
            ...(saved.webhook.secretEnv ? { webhook_secret_env: saved.webhook.secretEnv } : {}),
            ...(saved.webhook.timeoutMs !== undefined
              ? { webhook_timeout_sec: Math.max(1, Math.round(saved.webhook.timeoutMs / 1000)) }
              : {}),
            ...(saved.webhook.maxAttempts !== undefined
              ? { webhook_max_attempts: saved.webhook.maxAttempts }
              : {})
          }
        : {};
      let payload: CreateWatchRequest;
      if (saved?.dtaqWatch && parsedSys) {
        const encoding = saved.dtaqWatch.encoding ?? "utf8";
        const ccsid = encoding === "ebcdic" ? (saved.ccsid ?? sys?.ccsid) : undefined;
        payload = {
          kind: "dtaq",
          system: parsedSys.id,
          selection: { scope: parsedSys.scope },
          library: saved.dtaqWatch.library,
          name: saved.dtaqWatch.name,
          label: saved.name,
          ref,
          ...(parsedSession ? { session_id: parsedSession.id } : {}),
          ...(credUser !== undefined ? { user: credUser } : {}),
          ...(credPassword !== undefined ? { password: credPassword } : {}),
          encoding,
          ...(ccsid !== undefined ? { ccsid } : {}),
          ...webhookOptions
        };
      } else if (saved?.msgWatch && parsedSys) {
        payload = {
          kind: "msgq",
          system: parsedSys.id,
          selection: { scope: parsedSys.scope },
          library: saved.msgWatch.library,
          name: saved.msgWatch.name,
          label: saved.name,
          ref,
          ...(parsedSession ? { session_id: parsedSession.id } : {}),
          ...(credUser !== undefined ? { user: credUser } : {}),
          ...(credPassword !== undefined ? { password: credPassword } : {}),
          ...(saved.msgWatch.onlyInquiry !== undefined ? { only_inquiry: saved.msgWatch.onlyInquiry } : {}),
          ...(saved.msgWatch.includeExisting !== undefined ? { include_existing: saved.msgWatch.includeExisting } : {}),
          ...webhookOptions
        };
      } else {
        state.error = "監視の定義情報が見つかりません";
        return;
      }
      await fetchJson("/api/watches", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify(payload)
      });
      if (epoch !== watchesEpoch) return;
      await this.connect();
    } catch (e) {
      if (epoch !== watchesEpoch) return;
      state.error = e instanceof Error ? e.message : String(e);
    }
  },

  /** 稼働中の監視を停止する（`POST /api/watches/{id}/stop`） */
  async stop(id: string): Promise<void> {
    const epoch = watchesEpoch;
    state.error = "";
    try {
      await fetchJson(`/api/watches/${encodeURIComponent(id)}/stop`, { method: "POST" });
      if (epoch !== watchesEpoch) return;
      await refresh();
    } catch (e) {
      if (epoch !== watchesEpoch) return;
      state.error = e instanceof Error ? e.message : String(e);
    }
  },

  /** 停止中の監視を再開する（`POST /api/watches/{id}/resume`） */
  async resume(id: string): Promise<void> {
    const epoch = watchesEpoch;
    state.error = "";
    try {
      await fetchJson(`/api/watches/${encodeURIComponent(id)}/resume`, { method: "POST" });
      if (epoch !== watchesEpoch) return;
      await refresh();
    } catch (e) {
      if (epoch !== watchesEpoch) return;
      state.error = e instanceof Error ? e.message : String(e);
    }
  },

  /** 監視を削除する（`DELETE /api/watches/{id}`） */
  async remove(id: string): Promise<void> {
    const epoch = watchesEpoch;
    state.error = "";
    try {
      await fetchJson(`/api/watches/${encodeURIComponent(id)}`, { method: "DELETE" });
      if (epoch !== watchesEpoch) return;
      await refresh();
    } catch (e) {
      if (epoch !== watchesEpoch) return;
      state.error = e instanceof Error ? e.message : String(e);
    }
  },

  /** 未読を消す（履歴そのものは消さない） */
  markRead(ids?: readonly string[]): void {
    if (ids === undefined) state.unread.clear();
    else for (const id of ids) state.unread.delete(id);
  },

  /** テスト用の初期化 */
  reset(): void {
    this.disconnect();
    watchesEpoch++;
    polling = false;
    state.watches = [];
    state.histories.clear();
    state.unread.clear();
    lastReceived.clear();
    state.error = "";
  }
});

watch(
  () => authStore.identity,
  () => {
    watchesStore.reset();
  },
  { flush: "sync" }
);
