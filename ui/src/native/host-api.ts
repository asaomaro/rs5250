/** Direct client for native Rust `/api/host/*` endpoints. Never falls back to legacy URLs. */
import type { NativeScope } from "./api.js";
import { parseSettingsRef } from "./settings.js";

export type HostCredentialsInput =
  | { user: string; password: string }
  | { user: string; use_stored_credential: true };

export interface HostTargetRef {
  system: string;
  selection: { scope: NativeScope };
}

export interface HostJobEntry {
  name: string;
  user: string;
  number: string;
  status: string | null;
  job_type: string | null;
  subtype: string | null;
}

export interface HostObjectEntry {
  name: string;
  library: string;
  object_type: string;
}

export interface HostUserEntry {
  profile: string;
  kind: string;
  has_members: boolean;
  description: string;
  groups: string[];
}

export interface HostSpoolEntry {
  name: string;
  spool_number: number;
  job_name: string;
  job_user: string;
  job_number: string;
  system_name: string;
  created_date: string;
  created_time: string;
  status: string;
  total_pages: number;
  size_bytes: number;
  output_queue: string;
  output_queue_library: string;
  user_data: string;
  form_type: string;
}

export interface HostListResponse<T> {
  entries: T[];
  completion: string;
  host_total?: number;
  cleanup: string;
}

export interface HostSqlColumn {
  name: string;
  type_code: number;
}

export interface HostSqlQueryResponse {
  columns: HostSqlColumn[];
  rows: unknown[][];
  truncated: boolean;
  update_count: number | null;
}

export interface HostIfsEntry {
  name: string;
  kind: string;
  size_bytes: number;
}

export interface HostIfsListResponse {
  entries: HostIfsEntry[];
  truncated: boolean;
}

export interface HostIfsReadResponse {
  mode: "text" | "bytes";
  text?: string;
  bytes_base64?: string;
  bytes_read: number;
  ccsid?: number;
  eof: boolean;
}

export interface HostSpoolReadResponse {
  bytes_base64: string;
  bytes_read: number;
  eof: boolean;
  cleanup: string;
}

export interface HostCommandMessage {
  code_point: number;
  severity: number | null;
  field_count: number;
  fields_base64: string[];
}

export interface HostCommandResponse {
  return_code: number;
  disposition: string;
  messages: HostCommandMessage[];
}

export interface LogicalPage {
  rows: number;
  cols: number;
  lines: string[];
}

export class HostApiError extends Error {
  constructor(
    public readonly status: number,
    public readonly code: string,
    message: string
  ) {
    super(message);
    this.name = "HostApiError";
  }
}

export class HostApiCancelledError extends Error {
  constructor() {
    super("操作を中断しました");
    this.name = "HostApiCancelledError";
  }
}

export function isHostApiCancelled(error: unknown): boolean {
  return (
    error instanceof HostApiCancelledError ||
    (error instanceof Error && error.name === "AbortError")
  );
}

/** Parse a Vue settings reference (`shared:<id>` / `personal:<id>`) into the Rust host target DTO. */
export function parseHostTarget(systemRef: string): HostTargetRef {
  const parsed = parseSettingsRef(systemRef);
  if (!parsed) {
    throw new HostApiError(0, "INVALID_SYSTEM", "接続先システムの参照が不正です");
  }
  return { system: parsed.id, selection: { scope: parsed.scope } };
}

/** Validate credentials against the Rust `/api/host/*` contract before sending any request. */
export function buildHostCredentials(
  scope: NativeScope,
  entry: { user: string; password: string; useStored: boolean }
): HostCredentialsInput {
  const user = entry.user.trim();
  if (!user) {
    throw new HostApiError(0, "MISSING_CREDENTIALS", "IBM i のユーザー名を入力してください");
  }
  if (entry.useStored) {
    if (scope !== "shared") {
      throw new HostApiError(
        0,
        "STORED_CREDENTIAL_SHARED_ONLY",
        "保存済み資格情報は共有システムでのみ使用できます"
      );
    }
    return { user, use_stored_credential: true };
  }
  if (!entry.password) {
    throw new HostApiError(0, "MISSING_CREDENTIALS", "IBM i のパスワードを入力してください");
  }
  return { user, password: entry.password };
}

function isObject(value: unknown): value is Record<string, unknown> {
  return !!value && typeof value === "object" && !Array.isArray(value);
}

