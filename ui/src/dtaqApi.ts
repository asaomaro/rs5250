/**
 * `/api/host/dtaq/*`（送受信・作成・クリア・削除・属性）と、一覧の SQL 呼び出しを寄せる薄い層。
 *
 * **コンポーネントから直接 `fetch` しない**——呼び出しが画面に散ると、描画を通さないと
 * ロジックを検証できなくなる（`ifsApi.ts` と同じ方針）。
 *
 * 一覧だけは自前プロトコルに「全部覗く」操作が無いため **SQL サービス
 * `QSYS2.DATA_QUEUE_ENTRIES` を使う**（design 判断 3）。送受信・管理は自前プロトコル。
 */
// 実体（`@ts5250/hostserver`）から取る。`import type` なので実行時にもバンドルにも入らない
// （`ifsApi.ts` の同じ注記を参照）
import type { DtaqAttributes, DtaqSearchOrder } from "@ts5250/hostserver";
import { hostCredentialsStore } from "./stores/hostCredentials.js";
import {
  HostApiError,
  decodeBase64Bytes,
  decodeBase64Utf8,
  encodeUtf8Base64,
  isHostApiCancelled,
  nativeHostApi
} from "./native/host-api.js";

export type DtaqEncoding = "utf8" | "base64" | "ebcdic";

/** サーバーが返すエラー本文 */
export interface DtaqError {
  error: string;
  code?: string;
}

export class DtaqRequestError extends Error {
  constructor(
    readonly status: number,
    readonly body: DtaqError
  ) {
    // **`message` に日本語化した文言を入れる**（ifsApi と同じ集約）。
    // UI が知らない code が 1 つでもあると、その経路だけ英語の生文言に落ちて不揃いになる。
    super(messageFor(body));
    this.name = "DtaqRequestError";
  }
}

/** `code` から利用者向けの文言を作る。KNOWN_ERROR_CODES と対で保つ */
export function messageFor(b: DtaqError): string {
  switch (b.code) {
    case "NOT_FOUND":
      return "対象のデータ待ち行列が見つかりません。名前・ライブラリーを確認してください。";
    case "ACCESS_DENIED":
      return "権限がありません。この操作は許可されていません。";
    case "ALREADY_EXISTS":
      return "同じ名前のデータ待ち行列が既にあります。";
    case "RESOURCE_BUSY":
      return "他の処理が対象を使用中です。時間をおいて再試行してください。";
    case "CONFIG_ERROR":
      // 入力の不整合（キー付きでないのにキー指定、不正な base64、KEYED の keyLength 欠落など）
      return b.error || "指定に誤りがあります。入力を確認してください。";
    default:
      // 知らない code はサーバーの文言をそのまま（英語のこともある。既知にすべきは上に足す）
      return b.error;
  }
}

/**
 * `messageFor` が日本語にするコードの一覧。
 * **テストが「サーバーが返しうる code をすべて網羅しているか」を確かめるための表**。
 * サーバーに新しい code を足したらここにも足す。
 */
export const KNOWN_ERROR_CODES = [
  "NOT_FOUND",
  "ACCESS_DENIED",
  "ALREADY_EXISTS",
  "RESOURCE_BUSY",
  "CONFIG_ERROR"
] as const;

export interface DtaqSource {
  /**
   * **そのタブのシステム**（`20260802-tabs-own-system`）。
   * `undefined` を許すのは、**設定から消えたとき**に空で来るため——呼び出し側が
   * その場合は要求を出さない（出せば別システムへ飛びかねない）。
   */
  system?: string | undefined;
  session?: string | undefined;
}

/**
 * IBM i オブジェクト名として妥当か。
 *
 * **一覧の SQL では library/name を SQL 文字列リテラルに埋める**ため、埋める前に必ず通す。
 * 素通しすると `'` を含む名前でクエリを壊せる（SQL インジェクション）。
 * 通常名の文字集合（英数字と `$ # @ _ .`）と 10 文字上限に限る。
 */
