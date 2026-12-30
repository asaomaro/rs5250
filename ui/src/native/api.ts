/** The Vue stores call current Rust resources directly; this is not an old REST/WS adapter. */
export type NativeRole = 'local' | 'administrator' | 'user';
export type NativeScope = 'personal' | 'shared';
export interface NativeAccess {
  mode: 'local' | 'accounts';
  user: {id?: string; role: NativeRole} | null;
  has_bearer?: boolean;
}
export interface NativeSettings {
  version: string;
  configuration: {systems: NativeSystem[]; sessions: NativeSession[]};
}
export interface NativeSystem {
  id: string;
  label: string;
  endpoint: {host: string; port: number; security: 'plaintext' | 'tls'};
  ccsid?: number | null;
  spool_ccsid?: number | null;
  katakana_variant?: 'katakana' | 'katakana-ex' | null;
  ifs_path?: string | null;
  sql_initial?: string | null;
  color?: number | string | null;
  signon_user?: string | null;
  auto_signon?: boolean;
}
export interface NativePrinterPolicy {
  auto_pdf_directory: string | null;
  auto_print: boolean;
  auto_print_printer?: string | null;
}
export interface NativeSavedWebhook {
  url: string;
  secret_header?: string;
  secret_env?: string;
  timeout_sec?: number;
  max_attempts?: number;
  has_secret?: boolean;
}
export interface CreateWatchRequest {
  kind: 'dtaq' | 'msgq';
  system?: string;
  selection?: {scope: NativeScope};
  ref?: string;
  library: string;
  name: string;
  label?: string;
  interval_ms?: number;
  poll_interval_ms?: number;
  host?: string;
  port?: number;
  tls?: boolean;
  user?: string;
  password?: string;
  encoding?: string;
  ccsid?: number;
  only_inquiry?: boolean;
  include_existing?: boolean;
  session_id?: string;
  webhook_url?: string;
  webhook_secret_header?: string;
  webhook_secret_env?: string;
  webhook_timeout_sec?: number;
  webhook_max_attempts?: number;
}
export type NativeSessionKind = 'display' | 'tn3270' | 'vt' | 'printer' | 'dtaq_watch' | 'msg_watch';
export interface NativeSession {
  id: string;
  label: string;
  system: string;
  kind: NativeSessionKind;
  ccsid: number | null;
  device: string | null;
  display_options?: Record<string, unknown>;
  printer_options?: Record<string, unknown>;
  dtaq_watch?: Record<string, unknown>;
  msg_watch?: Record<string, unknown>;
  webhook?: NativeSavedWebhook;
  device_name_retry?: boolean;
  keep_alive?: boolean;
  keep_alive_options?: Record<string, unknown>;
  idle_timeout?: number | string;
  connection_hold?: number | string;
  watermark?: Record<string, unknown>;
  rescue_action?: string;
  associated_printer_timeout?: number;
  close_associated_printer_with_last_session?: boolean;
  pc_command?: Record<string, unknown>;
  auto_start?: boolean;
}
export type NativeAction =
  | {type: 'commit_draft'; fields: NativeFieldDraft[]; cursor: number; aid: string}
  | {type: 'text'; text: string; alt?: boolean}
  | {type: 'paste'; text: string}
  | {type: 'key'; key: string; modifiers?: {shift: boolean; alt: boolean; control: boolean}}
  | {type: 'mouse'; button: number; row: number; column: number; pressed: boolean; shift?: boolean; alt?: boolean; ctrl?: boolean}
  | {type: 'aid'; key: string}
  | {type: 'cursor'; row: number; column: number}
  | {type: 'resize'; rows: number; columns: number}
  | {type: 'acknowledge'}
  | {type: 'pointer'; row: number; column: number; button: 'left' | 'middle' | 'right'; phase: 'press' | 'click' | 'double_click'; shifted: boolean}
  | {type: 'choose'; field: number; choice: number; operation: 'select' | 'deselect' | 'activate'}
  | {type: 'scroll_choice'; field: number; row: number}
  | {type: 'scrollbar_click'; bar: number; offset: number}
  | {type: 'scrollbar_drag'; bar: number; attached: boolean; from: number; to: number};

