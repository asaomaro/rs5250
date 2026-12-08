/**
 * IFS の HTTP ルート。
 *
 * 認可は他のホスト API と揃える——`c.get("user")` を `resolveSource()` に渡すだけで、
 * **実際に何を見られるかは IBM i 側の権限が決める**。ここで独自の制限を足すと、
 * 「ACS では見えるのにこの UI では見えない」という食い違いを生む。
 *
 * 接続は要求ごとに開いて閉じる（`host-connect.ts` の規約）。
 */
import type { Hono } from "hono";
import type { IfsConnection } from "@ts5250/hostserver";
import type { AuthVars } from "./auth.js";
import type { ConfigResolver } from "./config-resolver.js";
import { openIfs } from "./host-connect.js";
export interface HostIfsDeps {
    resolver: ConfigResolver;
    /** zip に入れる合計バイトの上限 */
    zipMaxBytes: number;
    /** zip に入れるファイル数の上限 */
    zipMaxFiles: number;
    /** 1 ファイルの読み取り上限。超えるものはダウンロードに誘導する */
    readMaxBytes: number;
    /**
     * 再帰削除で消せる対象の総数の上限。既定 1,000。
     * zip（ファイル 500）より広いが、**事故の規模を抑える**ための歯止めであることは同じ。
     */
    deleteMaxEntries?: number;
    /** 再帰削除で辿るディレクトリ数の上限。既定 500（zip の 5,000 より絞る） */
    deleteMaxDirectories?: number;
    /** 辿るディレクトリ数の上限。未指定なら ifs-collect の既定 */
    zipMaxDirectories?: number;
    /**
     * フォルダごとの一括アップロードの上限（合計バイト / ファイル数 / フォルダ数）。
     * 既定 20 MiB / 500 / 500。zip 取得と対にした値——**同じ回線を同じ向きで使う**ので、
     * 取れる規模と置ける規模を食い違わせない。
     */
    uploadMaxBytes?: number;
    uploadMaxFiles?: number;
    uploadMaxDirectories?: number;
    /**
     * 接続を開く手段。**テストで偽の接続を差し込むための口**。
     *
     * 既定は実接続（`openIfs`）。これが無いと、ハンドラ本体
     * （413 / 409 の分岐、ヘッダの組み立て、符号化）が**どれも単体テストできない**——
     * 入力検証と純関数しか通らないテストになり、本体を壊しても緑のままになる。
     */
    connect?: (opts: Parameters<typeof openIfs>[0]) => Promise<IfsConnection>;
}
/** 画面に見せる上限の一式。**すべて解決済みの実効値**（`?? 既定` を呼び出し側に残さない） */
export interface IfsLimits {
    readMaxBytes: number;
    zipMaxBytes: number;
    zipMaxFiles: number;
    zipMaxDirectories: number;
    deleteMaxEntries: number;
    deleteMaxDirectories: number;
}
/**
 * `deps` から実効の上限を解決する。
 *
 * **既定値をここで書き直さない**——`?? 5000` のような式を足すと既定が 2 箇所になり、
 * 片方だけ変えたときに「UI が言う上限」と「実際に弾かれる上限」がずれる。
 * 削除系は `deleteLimits`、zip のディレクトリ数は `ifs-collect` の定数へ委譲する。
 */
export declare function resolveIfsLimits(deps: HostIfsDeps): IfsLimits;
export declare function registerHostIfsRoutes(app: Hono<{
    Variables: AuthVars;
}>, deps: HostIfsDeps): void;
//# sourceMappingURL=host-ifs.d.ts.map