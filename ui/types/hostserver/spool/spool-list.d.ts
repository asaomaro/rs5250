import type { CommandConnection } from "../command/command-connection.js";
import { type SpoolEntry, type SpoolListFilter } from "./spool-types.js";
/**
 * OSPF0100 フィルタを組み立てる。
 *
 * 配置は**件数と配列が交互**。オフセット表ではない（原典を読んで確定した）。
 */
export declare function buildFilter(filter?: SpoolListFilter): Uint8Array;
/**
 * ソート情報（QGY 共通の書式）。
 *
 * **既定で新しい順に並べる。** 指定しないとホストは**古い順**に返し、しかも一覧は件数で
 * 打ち切られるので、実際に使う新しいスプールが窓の外に出て見えない
 * （実機で確認: 先頭が 2021-11-01、1000 件目でまだ 2021-12-07。当日のスプールは載らない）。
 *
 * 書式は「キー数(4) + [開始位置(4) 長さ(4) 型(2) 昇降(1) 予約(1)]×キー数」＝ **1 キー 12 バイト**。
 * 開始位置は**レコード内の 1 始まり**。作成日（CYYMMDD）は文字の降順がそのまま新しい順になる。
 *
 * 大きさと予約の埋め方は実機で総当たりして決めた。14 バイトだとキーが 1 つのときだけ通り
 * （余りを読まないため）、2 つ目からズレて GUI0119 で落ちる。予約をブランク(0x40)で
 * 埋めても同じく GUI0119。**12 バイト・予約は 0x00** が正解。
 */
export declare function buildSortInfo(keys: readonly {
    start: number;
    length: number;
}[]): Uint8Array;
/**
 * 1 レコードを解釈する。
 * `textCodec` はホストサーバージョブの CCSID のコーデック（省略時は CCSID 37）。
 * 用紙タイプやユーザーデータに日本語が入ることがあり、37 固定だとバイトごとに化ける。
 */
export declare function parseSpoolRecord(record: Uint8Array, textCodec?: import("@ts5250/ebcdic").Codec): SpoolEntry;
export interface ListSpoolOptions {
    /** 取得する最大件数。既定 100 */
    max?: number;
}
/**
 * スプールファイルを一覧する。
 *
 * **権限の範囲でしか見えない**——PUB400 のような一般ユーザーでは自分のスプールのみ。
 * これは制約であって不具合ではない。
 */
export declare function listSpooledFiles(conn: CommandConnection, filter?: SpoolListFilter, opts?: ListSpoolOptions): Promise<SpoolEntry[]>;
//# sourceMappingURL=spool-list.d.ts.map