export type NativeDraftValue =
  | {kind: 'character'; character: string}
  | {kind: 'null' | 'dup' | 'field_mark' | 'shift_out' | 'shift_in'}
  | {kind: 'retain'; source: number; length: number};
export interface NativeFieldDraft {
  start: number;
  length: number;
  edits: {offset: number; value: NativeDraftValue}[];
  completion?: {offset: number; key: 'exit' | 'plus' | 'minus'};
  either_active?: boolean;
}
export type NativeMacroStepField =
  | {draft: NativeFieldDraft}
  | {secret: {start: number; length: number; macroId: string; step: number; field: number}};
export interface NativeMacroStepCommand {
  version: string;
  aid: string;
  cursor: number;
  fields: NativeMacroStepField[];
}

export type NativePrinterPhase = 'connecting' | 'ready' | 'waiting_for_output' | 'resolving_output' | 'closing' | 'closed' | 'failed';
export interface NativeAutoPdfOutcome {
  status: string;
  filename?: string;
}
export interface NativeAutoPrintOutcome {
  status: string;
}
export interface NativePrinterJob {
  id: number;
  format: 'scs' | 'host_transformed';
  pages: number | null;
  boundary: 'eoj' | 'clear';
  truncated: boolean;
  available: boolean;
  judgment: 'flushed' | 'awaiting' | 'written' | 'cancelled';
  auto_pdf?: NativeAutoPdfOutcome;
  auto_print?: NativeAutoPrintOutcome;
}
export interface NativePrinterReceipt {
  job: number;
  decision: 'written' | 'cancel' | null;
  accepted: boolean;
  delivery: string;
}
export interface NativePrinterSummary {
  handle: string;
  state: NativePrinterPhase;
  failure: string | null;
  jobs: NativePrinterJob[];
  evicted_jobs: number;
  last_decision: NativePrinterReceipt | null;
  abandoned_decision: NativePrinterReceipt | null;
}
export type NativeAssociatedPrinter =
  | {state: 'none' | 'device' | 'connecting'}
  | {state: 'unavailable'; reason?: 'failed' | 'timeout'}
  | {state: 'ready'; handle: string; label: string};

export class NativeRequestError extends Error {
  constructor(public readonly status: number, public readonly code: string, message?: string) {
    super(message && message.length > 0 ? message : 'Rustサーバーへの操作を完了できませんでした');
  }
}

