import type { DbConnection } from "./db-connection.js";
/** 既定の取得上限。**全部取るを既定にしない**（大きな LOB でメモリを掴むため） */
export declare const DEFAULT_LOB_MAX_BYTES: number;
export interface RetrievedLob {
    bytes: Uint8Array;
    /** ホストが申告した文字コード。**こちらで決め打ちしない** */
    ccsid: number;
    /** LOB 全体のバイト長（取得できた量ではない） */
    totalLength: number;
    /** 上限で打ち切ったか */
    truncated: boolean;
}
/**
 * ロケーターから LOB の本体を取る。
 *
 * 1 応答に収まらないことがあるので、**開始オフセットを進めて繰り返す**。
 * 進まなくなったら打ち切る（無限ループにしない）。
 *
 * ## ⚠ ホストは位置も要求量も「文字」で数える
 *
 * `lobStartOffset` / `lobRequestedSize` / 応答の長さ / 総長——**全部が文字単位**
 * （実機で確認。`20260802-lob-multi-segment` の research F1〜F3）。
 * 2 バイト CCSID（UTF-16 / 純 DBCS）では **1 文字 = 2 バイト**なので、
 * ここにバイト数を入れると位置が 2 倍に飛ぶ。
 *
 * だから**ループはホストと同じ単位（文字）で回し、換算は上限（バイト）を当てるときだけ**行う。
 *
 * `opts.startOffset` も**文字**。呼び出し元（`fillLobs`）は常に省略している。
 */
export declare function retrieveLob(conn: DbConnection, locator: number, opts?: {
    maxBytes?: number;
    startOffset?: number;
}): Promise<RetrievedLob>;
/**
 * ロケーターを解放する（`0x1819`）。
 *
 * **後始末なので、失敗しても投げない。** 呼び出し側の目的は既に果たされており、
 * ここで例外にすると「値は取れたのに落ちる」ことになる。原典も同じ
 * （`JDLobLocator.free()` は戻りのエラーを読み捨てる。コメントに
 * `7,-401 signals already free` / `host now has various errors if locator is already freed`）。
 *
 * ただし**黙らせない**——`warn` で残す。既定の sink で消える `debug` にすると、
 * 解放が効いていないことに誰も気づけない（`20260801-sql-lob-failed-state` で踏んだ）。
 *
 * @returns 解放要求が戻りコード 0 で返ったら true
 */
export declare function freeLob(conn: DbConnection, locator: number): Promise<boolean>;
export declare function parseLobLength(value: Uint8Array): number;
//# sourceMappingURL=lob.d.ts.map