/** Map both Rust `ApiError` and `HostApiError::Host` JSON error envelopes to safe Japanese text. */
export function classifyHostError(status: number, body: unknown): HostApiError {
  let code = "HOST_ERROR";
  let serverMessage: string | undefined;
  if (isObject(body)) {
    if (typeof body.code === "string") {
      code = body.code;
      if (typeof body.error === "string") serverMessage = body.error;
    } else if (isObject(body.error)) {
      if (typeof body.error.code === "string") code = body.error.code;
      if (typeof body.error.message === "string") serverMessage = body.error.message;
    }
  }
  if (status === 401) {
    return new HostApiError(status, code, "再ログインが必要です");
  }
  if (status === 403) {
    return new HostApiError(status, code, "この操作を行う権限がありません");
  }
  if (status === 409 || code === "CONFLICT") {
    return new HostApiError(
      status,
      "CONFLICT",
      "TLS 証明書または保存済み資格情報が未設定のため接続できません（平文への自動切替は行いません）"
    );
  }
  if (status === 422 || code === "HOST_REJECTED") {
    return new HostApiError(status, "HOST_REJECTED", "ホストが認証または要求を拒否しました");
  }
  if (status === 429 || code === "CAPACITY") {
    return new HostApiError(
      status,
      "CAPACITY",
      "ホストサービスへの同時要求上限に達しました。少し待ってから再試行してください"
    );
  }
  if (status === 504 || code === "HOST_TIMEOUT") {
    return new HostApiError(status, "HOST_TIMEOUT", "ホストからの応答がタイムアウトしました");
  }
  if (status === 400) {
    return new HostApiError(status, code, serverMessage || "入力内容が正しくありません");
  }
  return new HostApiError(status, code, serverMessage || "ホストサービスへの操作に失敗しました");
}

// EBCDIC 037 printable subset for safe fallback display of raw SCS spool bytes.
const EBCDIC_037: Record<number, string> = {
  0x40: " ", 0x4a: "¢", 0x4b: ".", 0x4c: "<", 0x4d: "(", 0x4e: "+", 0x4f: "|",
  0x50: "&", 0x5a: "!", 0x5b: "$", 0x5c: "*", 0x5d: ")", 0x5e: ";", 0x5f: "¬",
  0x60: "-", 0x61: "/", 0x6b: ",", 0x6c: "%", 0x6d: "_", 0x6e: ">", 0x6f: "?",
  0x7a: ":", 0x7b: "#", 0x7c: "@", 0x7d: "'", 0x7e: "=", 0x7f: '"',
  0x81: "a", 0x82: "b", 0x83: "c", 0x84: "d", 0x85: "e", 0x86: "f", 0x87: "g", 0x88: "h", 0x89: "i",
  0x91: "j", 0x92: "k", 0x93: "l", 0x94: "m", 0x95: "n", 0x96: "o", 0x97: "p", 0x98: "q", 0x99: "r",
  0xa1: "~", 0xa2: "s", 0xa3: "t", 0xa4: "u", 0xa5: "v", 0xa6: "w", 0xa7: "x", 0xa8: "y", 0xa9: "z",
  0xc1: "A", 0xc2: "B", 0xc3: "C", 0xc4: "D", 0xc5: "E", 0xc6: "F", 0xc7: "G", 0xc8: "H", 0xc9: "I",
  0xd1: "J", 0xd2: "K", 0xd3: "L", 0xd4: "M", 0xd5: "N", 0xd6: "O", 0xd7: "P", 0xd8: "Q", 0xd9: "R",
  0xe2: "S", 0xe3: "T", 0xe4: "U", 0xe5: "V", 0xe6: "W", 0xe7: "X", 0xe8: "Y", 0xe9: "Z",
  0xf0: "0", 0xf1: "1", 0xf2: "2", 0xf3: "3", 0xf4: "4", 0xf5: "5", 0xf6: "6", 0xf7: "7", 0xf8: "8", 0xf9: "9"
};

function decodeBase64Bytes(encoded: string): Uint8Array | null {
  try {
    const binary = atob(encoded);
    const bytes = new Uint8Array(binary.length);
    for (let i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i);
    return bytes;
  } catch {
    return null;
  }
}