type JsonObject = Record<string, unknown>;
function object(value: unknown): JsonObject {
  if (!value || typeof value !== 'object' || Array.isArray(value)) throw new NativeRequestError(0, 'INVALID_REPLY');
  return value as JsonObject;
}
function string(value: unknown): string {
  if (typeof value !== 'string' || value.length === 0) throw new NativeRequestError(0, 'INVALID_REPLY');
  return value;
}
function handle(value: string): string {
  if (!/^[0-9a-f]{32}$/.test(value)) throw new NativeRequestError(0, 'INVALID_HANDLE');
  return value;
}
function identifier(value: unknown): string {
  const result = string(value);
  if (!/^[A-Za-z0-9_-]{1,64}$/.test(result)) throw new NativeRequestError(0, 'INVALID_REPLY');
  return result;
}
function integer(value: unknown, min: number, max: number): number {
  if (typeof value !== 'number' || !Number.isInteger(value) || value < min || value > max) throw new NativeRequestError(0, 'INVALID_REPLY');
  return value;
}
function system(value: unknown): NativeSystem {
  const row = object(value), endpoint = object(row.endpoint);
  if (endpoint.security !== 'plaintext' && endpoint.security !== 'tls') throw new NativeRequestError(0, 'INVALID_REPLY');
  const out: NativeSystem = {id: identifier(row.id), label: string(row.label), endpoint: {
    host: string(endpoint.host), port: integer(endpoint.port, 1, 65535), security: endpoint.security,
  }};
  if (typeof row.ccsid === 'number' && Number.isInteger(row.ccsid)) out.ccsid = row.ccsid;
  if (typeof row.spool_ccsid === 'number' && Number.isInteger(row.spool_ccsid)) out.spool_ccsid = row.spool_ccsid;
  if (row.katakana_variant === 'katakana' || row.katakana_variant === 'katakana-ex') out.katakana_variant = row.katakana_variant;
  if (typeof row.ifs_path === 'string') out.ifs_path = row.ifs_path;
  if (typeof row.sql_initial === 'string') out.sql_initial = row.sql_initial;
  if ((typeof row.color === 'number' && Number.isInteger(row.color)) || typeof row.color === 'string') out.color = row.color;
  if (typeof row.signon_user === 'string') out.signon_user = row.signon_user;
  if (typeof row.auto_signon === 'boolean') out.auto_signon = row.auto_signon;
  return out;
}
function session(value: unknown): NativeSession {
  const row = object(value);
  if (
    row.kind !== 'display' &&
    row.kind !== 'tn3270' &&
    row.kind !== 'vt' &&
    row.kind !== 'printer' &&
    row.kind !== 'dtaq_watch' &&
    row.kind !== 'msg_watch'
  ) throw new NativeRequestError(0, 'INVALID_REPLY');
  const out: NativeSession = {id: identifier(row.id), label: string(row.label), system: identifier(row.system), kind: row.kind,
    ccsid: row.ccsid === null ? null : integer(row.ccsid, 1, 65535),
    device: row.device === null ? null : string(row.device),
    ...(row.display_options === undefined || row.display_options === null ? {} : {display_options: object(row.display_options)}),
    ...(row.printer_options === undefined || row.printer_options === null ? {} : {printer_options: object(row.printer_options)}),
  };
  if (row.dtaq_watch && typeof row.dtaq_watch === 'object' && !Array.isArray(row.dtaq_watch)) {
    out.dtaq_watch = row.dtaq_watch as Record<string, unknown>;
  }
  if (row.msg_watch && typeof row.msg_watch === 'object' && !Array.isArray(row.msg_watch)) {
    out.msg_watch = row.msg_watch as Record<string, unknown>;
  }
  if (row.webhook && typeof row.webhook === 'object' && !Array.isArray(row.webhook)) {
    const w = row.webhook as JsonObject;
    if (typeof w.url === 'string' && w.url.length > 0) {
      const webhook: NativeSavedWebhook = {url: w.url};
      if (typeof w.secret_header === 'string' && w.secret_header.length > 0) webhook.secret_header = w.secret_header;
      if (typeof w.secret_env === 'string' && w.secret_env.length > 0) webhook.secret_env = w.secret_env;
      if (typeof w.timeout_sec === 'number' && Number.isInteger(w.timeout_sec)) webhook.timeout_sec = w.timeout_sec;
      if (typeof w.max_attempts === 'number' && Number.isInteger(w.max_attempts)) webhook.max_attempts = w.max_attempts;
      if (typeof w.has_secret === 'boolean') webhook.has_secret = w.has_secret;
      out.webhook = webhook;
    }
  }
  if (typeof row.device_name_retry === 'boolean') out.device_name_retry = row.device_name_retry;
  if (typeof row.keep_alive === 'boolean') out.keep_alive = row.keep_alive;
  if (row.keep_alive_options && typeof row.keep_alive_options === 'object' && !Array.isArray(row.keep_alive_options)) {
    out.keep_alive_options = row.keep_alive_options as Record<string, unknown>;
  }
  if (typeof row.idle_timeout === 'string' || (typeof row.idle_timeout === 'number' && Number.isInteger(row.idle_timeout))) {
    out.idle_timeout = row.idle_timeout;
  }
  if (typeof row.connection_hold === 'string' || (typeof row.connection_hold === 'number' && Number.isInteger(row.connection_hold))) {
    out.connection_hold = row.connection_hold;
  }
  if (row.watermark && typeof row.watermark === 'object' && !Array.isArray(row.watermark)) {
    out.watermark = row.watermark as Record<string, unknown>;
  }
  if (typeof row.rescue_action === 'string') out.rescue_action = row.rescue_action;
  if (typeof row.associated_printer_timeout === 'number' && Number.isInteger(row.associated_printer_timeout)) {
    out.associated_printer_timeout = row.associated_printer_timeout;
  }
  if (typeof row.close_associated_printer_with_last_session === 'boolean') {
    out.close_associated_printer_with_last_session = row.close_associated_printer_with_last_session;
  }
  if (row.pc_command && typeof row.pc_command === 'object' && !Array.isArray(row.pc_command)) {
    out.pc_command = row.pc_command as Record<string, unknown>;
  }
  if (typeof row.auto_start === 'boolean') out.auto_start = row.auto_start;
  return out;
}

