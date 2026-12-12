/**
 * `/api/host/ifs/*` を呼ぶ薄い層。
 *
 * **コンポーネントから直接 `fetch` しない**ためにここへ寄せる。
 * 呼び出しが画面の中に散ると、描画を通さないとロジックを検証できなくなる。
 *
 * ここは応答をそのまま返し、解釈はしない（解釈は composable の仕事）。
 */
// **IFS の型は実体（`@ts5250/hostserver`）から取る。** core を経由すると、その 1 点のために
// `packages/tn5250` が `node:net` を含むパッケージを `dependencies` に持つことになる
// （`20260801-library-extraction-cleanup`）。hostserver は web-ui の `devDependencies` で、
// **`import type` なので実行時にもバンドルにも入らない**。
import type { IfsEntry, IfsListResult } from "@ts5250/hostserver";
import type { LineEnding } from "@ts5250/ebcdic/catalog";
import { MSG_NATIVE_UNAVAILABLE } from "./composables/opMessages.js";
import { hostCredentialsStore } from "./stores/hostCredentials.js";
import { HostApiError, nativeHostApi } from "./native/host-api.js";

/** サーバーが返すエラー本文 */
export interface IfsError {
  error: string;
  code?: string;
  /** 上限超過のとき、打ち切った時点の集計（総数ではない） */
  files?: number;
  bytes?: number;
  directories?: number;
  maxFiles?: number;
  maxBytes?: number;
  maxDirectories?: number;
  partial?: boolean;
  /** 一覧を辿り切れなかったディレクトリ */
  path?: string;
  /** 削除の対象数（上限超過のとき） */
  entries?: number;
  max?: number;
}

export class IfsRequestError extends Error {
  constructor(
    readonly status: number,
    readonly body: IfsError
  ) {
    // **`message` に日本語化した文言を入れる。**
    // すべてのエラー経路がこれを使う（一覧・プレビュー・操作）。ここに集約するのは、
    // サーバーが返す `code` のうち UI が知らないものが 1 つでもあると、その経路だけ
    // `body.error`（core の英語生文言 `File not found (rc=2)`）に落ちて不揃いになるため。
    // 統合テストで実際に `NOT_FOUND` / `ACCESS_DENIED` の日本語化漏れが見つかった。
    super(messageFor(body));
    this.name = "IfsRequestError";
  }
}

/**
 * バイト数を読める単位にする。
 *
 * **MB 固定にしない。** 上限は CLI 引数（`--ifs-read-max-bytes` 等）で下げられるので、
 * MB だけで書くと「大きすぎます（0.0 MB / 上限 0.0 MB）」という**何も伝えない文**になる
 * （実機の実機検証で実際にそう出た）。一覧の `sizeText` と同じ刻みに揃える。
 */
export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
}

/** 件数（`undefined` なら空文字。**上限が欠けた応答で `undefined` を出さない**ため） */
function count(n: number | undefined, unit: string): string {
  return n === undefined ? "" : `${n} ${unit}`;
}

/**
 * 「/ 上限 …」の断片を作る。
 *
 * **超過値だけでは「どこまでなら通るか」が分からない**——対象を絞る当てが付かない。
 * 削除の `TOO_MANY` が既に上限を出しているので、他のコードもそれに揃える。
 * 上限が 1 つも取れない応答（古いサーバー等）では**丸ごと省く**。
 */
function limitOf(parts: string[]): string {
  const shown = parts.filter((p) => p !== "");
  return shown.length === 0 ? "" : ` / 上限 ${shown.join("・")}`;
}

