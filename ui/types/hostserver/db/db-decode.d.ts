import { jsTypeOf } from "./db-types.js";
/**
 * LOB 列の値。**ロケーター（ハンドル）しか受け取っていない**ことを表す。
 *
 * `null` にしない——SQL の NULL と「取得していない」が区別できなくなるため。
 * 本体を取るにはロケーター経由の別要求が要る（未実装）。
 */
export interface LobPlaceholder {
    kind: "lob";
    /** ロケーターのハンドル。**接続に紐づく**（別接続では無効） */
    locator: number;
    /** 列定義が申告する最大サイズ */
    maxSize: number;
    /** 取得できた中身。未取得なら undefined */
    value?: string | Uint8Array;
    /** LOB 全体のバイト長（取得できたときのみ分かる） */
    byteLength?: number;
    /**
     * 未取得の理由。取得できたときは undefined。
     * **空文字で埋めない**——空の LOB と「取っていない」が区別できなくなる。
     *
     * - `not-requested`: 取りに行っていない（既定。`lobMaxBytes` を指定しなかった）
     * - `too-large`: 取れたが上限で打ち切った（`value` に先頭だけ入る）
     * - `failed`: **取りに行って失敗した**
     *
     * **`failed` を `not-requested` に混ぜない**——読み手は「要求していない」を見て
     * 「では要求すればよい」と案内するため（`SqlResultTable.vue` の `lobTitle`）。
     * 既に要求した人に同じ操作を勧めることになる。
     *
     * 排他なので**フラグを増やさず 1 つの union で表す**。別フィールドに割ると
     * 「要求していないのに失敗した」のような表現不能な状態を型が許してしまう（spec D1）。
     */
    unavailable?: "not-requested" | "too-large" | "failed";
}
export type DbValue = string | number | bigint | null | LobPlaceholder;
/** 列のメタデータ */
export interface ColumnMeta {
    name: string;
    /** 基底の型コード（NULL 可の +1 は除いてある） */
    type: number;
    typeName: string;
    /** 行バッファ内のオフセット */
    offset: number;
    /** バイト長 */
    length: number;
    scale: number;
    precision: number;
    ccsid: number;
    nullable: boolean;
    jsType: ReturnType<typeof jsTypeOf>;
    /** **0 以外なら LOB**（ロケーターしか得ていない）。超拡張形式でのみ設定される */
    lobLocator?: number;
    lobMaxSize?: number;
}
/** 生の列定義から ColumnMeta を組み立てる */
export declare function toColumnMeta(raw: {
    name: string;
    type: number;
    offset: number;
    length: number;
    scale: number;
    precision: number;
    ccsid: number;
}): ColumnMeta;
export declare function decodeValue(row: Uint8Array, meta: ColumnMeta, isNull: boolean): DbValue;
/**
 * この CCSID は **1 文字 2 バイト**か（UTF-16 / 純 DBCS）。
 *
 * ホストが申告する長さの**単位がこれで変わる**——2 バイト系では**文字数**、
 * それ以外は**バイト数**で来る。実機で両方を確かめた
 * （`DBCLOB CCSID 1200` は文字数 / `CLOB`（混在 5035）は SO・SI 込みのバイト数。
 * `20260801-dbclob-locator-decode`）。
 *
 * **SBCS だけで試すと一致してしまい判別できない。** 必ず全角を含む値で確かめること。
 */
export declare function isTwoByteCcsid(ccsid: number): boolean;
/**
 * この CCSID は **バイナリ（文字コードを持たない）** か。
 *
 * `0` は「未設定」、**`65535`（0xFFFF）は IBM の「変換しない」** を表す。
 * **実機の BLOB は `65535` で来る**——`0` ではない
 * （実機で実測。`20260802-lob-big-dbcs-blob` の research F3）。
 *
 * 判定を関数にしてあるのは、**同じ概念が 3 か所に散っていて片方だけ欠けていた**から。
 * `db-reply.ts` と `marker-encode.ts` は `0 || 65535` を見ていたのに、
 * `decodeLobBytes` は `0` しか見ておらず、**`catch` に落ちて偶然バイト列を返していた**。
 * 誰かが 65535 に codec を足した瞬間、BLOB が黙って文字列に化ける形だった
 * （`20260801-dbclob-locator-decode` で踏んだ「判定の重複」と同じ形）。
 */
export declare function isBinaryCcsid(ccsid: number): boolean;
/**
 * ロケーター経由で受け取った LOB のバイト列を文字にする。
 *
 * **判定をここに集約する。** 以前は `query.ts` が `codecForCcsid` だけを試しており、
 * UTF-16（1200 / 13488）で失敗してバイト列のまま返していた——
 * 同じ CCSID を `decodeText` / `decodeGraphic` は扱えていたのに、
 * **同じ判定が 2 か所にあって片方だけ正しかった**。
 *
 * @param ccsid バイナリ（`0` / **`65535`**）ならバイト列のまま返す。
 *              **実機の BLOB は 65535 で来る**（`isBinaryCcsid`）
 */
export declare function decodeLobBytes(bytes: Uint8Array, ccsid: number): string | Uint8Array;
/** 行バッファと NULL 指標から 1 行分のオブジェクトを作る */
export declare function decodeRow(row: Uint8Array, columns: readonly ColumnMeta[], nulls: readonly boolean[]): Record<string, DbValue>;
//# sourceMappingURL=db-decode.d.ts.map