/** Each operation owns a bounded request; aborts never trigger a second host operation. */
export class NativeApi {
  readonly supportsEvents: boolean;
  readonly supportsWebSocket: boolean;
  constructor(private readonly transport?: typeof fetch) {
    this.supportsEvents = transport === undefined && typeof EventSource === 'function';
    this.supportsWebSocket = transport === undefined && typeof WebSocket === 'function' && typeof location !== 'undefined' && typeof location.host === 'string' && location.host.length > 0;
  }

  eventsUrl(connection: string): string {
    return '/api/terminals/' + handle(connection) + '/events';
  }

  wsUrl(connection: string): string {
    const scheme = typeof location !== 'undefined' && location.protocol === 'https:' ? 'wss:' : 'ws:';
    const host = typeof location !== 'undefined' ? location.host : '';
    return `${scheme}//${host}/api/terminals/${handle(connection)}/ws`;
  }

  private async perform(method: string, path: string, body?: unknown, signal?: AbortSignal, extra?: {headers?: Record<string, string>; keepalive?: boolean; timeoutMs?: number}): Promise<Response> {
    const timeout = AbortSignal.timeout(extra?.timeoutMs ?? 8000);
    const run = this.transport ?? ((input: RequestInfo | URL, init?: RequestInit) => globalThis.fetch(input, init));
    return run('/api' + path, {
      method, credentials: 'same-origin', cache: 'no-store',
      signal: signal ? AbortSignal.any([signal, timeout]) : timeout,
      headers: {...extra?.headers, ...(body === undefined ? {} : {'Content-Type': 'application/json'})},
      ...(body === undefined ? {} : {body: JSON.stringify(body)}),
      ...(extra?.keepalive === undefined ? {} : {keepalive: extra.keepalive}),
    });
  }
  private async decode(response: Response): Promise<unknown> {
    const value: unknown = response.status === 204 ? null : await response.json();
    if (!response.ok) {
      const row = object(value);
      const rawCode = typeof row.code === 'string'
        ? row.code
        : typeof row.error === 'string' && /^[A-Z_]{1,64}$/.test(row.error)
          ? row.error
          : undefined;
      const code = rawCode !== undefined && /^[A-Z_]{1,64}$/.test(rawCode) ? rawCode : 'REQUEST_FAILED';
      const message = rawCode === undefined && typeof row.error === 'string' && row.error.length > 0 && row.error !== code ? row.error : undefined;
      throw new NativeRequestError(response.status, code, message);
    }
    return value;
  }
  private async request(method: string, path: string, body?: unknown, signal?: AbortSignal): Promise<unknown> {
    return this.decode(await this.perform(method, path, body, signal));
  }

  async version(signal?: AbortSignal): Promise<{ name: string; version: string }> {
    const value = object(await this.request('GET', '/version', undefined, signal));
    return { name: string(value.name), version: string(value.version) };
  }