/** `code` から利用者向けの文言を作る。knownCodes と対で保つ */
export function messageFor(b: IfsError): string {
  switch (b.code) {
    case "NOT_FOUND":
      return "対象が見つかりません。すでに削除されたか、名前が変わった可能性があります。";
    case "ACCESS_DENIED":
      return "権限がありません。この操作は許可されていません。";
    case "RESOURCE_BUSY":
      // 02-D1 が「権限が無い」と分けてまで作ったコード。
      // 「時間をおいて再試行できる」を UI が言わないと、その決定の価値が届かない
      return "他の処理が対象を使用中です。時間をおいて再試行してください。";
    case "ALREADY_EXISTS":
      return "同じ名前のものが既にあります。";
    case "INCOMPLETE_LISTING":
      return `${b.path ?? "このフォルダ"} の一覧を最後まで取得できないため、まとめてダウンロードできません。個別に取得してください。`;
    case "TOO_MANY_DIRECTORIES":
      return `フォルダの数が多すぎます（${b.directories} 個以上${limitOf([count(b.maxDirectories, "個")])}）。対象を絞ってください。`;
    case "TOO_LARGE": {
      // **複数系（zip / 一括アップロード）と単数系（1 ファイルの読み取り）で文面を分ける。**
      // `files` を持つのは複数系だけ。1 ファイルを開いたときに「対象が大きすぎます」と
      // 言われると、何を絞ればよいのか分からない
      if (b.files === undefined) {
        const got = b.bytes !== undefined ? formatBytes(b.bytes) : "";
        return `ファイルが大きすぎます（${got}${limitOf([b.maxBytes !== undefined ? formatBytes(b.maxBytes) : ""])}）。ダウンロードしてください。`;
      }
      const size = b.bytes !== undefined ? `${formatBytes(b.bytes)} 以上` : "";
      const files = `${b.files} ファイル以上 / `;
      const max = limitOf([count(b.maxFiles, "ファイル"), b.maxBytes !== undefined ? formatBytes(b.maxBytes) : ""]);
      return `対象が大きすぎます（${files}${size}${max}）。対象を絞るか、個別に取得してください。`;
    }
    case "NOT_EMPTY":
      return "フォルダの中身が残っています。中身ごと削除するか、先に中身を消してください。";
    case "TOO_MANY":
      return `対象が多すぎます（${b.entries ?? "?"} 件以上 / 上限 ${b.max ?? "?"} 件）。対象を絞ってください。`;
    case "INVALID_NAME":
      return "名前にパス区切り（/）は使えません。";
    case "UNSUPPORTED_CCSID":
      return "この文字コードには対応していません。別の文字コードを選んでください。";
    case "DECODE_FAILED":
      return "選んだ文字コードでは読めませんでした。別の文字コードを選んでください。";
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
  "RESOURCE_BUSY",
  "ALREADY_EXISTS",
  "INCOMPLETE_LISTING",
  "TOO_MANY_DIRECTORIES",
  "TOO_LARGE",
  "UNSUPPORTED_CCSID",
  "DECODE_FAILED",
  "NOT_EMPTY",
  "TOO_MANY",
  "INVALID_NAME"
] as const;

/**
 * 読み取りの結果。
 *
 * **`content` が null でもエラーではない**——読み取りは成功していて、
 * 表示手段が無いだけ（サーバーは 200 で `code: "UNSUPPORTED_ENCODING"` を返す）。
 */
export interface IfsReadResult {
  content: string | null;
  bytes: number;
  encoding: "utf8" | "base64" | null;
  /** 採用した文字コード（テキストとして読めたときだけ） */
  ccsid?: number;
  /** 何を根拠に選んだか。`content` = 中身から推定、`tag` = ファイルのタグ、`manual` = 利用者の指定 */
  detectedBy?: "content" | "tag" | "manual";
  /** 元のファイルの行末。保存時にそのまま返す */
  newline?: LineEnding;
  /** BOM が付いていた。保存時にそのまま返す */
  bom?: boolean;
  /**
   * ファイルに付いていた CCSID タグ。**採用した文字コードとは限らない**——
   * 中身の推定が優先されるため（UTF-8 の内容に 850 のタグが付く）。読めなかったときも返る
   */
  tagCcsid?: number;
  code?: string;
}

function unsupported(): never {
  throw new IfsRequestError(501, { code: "UNSUPPORTED", error: MSG_NATIVE_UNAVAILABLE });
}

export interface IfsSource {
  system?: string | undefined;
  session?: string | undefined;
}

export interface IfsLimits {
  readMaxBytes: number;
  zipMaxBytes: number;
  zipMaxFiles: number;
  zipMaxDirectories: number;
  deleteMaxEntries: number;
  deleteMaxDirectories: number;
}

/** 現行 Rust API には `/api/host/ifs/limits` が無いため、安全な既定上限を返し旧 URL へ通信しない。 */
export async function fetchLimits(): Promise<IfsLimits> {
  return {
    readMaxBytes: 64 * 1024,
    zipMaxBytes: 0,
    zipMaxFiles: 0,
    zipMaxDirectories: 0,
    deleteMaxEntries: 0,
    deleteMaxDirectories: 0
  };
}

export interface ListOptions {
  maxCount?: number;
  restartId?: number;
  signal?: AbortSignal;
}

export async function listFiles(
  source: IfsSource,
  path: string,
  opts: ListOptions = {}
): Promise<IfsListResult> {
  if (!source.system) {
    throw new IfsRequestError(400, { code: "INVALID_SYSTEM", error: "接続先システムが未指定です" });
  }
  const credentials = hostCredentialsStore.requireFor(source.system);
  try {
    const res = await nativeHostApi.listIfs(
      source.system,
      credentials,
      { path, ...(opts.maxCount !== undefined ? { max_entries: opts.maxCount } : {}) },
      opts.signal
    );
    const entries: IfsEntry[] = res.entries.map((e, idx) => ({
      name: e.name,
      isDirectory: e.kind === "directory",
      isSymlink: e.kind === "symlink",
      size: e.size_bytes,
      modifiedAt: 0,
      restartId: idx + 1
    }));
    return { entries, hasMore: res.truncated, canContinue: false };
  } catch (e) {
    if (e instanceof HostApiError) {
      throw new IfsRequestError(e.status, { code: e.code, error: e.message });
    }
    throw e;
  }
}

export async function readFile(
  source: IfsSource,
  path: string,
  encoding: "utf8" | "base64" = "utf8",
  _ccsid?: number,
  signal?: AbortSignal
): Promise<IfsReadResult> {
  if (!source.system) {
    throw new IfsRequestError(400, { code: "INVALID_SYSTEM", error: "接続先システムが未指定です" });
  }
  const credentials = hostCredentialsStore.requireFor(source.system);
  try {
    const res = await nativeHostApi.readIfs(
      source.system,
      credentials,
      { path, mode: encoding === "base64" ? "bytes" : "text" },
      signal
    );
    return {
      content: encoding === "base64" ? (res.bytes_base64 ?? null) : (res.text ?? null),
      encoding,
      bytes: res.bytes_read,
      ...(res.ccsid !== undefined ? { ccsid: res.ccsid, tagCcsid: res.ccsid } : {})
    };
  } catch (e) {
    if (e instanceof HostApiError) {
      throw new IfsRequestError(e.status, { code: e.code, error: e.message });
    }
    throw e;
  }
}

export interface WriteTextOptions {
  ccsid?: number;
  newline?: LineEnding;
  bom?: boolean;
}

export async function writeFile(
  _source: IfsSource,
  _path: string,
  _content: string,
  _encoding: "utf8" | "base64" = "utf8",
  _opts: WriteTextOptions = {}
): Promise<{ bytes: number; substituted?: number }> {
  unsupported();
}

export async function makeDirectory(_source: IfsSource, _path: string): Promise<void> {
  unsupported();
}

export type IfsUploadEntry =
  | { kind: "directory"; path: string }
  | { kind: "file"; path: string; content: string };

export interface IfsUploadResult {
  directories: number;
  files: number;
  bytes: number;
  failed: { path: string; error: string; code: string }[];
}

export async function uploadTree(
  _source: IfsSource,
  _base: string,
  _entries: readonly IfsUploadEntry[]
): Promise<IfsUploadResult> {
  unsupported();
}

export interface IfsDeleteResult {
  files: number;
  directories: number;
}

export async function deleteFile(
  _source: IfsSource,
  _path: string,
  _opts: { recursive?: boolean } = {}
): Promise<IfsDeleteResult> {
  unsupported();
}

export interface IfsDeletePlan {
  files?: number;
  directories?: number;
  entries?: number;
  blocked?: "too-many" | "too-many-directories";
  max?: number;
  code?: string;
}

export async function deletePlan(_source: IfsSource, _path: string): Promise<IfsDeletePlan> {
  unsupported();
}

export async function renamePath(
  _source: IfsSource,
  _path: string,
  _newName: string
): Promise<{ path: string }> {
  unsupported();
}

export async function download(_source: IfsSource, _path: string): Promise<Blob> {
  unsupported();
}

export async function zipFolder(_source: IfsSource, _path: string): Promise<Blob> {
  unsupported();
}

export type { IfsEntry, IfsListResult };
