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
  next_offset?: number;
  update_count: number | null;
  statement_kind?: string;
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

export interface HostMutationOutcomeResponse {
  outcome: string;
}

export interface HostDtaqAttributesResponse {
  max_entry_length: number;
  keyed: boolean;
  key_length: number;
  sender_id: boolean;
  force_storage: boolean;
  sequence: "fifo" | "lifo" | "keyed" | string;
  description_base64: string;
  description?: string;
}

export interface HostDtaqSendRequest {
  library: string;
  name: string;
  data_base64?: string;
  text?: string;
  text_ccsid?: number;
  key_base64?: string;
  key_text?: string;
  ccsid?: number;
}

export interface HostDtaqReceiveRequest {
  library: string;
  name: string;
  peek?: boolean;
  wait_seconds?: number;
  key_order?: "eq" | "ne" | "lt" | "le" | "gt" | "ge";
  key_base64?: string;
  key_text?: string;
  ccsid?: number;
  decode_ccsid?: number;
}

export interface HostDtaqClearRequest {
  library: string;
  name: string;
  key_base64?: string;
  key_text?: string;
  ccsid?: number;
}

export interface HostDtaqReceiveResponse {
  status: string;
  data_base64?: string;
  text?: string;
  key_base64?: string;
  sender_id_base64?: string;
  sender_id?: string;
}

export interface HostIfsLimitsResponse {
  max_read_bytes: number;
  max_write_bytes: number;
  default_write_bytes: number;
  max_request_body_bytes: number;
  zip_max_bytes: number;
  zip_max_files: number;
  zip_max_directories: number;
  delete_max_entries: number;
  delete_max_directories: number;
}

export interface HostIfsWriteResponse {
  open: string;
  status: string;
  acknowledged_bytes: number;
  unwritten_in_last_request?: number;
}

export interface HostSpoolTarget {
  spool_name: string;
  spool_number: number;
  job_name: string;
  job_user: string;
  job_number: string;
  system_name: string;
  created_date: string;
  created_time: string;
  max_bytes?: number;
  ccsid?: number;
  page_size?: string;
  font_size?: number;
}

export interface HostSpoolMessageResponse {
  has_message: boolean;
  message_id?: string;
  text?: string;
  default_reply?: string;
  message_type?: number;
  severity?: number;
}

export interface HostSpoolAttributesResponse {
  format?: string;
  available_bytes?: number;
  job_ccsid?: number;
}

export interface HostSpoolHtmlResponse {
  html: string;
  pages: number;
  truncated_tail: boolean;
  bytes_read: number;
  eof: boolean;
}

export interface HostSpoolPdfResponse {
  pdf_base64: string;
  pages: number;
  truncated_tail: boolean;
  bytes_read: number;
  eof: boolean;
}

export type HostActionKind =
  | "hold_job"
  | "release_job"
  | "end_job"
  | "hold_spool"
  | "release_spool"
  | "delete_spool"
  | "delete_object";

export interface HostActionResponse {
  command: string;
  return_code: number;
  disposition: string;
  messages: HostCommandMessage[];
}

export type HostProgramParamSpec =
  | { usage: "input"; data_base64?: string; text?: string; ccsid?: number; length?: number }
  | { usage: "output"; length: number; decode_ccsid?: number }
  | {
      usage: "input_output";
      data_base64?: string;
      text?: string;
      ccsid?: number;
      output_length?: number;
      decode_ccsid?: number;
    }
  | { usage: "null" };

export interface HostProgramOutputView {
  index: number;
  data_base64: string;
  length: number;
  text?: string;
}

export interface HostProgramCallResponse {
  return_code: number;
  disposition: string;
  outputs: HostProgramOutputView[];
  messages: HostCommandMessage[];
}

export type HostServiceParamSpec =
  | {
      pass_by?: "reference" | "value" | "value32";
      value?: number;
      usage?: "input" | "output" | "input_output" | "null";
      data_base64?: string;
      text?: string;
      ccsid?: number;
      length?: number;
      output_length?: number;
      decode_ccsid?: number;
    };