const OBJECT_NAME = /^[A-Za-z0-9$#@_.]{1,10}$/u;
export function isValidObjectName(name: string): boolean {
  return OBJECT_NAME.test(name);
}
export function assertObjectName(kind: string, name: string): void {
  if (!isValidObjectName(name)) {
    throw new DtaqRequestError(400, {
      error: `${kind}が不正です（英数字と $ # @ _ . のみ、10 文字まで）`,
      code: "CONFIG_ERROR"
    });
  }
}

function requireSystem(source: DtaqSource): string {
  if (!source.system) {
    throw new DtaqRequestError(400, { code: "CONFIG_ERROR", error: "接続先システムが未指定です" });
  }
  return source.system;
}

function rethrowHost(e: unknown): never {
  if (e instanceof DtaqRequestError) throw e;
  if (isHostApiCancelled(e)) throw e;
  if (e instanceof HostApiError) {
    throw new DtaqRequestError(e.status, { code: e.code, error: e.message });
  }
  throw new DtaqRequestError(0, { error: e instanceof Error ? e.message : String(e) });
}

function encodePayload(value: string, encoding: DtaqEncoding = "utf8"): string {
  if (encoding === "base64") return value.trim();
  return encodeUtf8Base64(value);
}

function decodePayload(dataBase64: string, encoding: DtaqEncoding = "utf8"): { data: string; bytes: number } {
  const bytes = decodeBase64Bytes(dataBase64)?.length ?? 0;
  if (encoding === "base64") return { data: dataBase64, bytes };
  return { data: decodeBase64Utf8(dataBase64), bytes };
}

function mapSearchOrder(order?: DtaqSearchOrder): "eq" | "ne" | "lt" | "le" | "gt" | "ge" | undefined {
  if (!order) return undefined;
  return order.toLowerCase() as "eq" | "ne" | "lt" | "le" | "gt" | "ge";
}

export interface SendOptions {
  data: string;
  encoding?: DtaqEncoding;
  key?: string;
  keyEncoding?: DtaqEncoding;
  signal?: AbortSignal;
}

export async function send(
  source: DtaqSource,
  library: string,
  name: string,
  opts: SendOptions,
  signal?: AbortSignal
): Promise<void> {
  const system = requireSystem(source);
  try {
    const credentials = hostCredentialsStore.requireFor(system);
    const payload =
      opts.encoding === "ebcdic"
        ? { text: opts.data, text_ccsid: 37 }
        : { data_base64: encodePayload(opts.data, opts.encoding) };
    const keyEnc = opts.keyEncoding ?? opts.encoding;
    const keyPayload =
      opts.key === undefined
        ? {}
        : keyEnc === "ebcdic"
          ? { key_text: opts.key }
          : { key_base64: encodePayload(opts.key, keyEnc) };
    await nativeHostApi.dtaqSend(
      system,
      credentials,
      {
        library: library.trim().toUpperCase(),
        name: name.trim().toUpperCase(),
        ...payload,
        ...keyPayload
      },
      signal ?? opts.signal
    );
  } catch (e) {
    rethrowHost(e);
  }
}

export interface ReceiveOptions {
  wait?: number;
  peek?: boolean;
  key?: string;
  keyEncoding?: DtaqEncoding;
  search?: DtaqSearchOrder;
  encoding?: DtaqEncoding;
  signal?: AbortSignal;
}

/** 受信結果。空なら `entry` は null（エラーではない） */
export interface ReceiveResult {
  entry: { data: string; encoding: string; bytes: number; senderInfo?: string } | null;
}

export async function receive(
  source: DtaqSource,
  library: string,
  name: string,
  opts: ReceiveOptions = {},
  signal?: AbortSignal
): Promise<ReceiveResult> {
  const system = requireSystem(source);
  try {
    const credentials = hostCredentialsStore.requireFor(system);
    const encoding = opts.encoding ?? "utf8";
    const keyEnc = opts.keyEncoding ?? encoding;
    const keyPayload =
      opts.key === undefined
        ? {}
        : keyEnc === "ebcdic"
          ? { key_text: opts.key, key_order: mapSearchOrder(opts.search) ?? "eq" }
          : { key_base64: encodePayload(opts.key, keyEnc), key_order: mapSearchOrder(opts.search) ?? "eq" };
    const res = await nativeHostApi.dtaqReceive(
      system,
      credentials,
      {
        library: library.trim().toUpperCase(),
        name: name.trim().toUpperCase(),
        ...(opts.peek !== undefined ? { peek: opts.peek } : {}),
        ...(opts.wait !== undefined && opts.wait >= 0 ? { wait_seconds: opts.wait } : {}),
        ...keyPayload,
        ...(encoding === "ebcdic" ? { decode_ccsid: 37 } : {})
      },
      signal ?? opts.signal
    );
    if (res.status !== "entry" || (res.data_base64 === undefined && res.text === undefined)) {
      return { entry: null };
    }
    const decoded =
      encoding === "ebcdic" && res.text !== undefined
        ? {
            data: res.text,
            bytes: res.data_base64 !== undefined ? (decodeBase64Bytes(res.data_base64)?.length ?? 0) : res.text.length
          }
        : decodePayload(res.data_base64 ?? "", encoding);
    const senderInfo = res.sender_id ?? (res.sender_id_base64 ? decodeBase64Utf8(res.sender_id_base64) : undefined);
    return {
      entry: {
        data: decoded.data,
        encoding,
        bytes: decoded.bytes,
        ...(senderInfo !== undefined ? { senderInfo } : {})
      }
    };
  } catch (e) {
    rethrowHost(e);
  }
}

export interface CreateOptions {
  maxEntryLength: number;
  type: "FIFO" | "LIFO" | "KEYED";
  keyLength?: number;
  saveSender?: boolean;
  description?: string;
  signal?: AbortSignal;
}

export async function create(
  source: DtaqSource,
  library: string,
  name: string,
  opts: CreateOptions,
  signal?: AbortSignal
): Promise<void> {
  const system = requireSystem(source);
  try {
    const credentials = hostCredentialsStore.requireFor(system);
    await nativeHostApi.dtaqCreate(
      system,
      credentials,
      {
        library: library.trim().toUpperCase(),
        name: name.trim().toUpperCase(),
        max_entry_length: opts.maxEntryLength,
        sequence: opts.type.toLowerCase() as "fifo" | "lifo" | "keyed",
        ...(opts.keyLength !== undefined ? { key_length: opts.keyLength } : {}),
        ...(opts.saveSender !== undefined ? { sender_id: opts.saveSender } : {}),
        ...(opts.description !== undefined ? { description: opts.description } : {})
      },
      signal ?? opts.signal
    );
  } catch (e) {
    rethrowHost(e);
  }
}

export async function clear(
  source: DtaqSource,
  library: string,
  name: string,
  key?: string,
  keyEncoding?: DtaqEncoding,
  signal?: AbortSignal
): Promise<void> {
  const system = requireSystem(source);
  try {
    const credentials = hostCredentialsStore.requireFor(system);
    const keyPayload =
      key === undefined
        ? {}
        : keyEncoding === "ebcdic"
          ? { key_text: key }
          : { key_base64: encodePayload(key, keyEncoding) };
    await nativeHostApi.dtaqClear(
      system,
      credentials,
      {
        library: library.trim().toUpperCase(),
        name: name.trim().toUpperCase(),
        ...keyPayload
      },
      signal
    );
  } catch (e) {
    rethrowHost(e);
  }
}

export async function deleteQueue(
  source: DtaqSource,
  library: string,
  name: string,
  signal?: AbortSignal
): Promise<void> {
  const system = requireSystem(source);
  try {
    const credentials = hostCredentialsStore.requireFor(system);
    await nativeHostApi.dtaqDelete(
      system,
      credentials,
      {
        library: library.trim().toUpperCase(),
        name: name.trim().toUpperCase()
      },
      signal
    );
  } catch (e) {
    rethrowHost(e);
  }
}

export async function attributes(
  source: DtaqSource,
  library: string,
  name: string,
  signal?: AbortSignal
): Promise<DtaqAttributes> {
  const system = requireSystem(source);
  try {
    const credentials = hostCredentialsStore.requireFor(system);
    const res = await nativeHostApi.dtaqAttributes(
      system,
      credentials,
      {
        library: library.trim().toUpperCase(),
        name: name.trim().toUpperCase()
      },
      signal
    );
    const seq = res.sequence.toUpperCase();
    const type: DtaqAttributes["type"] =
      seq === "KEYED" || res.keyed ? "KEYED" : seq === "LIFO" ? "LIFO" : "FIFO";
    return {
      maxEntryLength: res.max_entry_length,
      type,
      keyLength: res.key_length,
      saveSender: res.sender_id
    };
  } catch (e) {
    rethrowHost(e);
  }
}

/** 一覧の 1 件（SQL `DATA_QUEUE_ENTRIES` の 1 行） */
export interface DtaqListedEntry {
  position: number;
  /** best-effort の EBCDIC 解釈（非 EBCDIC は化ける。真値は hex を見る） */
  textEbcdic: string | null;
  bytes: number;
  /** 先頭 64 バイトの hex（符号化非依存の真値） */
  hex: string | null;
  enqueuedAt: string | null;
  sender: string | null;
}

/** 一覧で取る最大件数（巨大キュー対策） */
const LIST_LIMIT = 200;

/**
 * エントリを一覧する（**SQL サービス経由**・design 判断 3）。
 *
 * `DATA_QUEUE_ENTRIES` の text 列は CCSID の都合で best-effort（`MESSAGE_DATA`=EBCDIC）。
 * **サーバーの SQL デコーダは CCSID 1208(UTF-8) 列を扱えない**ので `MESSAGE_DATA_UTF8` は使わず、
 * EBCDIC 列＋HEX で返す。UTF-8/バイナリのエントリは受信（encoding 指定）で確認する。
 */
export async function listEntries(
  source: DtaqSource,
  library: string,
  name: string,
  signal?: AbortSignal
): Promise<DtaqListedEntry[]> {
  // **SQL に埋める前に必ず検証**（インジェクション対策）
  assertObjectName("ライブラリー", library);
  assertObjectName("キュー名", name);
  const system = requireSystem(source);
  const sql =
    "SELECT ORDINAL_POSITION AS POS, " +
    "CAST(MESSAGE_DATA AS VARCHAR(256)) AS DATA_EBCDIC, " +
    "LENGTH(MESSAGE_DATA_BINARY) AS BYTES, " +
    "HEX(CAST(MESSAGE_DATA_BINARY AS VARCHAR(64) FOR BIT DATA)) AS HEX64, " +
    "MESSAGE_ENQUEUE_TIMESTAMP AS ENQUEUED, " +
    "SENDER_JOB_NAME AS SENDER " +
    `FROM TABLE(QSYS2.DATA_QUEUE_ENTRIES(DATA_QUEUE_LIBRARY => '${library.toUpperCase()}', ` +
    `DATA_QUEUE => '${name.toUpperCase()}')) ` +
    `ORDER BY ORDINAL_POSITION FETCH FIRST ${LIST_LIMIT} ROWS ONLY`;
  try {
    const credentials = hostCredentialsStore.requireFor(system);
    const data = await nativeHostApi.querySql(system, credentials, { sql, max_rows: LIST_LIMIT }, signal);
    const colIndex = new Map<string, number>();
    data.columns.forEach((c, idx) => colIndex.set(c.name.toUpperCase(), idx));
    const cell = (row: unknown[], colName: string, fallbackIdx: number): unknown => {
      const idx = colIndex.get(colName) ?? fallbackIdx;
      return row[idx];
    };
    return data.rows.map((r) => ({
      position: Number(cell(r, "POS", 0) ?? 0),
      textEbcdic: (cell(r, "DATA_EBCDIC", 1) as string | null) ?? null,
      bytes: Number(cell(r, "BYTES", 2) ?? 0),
      hex: (cell(r, "HEX64", 3) as string | null) ?? null,
      enqueuedAt: (cell(r, "ENQUEUED", 4) as string | null) ?? null,
      sender: (cell(r, "SENDER", 5) as string | null) ?? null
    }));
  } catch (e) {
    rethrowHost(e);
  }
}

export type { DtaqAttributes };