/** Decode base64 SCS or UTF-8 spool bytes into `LogicalPage[]` for `ReportText.vue`. */
export function decodeSpoolPages(bytesBase64: string): LogicalPage[] {
  if (!bytesBase64) return [];
  const bytes = decodeBase64Bytes(bytesBase64);
  if (!bytes || bytes.length === 0) return [];

  // Check if the payload is strictly valid printable UTF-8 (no C0/EBCDIC control bytes).
  let isPrintableUtf8 = true;
  for (let i = 0; i < bytes.length; i++) {
    const b = bytes[i]!;
    if (b < 0x20 && b !== 0x09 && b !== 0x0a && b !== 0x0c && b !== 0x0d) {
      isPrintableUtf8 = false;
      break;
    }
  }
  if (isPrintableUtf8) {
    try {
      const text = new TextDecoder("utf-8", { fatal: true }).decode(bytes);
      const rawPages = text.split("\f");
      return rawPages
        .filter((p, idx) => p.length > 0 || idx === 0)
        .map((page) => {
          const lines = page.replace(/\r\n/g, "\n").replace(/\r/g, "\n").split("\n");
          const cols = lines.reduce((m, l) => Math.max(m, l.length), 80);
          return { rows: Math.max(lines.length, 1), cols, lines };
        });
    } catch {
      // Fall through to SCS/EBCDIC decoding.
    }
  }

  const pages: string[][] = [[]];
  let currentLine = "";
  const pushLine = () => {
    pages[pages.length - 1]!.push(currentLine);
    currentLine = "";
  };
  for (let i = 0; i < bytes.length; i++) {
    const b = bytes[i]!;
    if (b === 0x0c) {
      if (currentLine.length > 0 || pages[pages.length - 1]!.length > 0) {
        pushLine();
        pages.push([]);
      }
      continue;
    }
    if (b === 0x15 || b === 0x25) {
      pushLine();
      continue;
    }
    if (b === 0x0d || b === 0x0e || b === 0x0f) continue;
    if (b === 0x2b) {
      if (i + 2 >= bytes.length) break;
      // SCS multi-byte control: 0x2B <class> <length> ...
      const len = bytes[i + 2]!;
      i += Math.max(2, len + 1);
      continue;
    }
    currentLine += EBCDIC_037[b] ?? " ";
  }
  if (currentLine.length > 0 || pages[pages.length - 1]!.length === 0) {
    pushLine();
  }
  return pages
    .filter((lines, idx) => lines.length > 0 || idx === 0)
    .map((lines) => ({
      rows: Math.max(lines.length, 1),
      cols: lines.reduce((m, l) => Math.max(m, l.length), 80),
      lines
    }));
}

export class NativeHostApi {
  constructor(
    private readonly baseUrl = "",
    private readonly fetcher: typeof fetch = fetch
  ) {}

  private async post<T>(path: string, body: Record<string, unknown>, signal?: AbortSignal): Promise<T> {
    if (!path.startsWith("/api/host/")) {
      throw new HostApiError(0, "INVALID_PATH", "不正なホスト API パスです");
    }
    let response: Response;
    const doFetch = this.fetcher;
    try {
      response = await doFetch(`${this.baseUrl}${path}`, {
        method: "POST",
        credentials: "same-origin",
        headers: { "content-type": "application/json" },
        body: JSON.stringify(body),
        ...(signal ? { signal } : {})
      });
    } catch (error) {
      if (signal?.aborted || isHostApiCancelled(error)) {
        throw new HostApiCancelledError();
      }
      throw new HostApiError(0, "NETWORK_ERROR", "サーバーへ接続できませんでした");
    }
    const parsed = await response.json().catch(() => null);
    if (signal?.aborted) {
      throw new HostApiCancelledError();
    }
    if (!response.ok) {
      throw classifyHostError(response.status, parsed);
    }
    if (!isObject(parsed)) {
      throw new HostApiError(response.status, "INVALID_REPLY", "サーバー応答の形式が不正です");
    }
    return parsed as T;
  }

  async listJobs(
    systemRef: string,
    credentials: HostCredentialsInput,
    query: { name?: string; user?: string; number?: string; job_type?: string; max_entries?: number } = {},
    signal?: AbortSignal
  ): Promise<HostListResponse<HostJobEntry>> {
    const target = parseHostTarget(systemRef);
    const body: Record<string, unknown> = { ...target, credentials };
    if (query.name) body.name = query.name;
    if (query.user) body.user = query.user;
    if (query.number) body.number = query.number;
    if (query.job_type) body.job_type = query.job_type;
    if (query.max_entries !== undefined) body.max_entries = query.max_entries;
    return this.post("/api/host/lists/jobs", body, signal);
  }