export interface HostServiceProgramCallResponse {
  return_code: number;
  disposition: string;
  api_rejected?: boolean;
  api_bytes_provided?: number;
  api_bytes_available?: number;
  return_value?: number;
  errno?: number;
  outputs: HostProgramOutputView[];
  messages: HostCommandMessage[];
}

export interface HostPcmlFieldView {
  name: string;
  kind: string;
  data_type?: string;
  usage?: string;
  length?: number;
  length_ref?: string;
  precision?: number;
  count?: number;
  count_ref?: string;
  init?: string;
  ccsid?: number;
  ccsid_ref?: string;
  passby?: string;
  outputsize?: number;
  outputsize_ref?: string;
  offset?: number;
  offset_ref?: string;
  offsetfrom?: number;
  offsetfrom_ref?: string;
  path?: string;
  children?: HostPcmlFieldView[];
}

export interface HostPcmlProgramView {
  name: string;
  target_name: string;
  library?: string;
  entrypoint?: string;
  fields: HostPcmlFieldView[];
}

export interface HostPcmlParseResponse {
  programs: HostPcmlProgramView[];
}

export interface HostPcmlCallResponse {
  return_code: number;
  disposition: string;
  outputs: Record<string, unknown>;
  messages: HostCommandMessage[];
}

export interface HostPlanNodeView {
  record_id: number;
  label: string;
  table?: string;
  estimated_rows?: number;
  base_table?: string;
  query_table?: string;
  index_name?: string;
  total_rows?: number;
  estimated_time_ms?: number;
  estimated_processing_time?: number;
  index_advised?: string;
  index_advised_columns?: string;
  reason_code?: string;
  join_position?: number;
  operation?: string;
  index_used?: string;
  estimated_cost?: number;
}

export interface HostPlanSummaryView {
  statement_id: string;
  statement: string;
  tables: string[];
  record_count: number;
}

export interface HostPlanDetailView {
  statement_id: string;
  statement: string;
  tables: string[];
  nodes: HostPlanNodeView[];
  record_count: number;
}

export interface HostSqlExplainResponse {
  detail?: HostPlanDetailView;
  record_count: number;
}

export interface HostSqlPlansResponse {
  status: "available" | "unavailable" | string;
  reason?: string;
  items: HostPlanSummaryView[];
  details: HostPlanDetailView[];
  record_count: number;
}

export interface HostMemberEntry {
  name: string;
  source_type: string;
  text: string;
  records: number | null;
  last_change: string;
}

export interface HostListMembersResponse {
  library: string;
  file: string;
  items: HostMemberEntry[];
}

export interface HostIfsZipResponse {
  zip_base64: string;
  file_count: number;
  total_bytes: number;
  truncated: boolean;
}

export interface HostMessageEntry {
  message_key: string;
  message_id: string;
  message_type: string;
  severity: number | null;
  text: string;
  second_level_text?: string;
  reply_status?: string;
  from_user: string;
  from_job: string;
  timestamp: string;
}

export interface HostMessagesListResponse {
  library: string;
  queue: string;
  items: HostMessageEntry[];
}

export interface HostSqlUploadUncertainRange {
  start: number;
  end: number;
}

export interface HostSqlUploadErrorDetail {
  code: string;
  message: string;
  kind: string;
  phase: string;
  delivery: string;
}

export interface HostSqlUploadResponse {
  committed_rows: number;
  columns: string[];
  uncertain_range?: HostSqlUploadUncertainRange;
  statement_closed?: boolean;
  error?: HostSqlUploadErrorDetail;
}

export interface HostCommandParamView {
  keyword: string;
  value_type: string;
  prompt?: string;
  length?: number;
  position?: number;
  min?: number;
  max?: number;
  default_value?: string;
  choices?: string[];
  restricted?: boolean;
}