  async access(signal?: AbortSignal): Promise<NativeAccess> {
    const value = object(await this.request('GET', '/access', undefined, signal));
    if (value.mode !== 'local' && value.mode !== 'accounts') throw new NativeRequestError(0, 'INVALID_REPLY');
    const user = value.user === null ? null : object(value.user);
    if ((value.mode === 'local' && (!user || user.role !== 'local' || user.id !== undefined)) ||
        (value.mode === 'accounts' && user && (typeof user.role !== 'string' || !['administrator', 'user'].includes(user.role) || typeof user.id !== 'string' || user.id.length === 0))) {
      throw new NativeRequestError(0, 'INVALID_REPLY');
    }
    return {
      mode: value.mode,
      user: user as NativeAccess['user'],
      ...(typeof value.has_bearer === 'boolean' ? {has_bearer: value.has_bearer} : {})
    };
  }

  async signIn(id: string, password: string, signal?: AbortSignal): Promise<void> {
    await this.request('POST', '/access/sessions', {id, password}, signal);
  }
  async signOut(signal?: AbortSignal): Promise<void> {
    await this.request('DELETE', '/access/sessions/current', undefined, signal);
  }
  async updateMyPassword(password: string, signal?: AbortSignal): Promise<void> {
    await this.request('PUT', '/me/password', {password}, signal);
  }
  async setCredential(id: string, password: string, signal?: AbortSignal): Promise<void> {
    await this.request('PUT', '/settings/credentials/' + identifier(id), {kind: 'password', password}, signal);
  }
  async removeCredential(id: string, signal?: AbortSignal): Promise<void> {
    await this.request('DELETE', '/settings/credentials/' + identifier(id), undefined, signal);
  }
  async putWebhookSecret(sessionId: string, secret: string, signal?: AbortSignal): Promise<void> {
    await this.request('PUT', '/settings/webhook-secret/' + identifier(sessionId), {secret}, signal);
  }
  async deleteWebhookSecret(sessionId: string, signal?: AbortSignal): Promise<void> {
    await this.request('DELETE', '/settings/webhook-secret/' + identifier(sessionId), undefined, signal);
  }
  async setPrinterPolicy(id: string, policy: NativePrinterPolicy, signal?: AbortSignal): Promise<void> {
    await this.request('PUT', '/settings/printer-policy/' + identifier(id), policy, signal);
  }
  async removePrinterPolicy(id: string, signal?: AbortSignal): Promise<void> {
    await this.request('DELETE', '/settings/printer-policy/' + identifier(id), undefined, signal);
  }
  async settings(scope: NativeScope, signal?: AbortSignal): Promise<NativeSettings> {
    const value = object(await this.request('GET', '/settings?scope=' + scope, undefined, signal));
    const configuration = object(value.configuration);
    if (!Array.isArray(configuration.systems) || !Array.isArray(configuration.sessions)) throw new NativeRequestError(0, 'INVALID_REPLY');
    const systems = configuration.systems.map(system), sessions = configuration.sessions.map(session);
    const ids = new Set(systems.map(row => row.id));
    if (ids.size !== systems.length || new Set(sessions.map(row => row.id)).size !== sessions.length || sessions.some(row => !ids.has(row.system))) {
      throw new NativeRequestError(0, 'INVALID_REPLY');
    }
    return {version: string(value.version), configuration: {systems, sessions}};
  }
  /** Replace the exact scope/version shown to the editor. A conflict is returned without retrying a write. */
  async replaceSettings(scope: NativeScope, settings: NativeSettings, signal?: AbortSignal): Promise<string> {
    const value = object(await this.request('PUT', '/settings?scope=' + scope, settings, signal));
    return string(value.version);
  }
  async open(session: string, scope: NativeScope, signal?: AbortSignal): Promise<string> {
    const value = object(await this.request('POST', '/terminals', {session, selection: {scope}}, signal));
    return handle(string(value.handle));
  }
  async snapshot(connection: string, signal?: AbortSignal): Promise<JsonObject> {
    return object(await this.request('GET', '/terminals/' + handle(connection), undefined, signal));
  }
  async poll(connection: string, etag?: string, signal?: AbortSignal, waitMs?: number): Promise<{etag: string | undefined; snapshot: JsonObject | null}> {
    const boundedWait = etag && waitMs && waitMs > 0 ? Math.trunc(waitMs) : 0;
    const query = boundedWait > 0 ? `?wait_ms=${boundedWait}` : '';
    const response = await this.perform('GET', '/terminals/' + handle(connection) + query, undefined, signal, {
      headers: etag ? {'If-None-Match': etag} : {},
      timeoutMs: boundedWait > 0 ? Math.max(8000, boundedWait + 8000) : 8000,
    });
    if (response.status === 304) return {etag, snapshot: null};
    const next = response.headers.get('ETag');
    if (next !== null && next.length > 256) throw new NativeRequestError(0, 'INVALID_REPLY');
    return {etag: next ?? undefined, snapshot: object(await this.decode(response))};
  }
  async input(connection: string, version: string, action: NativeAction, signal?: AbortSignal): Promise<JsonObject> {
    return object(await this.request('POST', '/terminals/' + handle(connection) + '/input', {version, action}, signal));
  }
  async macroStep(connection: string, command: NativeMacroStepCommand, signal?: AbortSignal): Promise<JsonObject> {
    return object(await this.request('POST', '/terminals/' + handle(connection) + '/macro-step', command, signal));
  }
  async close(connection: string, signal?: AbortSignal, keepalive = false): Promise<void> {
    const id = handle(connection);
    if (keepalive && typeof navigator !== 'undefined' && typeof navigator.sendBeacon === 'function') {
      if (navigator.sendBeacon('/api/sessions/' + id + '/close')) return;
    }
    await this.decode(await this.perform('DELETE', '/terminals/' + id, undefined, signal, {keepalive}));
  }
  async releaseTerminalReservation(connection: string, signal?: AbortSignal): Promise<void> {
    await this.request('DELETE', '/terminals/' + encodeURIComponent(handle(connection)) + '/reserve', undefined, signal);
  }
  async associatedPrinter(connection: string, signal?: AbortSignal): Promise<NativeAssociatedPrinter> {
    const value = object(await this.request('GET', '/terminals/' + handle(connection) + '/printer', undefined, signal));
    const state = value.state;
    if (state === 'none' || state === 'device' || state === 'connecting') return {state};
    if (state === 'unavailable') {
      const reason = value.reason;
      if (reason === undefined || reason === null) return {state};
      if (reason === 'failed' || reason === 'timeout') return {state, reason};
      throw new NativeRequestError(0, 'INVALID_REPLY');
    }
    if (state === 'ready') {
      return {state, handle: handle(string(value.handle)), label: string(value.label)};
    }
    throw new NativeRequestError(0, 'INVALID_REPLY');
  }
  async openPrinter(session: string, scope: NativeScope, signal?: AbortSignal): Promise<string> {
    const value = object(await this.request('POST', '/printers', {session, selection: {scope}}, signal));
    return handle(string(value.handle));
  }
  async printerSnapshot(connection: string, signal?: AbortSignal): Promise<NativePrinterSummary> {
    const value = object(await this.request('GET', '/printers/' + handle(connection), undefined, signal));
    const state = value.state;
    if (state !== 'connecting' && state !== 'ready' && state !== 'waiting_for_output' && state !== 'resolving_output' && state !== 'closing' && state !== 'closed' && state !== 'failed') {
      throw new NativeRequestError(0, 'INVALID_REPLY');
    }
    if (!Array.isArray(value.jobs)) throw new NativeRequestError(0, 'INVALID_REPLY');
    const jobs: NativePrinterJob[] = value.jobs.map(entry => {
      const row = object(entry);
      const format = row.format;
      const boundary = row.boundary;
      const judgment = row.judgment;
      if ((format !== 'scs' && format !== 'host_transformed') || (boundary !== 'eoj' && boundary !== 'clear')
          || (judgment !== 'flushed' && judgment !== 'awaiting' && judgment !== 'written' && judgment !== 'cancelled')) {
        throw new NativeRequestError(0, 'INVALID_REPLY');
      }
      if (typeof row.truncated !== 'boolean' || typeof row.available !== 'boolean') throw new NativeRequestError(0, 'INVALID_REPLY');
      let autoPdf: NativeAutoPdfOutcome | undefined;
      if (row.auto_pdf && typeof row.auto_pdf === 'object' && !Array.isArray(row.auto_pdf)) {
        const pdfRow = row.auto_pdf as JsonObject;
        if (typeof pdfRow.status === 'string') {
          autoPdf = {
            status: pdfRow.status,
            ...(typeof pdfRow.filename === 'string' ? {filename: pdfRow.filename} : {}),
          };
        }
      }
      let autoPrint: NativeAutoPrintOutcome | undefined;
      if (row.auto_print && typeof row.auto_print === 'object' && !Array.isArray(row.auto_print)) {
        const printRow = row.auto_print as JsonObject;
        if (typeof printRow.status === 'string') {
          autoPrint = {status: printRow.status};
        }
      }
      return {
        id: integer(row.id, 1, Number.MAX_SAFE_INTEGER),
        format,
        pages: row.pages === null ? null : integer(row.pages, 0, 100000),
        boundary,
        truncated: row.truncated,
        available: row.available,
        judgment,
        ...(autoPdf !== undefined ? {auto_pdf: autoPdf} : {}),
        ...(autoPrint !== undefined ? {auto_print: autoPrint} : {}),
      };
    });
    const parseReceipt = (raw: unknown): NativePrinterReceipt | null => {
      if (raw === null || raw === undefined) return null;
      const r = object(raw);
      const decision = r.decision === null ? null : r.decision === 'written' || r.decision === 'cancel' ? r.decision : undefined;
      if (decision === undefined || typeof r.accepted !== 'boolean' || typeof r.delivery !== 'string') throw new NativeRequestError(0, 'INVALID_REPLY');
      return {job: integer(r.job, 1, Number.MAX_SAFE_INTEGER), decision, accepted: r.accepted, delivery: r.delivery};
    };
    return {
      handle: handle(string(value.handle)),
      state,
      failure: value.failure === null || value.failure === undefined ? null : string(value.failure),
      jobs,
      evicted_jobs: integer(value.evicted_jobs, 0, Number.MAX_SAFE_INTEGER),
      last_decision: parseReceipt(value.last_decision),
      abandoned_decision: parseReceipt(value.abandoned_decision),
    };
  }
  async printerDecision(connection: string, job: number, decision: 'written' | 'cancel', signal?: AbortSignal): Promise<NativePrinterReceipt> {
    const id = integer(job, 1, Number.MAX_SAFE_INTEGER);
    const r = object(await this.request('POST', '/printers/' + handle(connection) + '/jobs/' + id + '/decision', {decision}, signal));
    const d = r.decision === null ? null : r.decision === 'written' || r.decision === 'cancel' ? r.decision : undefined;
    if (d === undefined || typeof r.accepted !== 'boolean' || typeof r.delivery !== 'string') throw new NativeRequestError(0, 'INVALID_REPLY');
    return {job: integer(r.job, 1, Number.MAX_SAFE_INTEGER), decision: d, accepted: r.accepted, delivery: r.delivery};
  }
  async closePrinter(connection: string, signal?: AbortSignal, keepalive = false): Promise<void> {
    await this.decode(await this.perform('DELETE', '/printers/' + handle(connection), undefined, signal, {keepalive}));
  }
}