  async listObjects(
    systemRef: string,
    credentials: HostCredentialsInput,
    query: { library: string; name?: string; object_type?: string; max_entries?: number },
    signal?: AbortSignal
  ): Promise<HostListResponse<HostObjectEntry>> {
    const target = parseHostTarget(systemRef);
    const body: Record<string, unknown> = { ...target, credentials, library: query.library };
    if (query.name) body.name = query.name;
    if (query.object_type) body.object_type = query.object_type;
    if (query.max_entries !== undefined) body.max_entries = query.max_entries;
    return this.post("/api/host/lists/objects", body, signal);
  }

  async listUsers(
    systemRef: string,
    credentials: HostCredentialsInput,
    query: { kind?: "all" | "users" | "groups" | "members"; group?: string; max_entries?: number } = {},
    signal?: AbortSignal
  ): Promise<HostListResponse<HostUserEntry>> {
    const target = parseHostTarget(systemRef);
    const body: Record<string, unknown> = { ...target, credentials };
    if (query.kind) body.kind = query.kind;
    if (query.group) body.group = query.group;
    if (query.max_entries !== undefined) body.max_entries = query.max_entries;
    return this.post("/api/host/lists/users", body, signal);
  }

  async listSpools(
    systemRef: string,
    credentials: HostCredentialsInput,
    query: {
      user?: string;
      output_queue?: string;
      output_queue_library?: string;
      form_type?: string;
      user_data?: string;
      max_entries?: number;
    } = {},
    signal?: AbortSignal
  ): Promise<HostListResponse<HostSpoolEntry>> {
    const target = parseHostTarget(systemRef);
    const body: Record<string, unknown> = { ...target, credentials };
    if (query.user) body.user = query.user;
    if (query.output_queue) body.output_queue = query.output_queue;
    if (query.output_queue_library) body.output_queue_library = query.output_queue_library;
    if (query.form_type) body.form_type = query.form_type;
    if (query.user_data) body.user_data = query.user_data;
    if (query.max_entries !== undefined) body.max_entries = query.max_entries;
    return this.post("/api/host/lists/spools", body, signal);
  }

  async readSpool(
    systemRef: string,
    credentials: HostCredentialsInput,
    targetSpool: {
      spool_name: string;
      spool_number: number;
      job_name: string;
      job_user: string;
      job_number: string;
      system_name: string;
      created_date: string;
      created_time: string;
      max_bytes?: number;
    },
    signal?: AbortSignal
  ): Promise<HostSpoolReadResponse> {
    const target = parseHostTarget(systemRef);
    return this.post("/api/host/spool/read", { ...target, credentials, ...targetSpool }, signal);
  }

  async querySql(
    systemRef: string,
    credentials: HostCredentialsInput,
    query: { sql: string; max_rows?: number; ccsid?: number },
    signal?: AbortSignal
  ): Promise<HostSqlQueryResponse> {
    const target = parseHostTarget(systemRef);
    const body: Record<string, unknown> = { ...target, credentials, sql: query.sql };
    if (query.max_rows !== undefined) body.max_rows = query.max_rows;
    if (query.ccsid !== undefined) body.ccsid = query.ccsid;
    return this.post("/api/host/sql/query", body, signal);
  }

  async listIfs(
    systemRef: string,
    credentials: HostCredentialsInput,
    query: { path: string; max_entries?: number },
    signal?: AbortSignal
  ): Promise<HostIfsListResponse> {
    const target = parseHostTarget(systemRef);
    const body: Record<string, unknown> = { ...target, credentials, path: query.path };
    if (query.max_entries !== undefined) body.max_entries = query.max_entries;
    return this.post("/api/host/ifs/list", body, signal);
  }

  async readIfs(
    systemRef: string,
    credentials: HostCredentialsInput,
    query: { path: string; mode: "text" | "bytes"; max_bytes?: number },
    signal?: AbortSignal
  ): Promise<HostIfsReadResponse> {
    const target = parseHostTarget(systemRef);
    const body: Record<string, unknown> = { ...target, credentials, path: query.path, mode: query.mode };
    if (query.max_bytes !== undefined) body.max_bytes = query.max_bytes;
    return this.post("/api/host/ifs/read", body, signal);
  }

  async runCommand(
    systemRef: string,
    credentials: HostCredentialsInput,
    query: { command: string; message_option?: "none" | "last" | "all" },
    signal?: AbortSignal
  ): Promise<HostCommandResponse> {
    const target = parseHostTarget(systemRef);
    const body: Record<string, unknown> = { ...target, credentials, command: query.command };
    if (query.message_option) body.message_option = query.message_option;
    return this.post("/api/host/command", body, signal);
  }
}

export const nativeHostApi = new NativeHostApi();
