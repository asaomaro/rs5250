/** The Vue stores call current Rust resources directly; this is not an old REST/WS adapter. */
export type NativeRole = 'local' | 'administrator' | 'user';
export type NativeScope = 'personal' | 'shared';
export interface NativeAccess {
  mode: 'local' | 'accounts';
  user: {id?: string; role: NativeRole} | null;
}
export interface NativeSettings {
  version: string;
  configuration: {systems: unknown[]; sessions: unknown[]};
}
export type NativeAction =
  | {type: 'commit_draft'; fields: NativeFieldDraft[]; cursor: number; aid: string}
  | {type: 'text'; text: string}
  | {type: 'key'; key: string}
  | {type: 'aid'; key: string}
  | {type: 'acknowledge'}
  | {type: 'pointer'; row: number; column: number; button: 'left' | 'middle' | 'right'; phase: 'press' | 'click' | 'double_click'; shifted: boolean};

export type NativeDraftValue =
  | {kind: 'character'; character: string}
  | {kind: 'null' | 'dup' | 'field_mark'}
  | {kind: 'retain'; source: number; length: number};
export interface NativeFieldDraft {
  start: number;
  length: number;
  edits: {offset: number; value: NativeDraftValue}[];
  completion?: {offset: number; key: 'exit' | 'plus' | 'minus'};
}

export class NativeRequestError extends Error {
  constructor(public readonly status: number, public readonly code: string) {
    super('Rustサーバーへの操作を完了できませんでした');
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

/** Each operation owns a bounded request; aborts never trigger a second host operation. */
export class NativeApi {
  constructor(private readonly transport: typeof fetch = globalThis.fetch.bind(globalThis)) {}

  private async request(method: string, path: string, body?: unknown, signal?: AbortSignal): Promise<unknown> {
    const timeout = AbortSignal.timeout(8000);
    const response = await this.transport('/api' + path, {
      method, credentials: 'same-origin', cache: 'no-store',
      signal: signal ? AbortSignal.any([signal, timeout]) : timeout,
      ...(body === undefined ? {} : {headers: {'Content-Type': 'application/json'}, body: JSON.stringify(body)}),
    });
    const value: unknown = response.status === 204 ? null : await response.json();
    if (!response.ok) {
      const code = object(value).code;
      // Never expose an arbitrary server message or submitted field contents as a browser error.
      throw new NativeRequestError(response.status, typeof code === 'string' && /^[A-Z_]{1,64}$/.test(code) ? code : 'REQUEST_FAILED');
    }
    return value;
  }

  async access(signal?: AbortSignal): Promise<NativeAccess> {
    const value = object(await this.request('GET', '/access', undefined, signal));
    if (value.mode !== 'local' && value.mode !== 'accounts') throw new NativeRequestError(0, 'INVALID_REPLY');
    const user = value.user === null ? null : object(value.user);
    if ((value.mode === 'local' && (!user || user.role !== 'local' || user.id !== undefined)) ||
        (value.mode === 'accounts' && user && (typeof user.role !== 'string' || !['administrator', 'user'].includes(user.role) || typeof user.id !== 'string' || user.id.length === 0))) {
      throw new NativeRequestError(0, 'INVALID_REPLY');
    }
    return {mode: value.mode, user: user as NativeAccess['user']};
  }

  async signIn(id: string, password: string, signal?: AbortSignal): Promise<void> {
    await this.request('POST', '/access/sessions', {id, password}, signal);
  }
  async signOut(signal?: AbortSignal): Promise<void> {
    await this.request('DELETE', '/access/sessions/current', undefined, signal);
  }
  async settings(scope: NativeScope, signal?: AbortSignal): Promise<NativeSettings> {
    const value = object(await this.request('GET', '/settings?scope=' + scope, undefined, signal));
    const configuration = object(value.configuration);
    if (!Array.isArray(configuration.systems) || !Array.isArray(configuration.sessions)) throw new NativeRequestError(0, 'INVALID_REPLY');
    return {version: string(value.version), configuration: {systems: configuration.systems, sessions: configuration.sessions}};
  }
  async open(session: string, scope: NativeScope, signal?: AbortSignal): Promise<string> {
    const value = object(await this.request('POST', '/terminals', {session, selection: {scope}}, signal));
    return handle(string(value.handle));
  }
  async snapshot(connection: string, signal?: AbortSignal): Promise<JsonObject> {
    return object(await this.request('GET', '/terminals/' + handle(connection), undefined, signal));
  }
  async input(connection: string, version: string, action: NativeAction, signal?: AbortSignal): Promise<JsonObject> {
    return object(await this.request('POST', '/terminals/' + handle(connection) + '/input', {version, action}, signal));
  }
  async close(connection: string, signal?: AbortSignal): Promise<void> {
    await this.request('DELETE', '/terminals/' + handle(connection), undefined, signal);
  }
}
