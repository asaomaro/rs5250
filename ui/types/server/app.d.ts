import { Hono } from "hono";
import { Tn3270Manager } from "./tn3270-manager.js";
import { VtManager } from "./vt-manager.js";
import { type AuthContext, type AuthVars } from "./auth.js";
import { MacroStore } from "./macro-store.js";
import { WatchRegistry } from "./watch-registry.js";
import { ResultSetStore } from "./result-set-store.js";
import { DbPool } from "./db-pool.js";
import type { AuditBuffer } from "./audit.js";
import type { ToolDeps } from "./mcp-tools.js";
export interface AppDeps extends ToolDeps {
    /** web-ui のビルド成果物ディレクトリ（subtask 03 で配線。未指定ならプレースホルダ） */
    webRoot?: string;
    /** 認証コンテキスト（未指定 or enabled=false なら無認証＝後方互換） */
    auth?: AuthContext;
    /** 監査ログバッファ（管理者画面のログ取得用） */
    audit?: AuditBuffer;
    /**
     * **3270 端末のセッション**。未指定なら内部で 1 つ作る
     * （5250 と別枠で持つ理由は 3270 側 spec D5）。
     */
    tn3270?: Tn3270Manager;
    vt?: VtManager;
    /**
     * マクロ（画面操作の記録・再生）のストア。未指定なら**メモリのみ**で動く
     * （テスト・組み込み経路。永続化しないだけで機能は同じ）。
     * 秘密の暗号化に使う master key はストア生成時に渡す（spec D5）。
     */
    macros?: MacroStore;
    /**
     * サービス型の常駐ジョブ（データ待ち行列の監視）のレジストリ。未指定なら内部で作る。
     * **WS の寿命から独立している**ことが要件なので、`buildApp` の外で作って渡すこともできる
     * （プロセス全体で 1 つ）。
     */
    watches?: WatchRegistry;
    /** 同時監視数の上限（未指定なら `WatchRegistry` の既定 4） */
    maxWatches?: number;
    /** SQL 結果セットの保持（画面のページング用）。未指定なら内部で作る */
    resultSets?: ResultSetStore;
    /** 画面の SQL 用の接続の使い回し。未指定なら内部で作る */
    pool?: DbPool;
    /** zip 一括ダウンロードの上限。未指定なら既定（20MB / 500 ファイル） */
    ifsZipMaxBytes?: number;
    ifsZipMaxFiles?: number;
    /** IFS の 1 ファイル読み取り上限（未指定なら既定 5MB） */
    ifsReadMaxBytes?: number;
    /** zip で辿るディレクトリ数の上限（未指定なら ifs-collect の既定 5,000） */
    ifsZipMaxDirectories?: number;
    /** IFS の再帰削除の上限（未指定なら host-ifs の既定 1,000 / 500） */
    ifsDeleteMaxEntries?: number;
    ifsDeleteMaxDirectories?: number;
    /** IFS のフォルダ一括アップロードの上限（未指定なら host-ifs の既定 20MB / 500 / 500） */
    ifsUploadMaxBytes?: number;
    ifsUploadMaxFiles?: number;
    ifsUploadMaxDirectories?: number;
    /** データ待ち行列の受信待機秒の上限（未指定なら既定 60 秒）。無限待ちを HTTP から許さない歯止め */
    dtaqReceiveMaxWaitSec?: number;
}
/**
 * zip 一括ダウンロードの既定の上限。
 *
 * 実効スループットは約 100KB/s（実測）なので、20MB は最悪で約 3.5 分に相当する。
 * これ以上を既定にすると、待たされた末に失敗する体験が増える。
 */
export declare const DEFAULT_IFS_ZIP_MAX_BYTES: number;
export declare const DEFAULT_IFS_ZIP_MAX_FILES = 500;
/**
 * 1 ファイルの読み取り上限。
 * 100KB/s では 5MB でも約 50 秒かかる。これを超えるものは画面に出さずダウンロードへ誘導する。
 */
export declare const DEFAULT_IFS_READ_MAX_BYTES: number;
/**
 * Hono アプリ（REST＋MCP Streamable HTTP＋静的配信）。
 * 認証が有効なら /api/*・/ws・/mcp を保護し、per-user でセッション/帳票を分離する。
 */
export declare function buildApp(deps: AppDeps): Hono<{
    Variables: AuthVars;
}>;
//# sourceMappingURL=app.d.ts.map