export interface HostCommandTemplateResponse {
  command: string;
  library: string;
  prompt?: string;
  max_positional?: number;
  parameters: HostCommandParamView[];
}

export interface HostCommandRunArg {
  keyword: string;
  value: unknown;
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
  if (code === "CONFLICT") {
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

export function encodeBytesBase64(bytes: Uint8Array): string {
  let binary = "";
  const chunk = 0x8000;
  for (let i = 0; i < bytes.length; i += chunk) {
    const slice = bytes.subarray(i, i + chunk);
    binary += String.fromCharCode(...slice);
  }
  return btoa(binary);
}

export function encodeUtf8Base64(text: string): string {
  return encodeBytesBase64(new TextEncoder().encode(text));
}

export function decodeBase64Bytes(encoded: string): Uint8Array | null {
  try {
    const binary = atob(encoded);
    const bytes = new Uint8Array(binary.length);
    for (let i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i);
    return bytes;
  } catch {
    return null;
  }
}

export function decodeBase64Utf8(encoded: string): string {
  const bytes = decodeBase64Bytes(encoded);
  if (!bytes) return "";
  return new TextDecoder("utf-8", { fatal: false }).decode(bytes);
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

  private async get<T>(path: string, signal?: AbortSignal): Promise<T> {
    if (!path.startsWith("/api/host/")) {
      throw new HostApiError(0, "INVALID_PATH", "不正なホスト API パスです");
    }
    let response: Response;
    const doFetch = this.fetcher;
    try {
      response = await doFetch(`${this.baseUrl}${path}`, {
        method: "GET",
        credentials: "same-origin",
        cache: "no-store",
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
      status?: string;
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
    if (query.status) body.status = query.status;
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
    query: { sql: string; max_rows?: number; offset?: number; ccsid?: number; fetch_lob?: boolean },
    signal?: AbortSignal
  ): Promise<HostSqlQueryResponse> {
    const target = parseHostTarget(systemRef);
    const body: Record<string, unknown> = { ...target, credentials, sql: query.sql };
    if (query.max_rows !== undefined) body.max_rows = query.max_rows;
    if (query.offset !== undefined) body.offset = query.offset;
    if (query.ccsid !== undefined) body.ccsid = query.ccsid;
    if (query.fetch_lob !== undefined) body.fetch_lob = query.fetch_lob;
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
    query: { path: string; mode: "text" | "bytes"; ccsid?: number; max_bytes?: number },
    signal?: AbortSignal
  ): Promise<HostIfsReadResponse> {
    const target = parseHostTarget(systemRef);
    const body: Record<string, unknown> = { ...target, credentials, path: query.path, mode: query.mode };
    if (query.ccsid !== undefined) body.ccsid = query.ccsid;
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

  async dtaqAttributes(
    systemRef: string,
    credentials: HostCredentialsInput,
    query: { library: string; name: string; ccsid?: number },
    signal?: AbortSignal
  ): Promise<HostDtaqAttributesResponse> {
    const target = parseHostTarget(systemRef);
    const body: Record<string, unknown> = { ...target, credentials, library: query.library, name: query.name };
    if (query.ccsid !== undefined) body.ccsid = query.ccsid;
    return this.post("/api/host/dtaq/attributes", body, signal);
  }

  async dtaqSend(
    systemRef: string,
    credentials: HostCredentialsInput,
    query: HostDtaqSendRequest,
    signal?: AbortSignal
  ): Promise<HostMutationOutcomeResponse> {
    const target = parseHostTarget(systemRef);
    const body: Record<string, unknown> = {
      ...target,
      credentials,
      library: query.library,
      name: query.name
    };
    if (query.data_base64 !== undefined) body.data_base64 = query.data_base64;
    if (query.text !== undefined) body.text = query.text;
    if (query.text_ccsid !== undefined) body.text_ccsid = query.text_ccsid;
    if (query.key_base64 !== undefined) body.key_base64 = query.key_base64;
    if (query.key_text !== undefined) body.key_text = query.key_text;
    if (query.ccsid !== undefined) body.ccsid = query.ccsid;
    return this.post("/api/host/dtaq/send", body, signal);
  }

  async dtaqReceive(
    systemRef: string,
    credentials: HostCredentialsInput,
    query: HostDtaqReceiveRequest,
    signal?: AbortSignal
  ): Promise<HostDtaqReceiveResponse> {
    const target = parseHostTarget(systemRef);
    const body: Record<string, unknown> = { ...target, credentials, library: query.library, name: query.name };
    if (query.peek !== undefined) body.peek = query.peek;
    if (query.wait_seconds !== undefined) body.wait_seconds = query.wait_seconds;
    if (query.key_order !== undefined) body.key_order = query.key_order;
    if (query.key_base64 !== undefined) body.key_base64 = query.key_base64;
    if (query.key_text !== undefined) body.key_text = query.key_text;
    if (query.ccsid !== undefined) body.ccsid = query.ccsid;
    if (query.decode_ccsid !== undefined) body.decode_ccsid = query.decode_ccsid;
    return this.post("/api/host/dtaq/receive", body, signal);
  }

  async dtaqCreate(
    systemRef: string,
    credentials: HostCredentialsInput,
    query: {
      library: string;
      name: string;
      max_entry_length: number;
      sequence?: "fifo" | "lifo" | "keyed";
      key_length?: number;
      authority?: "all" | "change" | "exclude" | "use" | "libcrtaut";
      sender_id?: boolean;
      force_storage?: boolean;
      description?: string;
      ccsid?: number;
    },
    signal?: AbortSignal
  ): Promise<HostMutationOutcomeResponse> {
    const target = parseHostTarget(systemRef);
    const body: Record<string, unknown> = {
      ...target,
      credentials,
      library: query.library,
      name: query.name,
      max_entry_length: query.max_entry_length
    };
    if (query.sequence !== undefined) body.sequence = query.sequence;
    if (query.key_length !== undefined) body.key_length = query.key_length;
    if (query.authority !== undefined) body.authority = query.authority;
    if (query.sender_id !== undefined) body.sender_id = query.sender_id;
    if (query.force_storage !== undefined) body.force_storage = query.force_storage;
    if (query.description !== undefined) body.description = query.description;
    if (query.ccsid !== undefined) body.ccsid = query.ccsid;
    return this.post("/api/host/dtaq/create", body, signal);
  }

  async dtaqClear(
    systemRef: string,
    credentials: HostCredentialsInput,
    query: HostDtaqClearRequest,
    signal?: AbortSignal
  ): Promise<HostMutationOutcomeResponse> {
    const target = parseHostTarget(systemRef);
    const body: Record<string, unknown> = { ...target, credentials, library: query.library, name: query.name };
    if (query.key_base64 !== undefined) body.key_base64 = query.key_base64;
    if (query.key_text !== undefined) body.key_text = query.key_text;
    if (query.ccsid !== undefined) body.ccsid = query.ccsid;
    return this.post("/api/host/dtaq/clear", body, signal);
  }

  async dtaqDelete(
    systemRef: string,
    credentials: HostCredentialsInput,
    query: { library: string; name: string; ccsid?: number },
    signal?: AbortSignal
  ): Promise<HostMutationOutcomeResponse> {
    const target = parseHostTarget(systemRef);
    const body: Record<string, unknown> = { ...target, credentials, library: query.library, name: query.name };
    if (query.ccsid !== undefined) body.ccsid = query.ccsid;
    return this.post("/api/host/dtaq/delete", body, signal);
  }

  async ifsLimits(signal?: AbortSignal): Promise<HostIfsLimitsResponse> {
    return this.get("/api/host/ifs/limits", signal);
  }

  async writeIfs(
    systemRef: string,
    credentials: HostCredentialsInput,
    query: {
      path: string;
      mode?: "create_new" | "replace_existing" | "update_existing";
      offset?: number;
      bytes_base64?: string;
      text?: string;
      ccsid?: number;
      force_to_storage?: boolean;
    },
    signal?: AbortSignal
  ): Promise<HostIfsWriteResponse> {
    const target = parseHostTarget(systemRef);
    const body: Record<string, unknown> = { ...target, credentials, path: query.path };
    if (query.mode !== undefined) body.mode = query.mode;
    if (query.offset !== undefined) body.offset = query.offset;
    if (query.bytes_base64 !== undefined) body.bytes_base64 = query.bytes_base64;
    if (query.text !== undefined) body.text = query.text;
    if (query.ccsid !== undefined) body.ccsid = query.ccsid;
    if (query.force_to_storage !== undefined) body.force_to_storage = query.force_to_storage;
    return this.post("/api/host/ifs/write", body, signal);
  }

  async mkdirIfs(
    systemRef: string,
    credentials: HostCredentialsInput,
    path: string,
    signal?: AbortSignal
  ): Promise<HostMutationOutcomeResponse> {
    const target = parseHostTarget(systemRef);
    return this.post("/api/host/ifs/mkdir", { ...target, credentials, path }, signal);
  }

  async renameIfs(
    systemRef: string,
    credentials: HostCredentialsInput,
    query: { source: string; destination: string; replace?: boolean },
    signal?: AbortSignal
  ): Promise<HostMutationOutcomeResponse> {
    const target = parseHostTarget(systemRef);
    const body: Record<string, unknown> = {
      ...target,
      credentials,
      source: query.source,
      destination: query.destination
    };
    if (query.replace !== undefined) body.replace = query.replace;
    return this.post("/api/host/ifs/rename", body, signal);
  }

  async deleteIfs(
    systemRef: string,
    credentials: HostCredentialsInput,
    query: { path: string; directory?: boolean; recursive?: boolean },
    signal?: AbortSignal
  ): Promise<HostMutationOutcomeResponse> {
    const target = parseHostTarget(systemRef);
    const body: Record<string, unknown> = { ...target, credentials, path: query.path };
    if (query.directory !== undefined) body.directory = query.directory;
    if (query.recursive !== undefined) body.recursive = query.recursive;
    return this.post("/api/host/ifs/delete", body, signal);
  }

  async zipIfs(
    systemRef: string,
    credentials: HostCredentialsInput,
    query: { path: string; max_files?: number; max_bytes?: number },
    signal?: AbortSignal
  ): Promise<HostIfsZipResponse> {
    const target = parseHostTarget(systemRef);
    const body: Record<string, unknown> = { ...target, credentials, path: query.path };
    if (query.max_files !== undefined) body.max_files = query.max_files;
    if (query.max_bytes !== undefined) body.max_bytes = query.max_bytes;
    return this.post("/api/host/ifs/zip", body, signal);
  }

  async spoolHtml(
    systemRef: string,
    credentials: HostCredentialsInput,
    targetSpool: HostSpoolTarget,
    signal?: AbortSignal
  ): Promise<HostSpoolHtmlResponse> {
    const target = parseHostTarget(systemRef);
    return this.post("/api/host/spool/html", { ...target, credentials, ...targetSpool }, signal);
  }

  async spoolPdf(
    systemRef: string,
    credentials: HostCredentialsInput,
    targetSpool: HostSpoolTarget,
    signal?: AbortSignal
  ): Promise<HostSpoolPdfResponse> {
    const target = parseHostTarget(systemRef);
    return this.post("/api/host/spool/pdf", { ...target, credentials, ...targetSpool }, signal);
  }

  async spoolDelete(
    systemRef: string,
    credentials: HostCredentialsInput,
    targetSpool: HostSpoolTarget,
    signal?: AbortSignal
  ): Promise<HostMutationOutcomeResponse> {
    const target = parseHostTarget(systemRef);
    return this.post("/api/host/spool/delete", { ...target, credentials, ...targetSpool }, signal);
  }

  async spoolMessage(
    systemRef: string,
    credentials: HostCredentialsInput,
    targetSpool: HostSpoolTarget,
    signal?: AbortSignal
  ): Promise<HostSpoolMessageResponse> {
    const target = parseHostTarget(systemRef);
    return this.post("/api/host/spool/message", { ...target, credentials, ...targetSpool }, signal);
  }

  async spoolAnswer(
    systemRef: string,
    credentials: HostCredentialsInput,
    targetSpool: Omit<HostSpoolTarget, "max_bytes" | "ccsid" | "page_size" | "font_size"> & {
      reply: string;
    },
    signal?: AbortSignal
  ): Promise<HostMutationOutcomeResponse> {
    const target = parseHostTarget(systemRef);
    const {
      spool_name,
      spool_number,
      job_name,
      job_user,
      job_number,
      system_name,
      created_date,
      created_time,
      reply
    } = targetSpool;
    return this.post(
      "/api/host/spool/answer",
      {
        ...target,
        credentials,
        spool_name,
        spool_number,
        job_name,
        job_user,
        job_number,
        system_name,
        created_date,
        created_time,
        reply
      },
      signal
    );
  }

  async spoolAttributes(
    systemRef: string,
    credentials: HostCredentialsInput,
    targetSpool: HostSpoolTarget,
    signal?: AbortSignal
  ): Promise<HostSpoolAttributesResponse> {
    const target = parseHostTarget(systemRef);
    return this.post("/api/host/spool/attributes", { ...target, credentials, ...targetSpool }, signal);
  }

  async hostAction(
    systemRef: string,
    credentials: HostCredentialsInput,
    query: {
      action: HostActionKind;
      job_name?: string;
      job_user?: string;
      job_number?: string;
      spool_name?: string;
      spool_number?: number;
      end_option?: "cntrld" | "immed";
      object_library?: string;
      object_name?: string;
      object_type?: string;
    },
    signal?: AbortSignal
  ): Promise<HostActionResponse> {
    const target = parseHostTarget(systemRef);
    const body: Record<string, unknown> = {
      ...target,
      credentials,
      action: query.action
    };
    if (query.job_name !== undefined) body.job_name = query.job_name;
    if (query.job_user !== undefined) body.job_user = query.job_user;
    if (query.job_number !== undefined) body.job_number = query.job_number;
    if (query.spool_name !== undefined) body.spool_name = query.spool_name;
    if (query.spool_number !== undefined) body.spool_number = query.spool_number;
    if (query.end_option !== undefined) body.end_option = query.end_option;
    if (query.object_library !== undefined) body.object_library = query.object_library;
    if (query.object_name !== undefined) body.object_name = query.object_name;
    if (query.object_type !== undefined) body.object_type = query.object_type;
    return this.post("/api/host/action", body, signal);
  }

  async callProgram(
    systemRef: string,
    credentials: HostCredentialsInput,
    query: {
      library: string;
      program: string;
      parameters: HostProgramParamSpec[];
      message_option?: "none" | "last" | "all";
    },
    signal?: AbortSignal
  ): Promise<HostProgramCallResponse> {
    const target = parseHostTarget(systemRef);
    const body: Record<string, unknown> = {
      ...target,
      credentials,
      library: query.library,
      program: query.program,
      parameters: query.parameters
    };
    if (query.message_option !== undefined) body.message_option = query.message_option;
    return this.post("/api/host/program", body, signal);
  }

  async serviceProgram(
    systemRef: string,
    credentials: HostCredentialsInput,
    query: {
      library: string;
      service_program: string;
      procedure: string;
      procedure_ccsid?: number;
      return_type?: "void" | "integer_with_errno" | "int";
      align?: boolean;
      parameters?: HostServiceParamSpec[];
      message_option?: "none" | "last" | "all";
    },
    signal?: AbortSignal
  ): Promise<HostServiceProgramCallResponse> {
    const target = parseHostTarget(systemRef);
    const body: Record<string, unknown> = {
      ...target,
      credentials,
      library: query.library,
      service_program: query.service_program,
      procedure: query.procedure
    };
    if (query.procedure_ccsid !== undefined) body.procedure_ccsid = query.procedure_ccsid;
    if (query.return_type !== undefined) body.return_type = query.return_type;
    if (query.align !== undefined) body.align = query.align;
    if (query.parameters !== undefined) body.parameters = query.parameters;
    if (query.message_option !== undefined) body.message_option = query.message_option;
    return this.post("/api/host/service-program", body, signal);
  }

  async parsePcml(xml: string, signal?: AbortSignal): Promise<HostPcmlParseResponse> {
    return this.post("/api/host/pcml/parse", { xml }, signal);
  }

  async callPcml(
    systemRef: string,
    credentials: HostCredentialsInput,
    query: {
      xml: string;
      program: string;
      inputs: Record<string, unknown>;
      message_option?: "none" | "last" | "all";
    },
    signal?: AbortSignal
  ): Promise<HostPcmlCallResponse> {
    const target = parseHostTarget(systemRef);
    const body: Record<string, unknown> = {
      ...target,
      credentials,
      xml: query.xml,
      program: query.program,
      inputs: query.inputs
    };
    if (query.message_option !== undefined) body.message_option = query.message_option;
    return this.post("/api/host/pcml/call", body, signal);
  }

  async explainSql(
    systemRef: string,
    credentials: HostCredentialsInput,
    query: { sql: string; mode?: "run" | "no-rows"; max_rows?: number },
    signal?: AbortSignal
  ): Promise<HostSqlExplainResponse> {
    const target = parseHostTarget(systemRef);
    const body: Record<string, unknown> = { ...target, credentials, sql: query.sql };
    if (query.mode !== undefined) body.mode = query.mode;
    if (query.max_rows !== undefined) body.max_rows = query.max_rows;
    return this.post("/api/host/sql/explain", body, signal);
  }

  async listPlans(
    systemRef: string,
    credentials: HostCredentialsInput,
    query: { top_n?: number; max_rows?: number } = {},
    signal?: AbortSignal
  ): Promise<HostSqlPlansResponse> {
    const target = parseHostTarget(systemRef);
    const body: Record<string, unknown> = { ...target, credentials };
    if (query.top_n !== undefined) body.top_n = query.top_n;
    if (query.max_rows !== undefined) body.max_rows = query.max_rows;
    return this.post("/api/host/plans", body, signal);
  }

  async listMembers(
    systemRef: string,
    credentials: HostCredentialsInput,
    query: { library: string; file: string; max_entries?: number },
    signal?: AbortSignal
  ): Promise<HostListMembersResponse> {
    const target = parseHostTarget(systemRef);
    const body: Record<string, unknown> = {
      ...target,
      credentials,
      library: query.library,
      file: query.file
    };
    if (query.max_entries !== undefined) body.max_entries = query.max_entries;
    return this.post("/api/host/lists/members", body, signal);
  }

  async listMessages(
    systemRef: string,
    credentials: HostCredentialsInput,
    query: { library?: string; queue?: string; only_inquiry?: boolean; max_entries?: number } = {},
    signal?: AbortSignal
  ): Promise<HostMessagesListResponse> {
    const target = parseHostTarget(systemRef);
    const body: Record<string, unknown> = { ...target, credentials };
    if (query.library) body.library = query.library;
    if (query.queue) body.queue = query.queue;
    if (query.only_inquiry !== undefined) body.only_inquiry = query.only_inquiry;
    if (query.max_entries !== undefined) body.max_entries = query.max_entries;
    return this.post("/api/host/messages/list", body, signal);
  }

  async sendMessage(
    systemRef: string,
    credentials: HostCredentialsInput,
    query: {
      library?: string;
      queue?: string;
      to_user?: string;
      reply_library?: string;
      reply_queue?: string;
      text: string;
      inquiry?: boolean;
    },
    signal?: AbortSignal
  ): Promise<HostActionResponse> {
    const target = parseHostTarget(systemRef);
    const body: Record<string, unknown> = {
      ...target,
      credentials,
      text: query.text
    };
    if (query.library) body.library = query.library;
    if (query.queue) body.queue = query.queue;
    if (query.to_user) body.to_user = query.to_user;
    if (query.reply_library) body.reply_library = query.reply_library;
    if (query.reply_queue) body.reply_queue = query.reply_queue;
    if (query.inquiry !== undefined) body.inquiry = query.inquiry;
    return this.post("/api/host/messages/send", body, signal);
  }

  async replyMessage(
    systemRef: string,
    credentials: HostCredentialsInput,
    query: { library: string; queue: string; message_key_hex: string; reply: string },
    signal?: AbortSignal
  ): Promise<HostActionResponse> {
    const target = parseHostTarget(systemRef);
    return this.post(
      "/api/host/messages/reply",
      {
        ...target,
        credentials,
        library: query.library,
        queue: query.queue,
        message_key_hex: query.message_key_hex,
        reply: query.reply
      },
      signal
    );
  }

  async clearMessages(
    systemRef: string,
    credentials: HostCredentialsInput,
    query: { library: string; queue: string },
    signal?: AbortSignal
  ): Promise<HostActionResponse> {
    const target = parseHostTarget(systemRef);
    return this.post(
      "/api/host/messages/clear",
      {
        ...target,
        credentials,
        library: query.library,
        queue: query.queue
      },
      signal
    );
  }

  async removeMessage(
    systemRef: string,
    credentials: HostCredentialsInput,
    query: { library: string; queue: string; message_key_hex: string },
    signal?: AbortSignal
  ): Promise<HostActionResponse> {
    const target = parseHostTarget(systemRef);
    return this.post(
      "/api/host/messages/remove",
      {
        ...target,
        credentials,
        library: query.library,
        queue: query.queue,
        message_key_hex: query.message_key_hex
      },
      signal
    );
  }

  async uploadCsv(
    systemRef: string,
    credentials: HostCredentialsInput,
    query: {
      library: string;
      table: string;
      csv?: string;
      delimiter?: string;
      header?: string[];
      rows?: string[][];
      empty_as_null?: boolean;
    },
    signal?: AbortSignal
  ): Promise<HostSqlUploadResponse> {
    const target = parseHostTarget(systemRef);
    const body: Record<string, unknown> = {
      ...target,
      credentials,
      library: query.library,
      table: query.table
    };
    if (query.csv !== undefined) body.csv = query.csv;
    if (query.delimiter !== undefined) body.delimiter = query.delimiter;
    if (query.header !== undefined) body.header = query.header;
    if (query.rows !== undefined) body.rows = query.rows;
    if (query.empty_as_null !== undefined) body.empty_as_null = query.empty_as_null;
    return this.post("/api/host/upload", body, signal);
  }

  async commandTemplate(
    systemRef: string,
    credentials: HostCredentialsInput,
    query: { command: string; library?: string },
    signal?: AbortSignal
  ): Promise<HostCommandTemplateResponse> {
    const target = parseHostTarget(systemRef);
    const body: Record<string, unknown> = {
      ...target,
      credentials,
      command: query.command
    };
    if (query.library) body.library = query.library;
    return this.post("/api/host/command/template", body, signal);
  }

  async commandRun(
    systemRef: string,
    credentials: HostCredentialsInput,
    query: {
      command: string;
      library?: string;
      arguments?: HostCommandRunArg[];
      message_option?: "none" | "last" | "all";
    },
    signal?: AbortSignal
  ): Promise<HostCommandResponse> {
    const target = parseHostTarget(systemRef);
    const body: Record<string, unknown> = {
      ...target,
      credentials,
      command: query.command
    };
    if (query.library) body.library = query.library;
    if (query.arguments !== undefined) body.arguments = query.arguments;
    if (query.message_option !== undefined) body.message_option = query.message_option;
    return this.post("/api/host/command/run", body, signal);
  }
}

export const nativeHostApi = new NativeHostApi();
