import { type Codec } from "@ts5250/ebcdic";
import type { CommandConnection } from "../command/command-connection.js";
import type { ProgramParameter } from "../command/command-datastream.js";
/** CCSID 37 の EBCDIC で固定長・空白詰め */
export declare function padEbcdic(text: string, length: number): Uint8Array;
/** EBCDIC の断片を文字列にする（末尾の空白は落とす）。codec 省略時は CCSID 37 */
export declare function readEbcdic(data: Uint8Array, at: number, length: number, with_?: Codec): string;
/**
 * ホストサーバージョブの CCSID に対応するコーデック。
 *
 * **リストが返す文字は CCSID 37 ではなくジョブの CCSID で入っている。** 日本語機では
 * ユーザーの説明などが DBCS（SO/SI ＋ 2 バイト）で返るので、37 で読むと 1 バイトずつ
 * ラテン文字に化ける（実機のユーザー一覧で「ä[äbäýäþ」のように出た）。
 * 未対応の CCSID なら 37 のまま——読めない値で落とすより従来どおり出す方が害が小さい。
 */
export declare function codecOf(conn: CommandConnection): Codec;
/** 4 バイト整数 */
export declare function int32(value: number): Uint8Array;
/** バイト列を連結する */
export declare function concatBytes(parts: readonly Uint8Array[]): Uint8Array;
/** リスト情報（80 バイト）の解釈 */
export interface ListInfo {
    /**
     * **構築されたリストの件数**＝`min(要求件数, 実際の一致件数)`。
     * 「条件に一致した総件数」**ではない**——要求件数がリストの構築量そのものを決めるため、
     * 要求件数で頭打ちになる（QGYOLSPL に対する実測。`spool/spool-list.ts` の LIST_INFO 参照）。
     * よって**打ち切り判定に使ってはいけない**（常に `total == returned` になり偽陰性になる）。
     */
    total: number;
    /** 今回返ってきた件数 */
    returned: number;
    /** 1 レコードのバイト数 */
    recordLength: number;
}
export declare function parseListInfo(data: Uint8Array): ListInfo;
/**
 * オープンリスト API を呼び、レコードを切り出す。
 *
 * @param decode 1 レコードを解釈する関数
 */
export declare function callOpenList<T>(conn: CommandConnection, program: string, library: string, params: readonly ProgramParameter[], opts: {
    receiveIndex: number;
    listInfoIndex: number;
    decode: (record: Uint8Array, textCodec: Codec) => T;
    /** 空レコードで打ち切るか（既定 true）。0 埋めの余白を件数に数えないため */
    stopAtEmpty?: boolean;
}): Promise<T[]>;
//# sourceMappingURL=openlist.d.ts.map