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
import { hostCredentialsStore } from "./stores/hostCredentials.js";
import { HostApiError, decodeBase64Bytes, isHostApiCancelled, nativeHostApi } from "./native/host-api.js";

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

const DEFAULT_IFS_READ_MAX_BYTES = 256 * 1024;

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

/** Rust `/api/host/ifs/limits` から読み書きの上限を取得する。 */
export async function fetchLimits(): Promise<IfsLimits> {
  try {
    const res = await nativeHostApi.ifsLimits();
    return {
      readMaxBytes: res.max_read_bytes,
      zipMaxBytes: res.zip_max_bytes ?? 2 * 1024 * 1024,
      zipMaxFiles: res.zip_max_files ?? 100,
      zipMaxDirectories: res.zip_max_directories ?? 100,
      deleteMaxEntries: res.delete_max_entries ?? 256,
      deleteMaxDirectories: res.delete_max_directories ?? 100
    };
  } catch {
    return {
      readMaxBytes: DEFAULT_IFS_READ_MAX_BYTES,
      zipMaxBytes: 2 * 1024 * 1024,
      zipMaxFiles: 100,
      zipMaxDirectories: 100,
      deleteMaxEntries: 256,
      deleteMaxDirectories: 100
    };
  }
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
  ccsid?: number,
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
      {
        path,
        mode: encoding === "base64" ? "bytes" : "text",
        max_bytes: DEFAULT_IFS_READ_MAX_BYTES,
        ...(ccsid !== undefined ? { ccsid } : {})
      },
      signal
    );
    if (!res.eof) {
      throw new IfsRequestError(413, {
        code: "TOO_LARGE",
        bytes: res.bytes_read,
        maxBytes: DEFAULT_IFS_READ_MAX_BYTES,
        error: "ファイルが大きすぎます"
      });
    }
    return {
      content: encoding === "base64" ? (res.bytes_base64 ?? null) : (res.text ?? null),
      encoding,
      bytes: res.bytes_read,
      ...(ccsid !== undefined ? { detectedBy: "manual" as const } : {}),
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
  signal?: AbortSignal;
}

function requireIfsSystem(source: IfsSource): string {
  if (!source.system) {
    throw new IfsRequestError(400, { code: "INVALID_SYSTEM", error: "接続先システムが未指定です" });
  }
  return source.system;
}

function wrapIfsError(e: unknown): never {
  if (e instanceof IfsRequestError) throw e;
  if (e instanceof HostApiError) {
    throw new IfsRequestError(e.status, { code: e.code, error: e.message });
  }
  throw e;
}

export async function writeFile(
  source: IfsSource,
  path: string,
  content: string,
  encoding: "utf8" | "base64" = "utf8",
  opts: WriteTextOptions = {},
  signal?: AbortSignal
): Promise<{ bytes: number; substituted?: number }> {
  const system = requireIfsSystem(source);
  const credentials = hostCredentialsStore.requireFor(system);
  const effectiveSignal = signal ?? opts.signal;
  try {
    const res = await nativeHostApi.writeIfs(
      system,
      credentials,
      {
        path,
        mode: "replace_existing",
        ...(encoding === "base64"
          ? { bytes_base64: content }
          : { text: content, ...(opts.ccsid !== undefined ? { ccsid: opts.ccsid } : {}) })
      },
      effectiveSignal
    );
    if (res.status === "partial") {
      throw new IfsRequestError(500, {
        code: "PARTIAL_WRITE",
        partial: true,
        bytes: res.acknowledged_bytes,
        error: "書き込みが途中で中断されました"
      });
    }
    return { bytes: res.acknowledged_bytes };
  } catch (e) {
    wrapIfsError(e);
  }
}

export async function makeDirectory(
  source: IfsSource,
  path: string,
  signal?: AbortSignal
): Promise<void> {
  const system = requireIfsSystem(source);
  const credentials = hostCredentialsStore.requireFor(system);
  try {
    await nativeHostApi.mkdirIfs(system, credentials, path, signal);
  } catch (e) {
    wrapIfsError(e);
  }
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

function joinIfsPath(base: string, rel: string): string {
  const cleanBase = base === "/" ? "" : base.replace(/\/+$/, "");
  const cleanRel = rel.replace(/^\/+/, "");
  return `${cleanBase}/${cleanRel}`;
}

export async function uploadTree(
  source: IfsSource,
  base: string,
  entries: readonly IfsUploadEntry[],
  signal?: AbortSignal
): Promise<IfsUploadResult> {
  let directories = 0;
  let files = 0;
  let bytes = 0;
  const failed: { path: string; error: string; code: string }[] = [];
  for (const entry of entries) {
    if (signal?.aborted) throw new DOMException("The operation was aborted.", "AbortError");
    const fullPath = joinIfsPath(base, entry.path);
    try {
      if (entry.kind === "directory") {
        await makeDirectory(source, fullPath, signal);
        directories += 1;
      } else {
        const res = await writeFile(source, fullPath, entry.content, "base64", {}, signal);
        files += 1;
        bytes += res.bytes;
      }
    } catch (e) {
      if (signal?.aborted || isHostApiCancelled(e)) throw e;
      const code = e instanceof IfsRequestError ? (e.body.code ?? "HOST_ERROR") : "HOST_ERROR";
      const error = e instanceof Error ? e.message : String(e);
      failed.push({ path: entry.path, error, code });
    }
  }
  return { directories, files, bytes, failed };
}

export interface IfsDeleteResult {
  files: number;
  directories: number;
}

export async function deleteFile(
  source: IfsSource,
  path: string,
  opts: { recursive?: boolean; directory?: boolean; signal?: AbortSignal } = {},
  signal?: AbortSignal
): Promise<IfsDeleteResult> {
  const system = requireIfsSystem(source);
  const credentials = hostCredentialsStore.requireFor(system);
  const recursive = Boolean(opts.recursive);
  const isDir = Boolean(opts.directory || recursive);
  const effectiveSignal = signal ?? opts.signal;
  try {
    await nativeHostApi.deleteIfs(
      system,
      credentials,
      { path, directory: isDir, recursive },
      effectiveSignal
    );
    return isDir ? { files: 0, directories: 1 } : { files: 1, directories: 0 };
  } catch (e) {
    wrapIfsError(e);
  }
}

export interface IfsDeletePlan {
  files?: number;
  directories?: number;
  entries?: number;
  blocked?: "too-many" | "too-many-directories";
  max?: number;
  code?: string;
}

export async function deletePlan(
  source: IfsSource,
  path: string,
  signal?: AbortSignal
): Promise<IfsDeletePlan> {
  const list = await listFiles(source, path, {
    maxCount: 200,
    ...(signal !== undefined ? { signal } : {})
  });
  let files = 0;
  let directories = 1;
  for (const entry of list.entries) {
    if (entry.isDirectory) directories += 1;
    else files += 1;
  }
  return { files, directories };
}

export async function renamePath(
  source: IfsSource,
  path: string,
  newName: string,
  signal?: AbortSignal
): Promise<{ path: string }> {
  const trimmed = newName.trim();
  if (!trimmed || trimmed.includes("/")) {
    throw new IfsRequestError(400, { code: "INVALID_NAME", error: "名前にパス区切り（/）は使えません。" });
  }
  const system = requireIfsSystem(source);
  const credentials = hostCredentialsStore.requireFor(system);
  const idx = path.lastIndexOf("/");
  const parent = idx <= 0 ? "" : path.slice(0, idx);
  const destination = `${parent}/${trimmed}`;
  try {
    await nativeHostApi.renameIfs(
      system,
      credentials,
      { source: path, destination, replace: false },
      signal
    );
    return { path: destination };
  } catch (e) {
    wrapIfsError(e);
  }
}

function mimeTypeForPath(path: string): string {
  const name = path.slice(path.lastIndexOf("/") + 1);
  const at = name.lastIndexOf(".");
  if (at <= 0) return "application/octet-stream";
  switch (name.slice(at + 1).toLowerCase()) {
    case "pdf":
      return "application/pdf";
    case "svg":
      return "image/svg+xml";
    case "png":
      return "image/png";
    case "jpg":
    case "jpeg":
      return "image/jpeg";
    case "gif":
      return "image/gif";
    case "webp":
      return "image/webp";
    case "bmp":
      return "image/bmp";
    case "ico":
      return "image/x-icon";
    default:
      return "application/octet-stream";
  }
}

export async function download(source: IfsSource, path: string, signal?: AbortSignal): Promise<Blob> {
  const system = requireIfsSystem(source);
  const credentials = hostCredentialsStore.requireFor(system);
  try {
    const res = await nativeHostApi.readIfs(
      system,
      credentials,
      {
        path,
        mode: "bytes",
        max_bytes: DEFAULT_IFS_READ_MAX_BYTES
      },
      signal
    );
    if (!res.eof) {
      throw new IfsRequestError(413, {
        code: "TOO_LARGE",
        bytes: res.bytes_read,
        maxBytes: DEFAULT_IFS_READ_MAX_BYTES,
        error: "ファイルが大きすぎます"
      });
    }
    const bytes = decodeBase64Bytes(res.bytes_base64 ?? "") ?? new Uint8Array(0);
    return new Blob([bytes as BlobPart], { type: mimeTypeForPath(path) });
  } catch (e) {
    wrapIfsError(e);
  }
}

export async function zipFolder(
  source: IfsSource,
  path: string,
  signal?: AbortSignal
): Promise<Blob> {
  const system = requireIfsSystem(source);
  const credentials = hostCredentialsStore.requireFor(system);
  try {
    const res = await nativeHostApi.zipIfs(system, credentials, { path }, signal);
    if (res.truncated) {
      throw new IfsRequestError(413, {
        code: "TOO_LARGE",
        files: res.file_count,
        bytes: res.total_bytes,
        error: "対象が大きすぎます"
      });
    }
    const bytes = decodeBase64Bytes(res.zip_base64) ?? new Uint8Array(0);
    return new Blob([bytes as BlobPart], { type: "application/zip" });
  } catch (e) {
    wrapIfsError(e);
  }
}

export type { IfsEntry, IfsListResult };
