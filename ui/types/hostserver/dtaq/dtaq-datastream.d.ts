/**
 * データ待ち行列サーバー（QZHQSSRV / as-dtaq）のデータストリーム。
 *
 * signon 系と同じ 20 バイトヘッダー。
 * **キュー名・ライブラリ名は EBCDIC 10 バイト固定（0x40 詰め）**——
 * IFS のファイル名（UTF-16BE 可変長 LL/CP）とは流儀が違う。
 * エントリ本体は CP=0x5001 の LL/CP、キーは CP=0x5002。データ本体は CCSID 宣言なしの生バイト。
 *
 * 参照: JTOpen(IBM Toolbox for Java) の `DQ*DataStream` クラス群。
 * 配置は research 工程で実機採取して確定させる（宣言テンプレート長からは応答のデータ開始位置を
 * 求められないため。IFS で踏んだ罠）。
 */
import { As400Error } from "@ts5250/base";
import type { CreateOptions, DtaqAttributes, DtaqEntry, ReadOptions } from "./dtaq-types.js";
export type { CreateOptions, DtaqAttributes, DtaqEntry, DtaqType, ReadOptions, SearchOrder } from "./dtaq-types.js";
/** データ待ち行列サーバーのサーバー ID */
export declare const DTAQ_SERVER_ID = 57351;
/** 要求 ID（ReqRep ID） */
export declare const DTAQ_REQ: {
    readonly exchangeAttributes: 0;
    readonly requestAttributes: 1;
    readonly read: 2;
    readonly create: 3;
    readonly delete: 4;
    readonly write: 5;
    readonly clear: 6;
};
/** 応答 ID */
export declare const DTAQ_REPLY: {
    readonly exchangeAttributes: 32768;
    readonly requestAttributes: 32769;
    readonly common: 32770;
    readonly read: 32771;
};
/** 戻りコード（共通応答 0x8002 の offset20） */
export declare const DTAQ_RC: {
    readonly success: 61440;
    readonly commandCheck: 61441;
    /** キー付きでないのにキーを指定した等の不整合 */
    readonly keyMismatch: 61442;
    readonly noData: 61446;
};
/**
 * EBCDIC の固定長フィールドを文字列に戻す（末尾の詰めスペースを落とす）。
 *
 * **デコード後の文字列に対して 0x40 を消そうとしないこと**——EBCDIC の 0x40（スペース）は
 * デコード済み文字列では U+0020 になっており、`\x40` は '@'（U+0040）を指してしまう。
 * それをやると末尾が '@' の値（variant 文字）を取りこぼす。詰めスペースは `trimEnd()` が正しく落とす。
 */
export declare function decodeEbcdic(bytes: Uint8Array): string;
/**
 * 交換属性要求（0x0000）。**接続時に必ず送る**。
 * クライアント版 0x00000001（64K データキュー対応）＋ データストリームレベル 0x0000。
 */
export declare function buildExchangeAttributes(): Uint8Array;
/** 作成要求（0x0003）。全長 100 / TemplateLen 80 */
export declare function buildCreate(opts: CreateOptions): Uint8Array;
/** 削除要求（0x0004）。全長 40 / TemplateLen 20 */
export declare function buildDelete(name: string, library: string): Uint8Array;
/**
 * 送信要求（0x0005）。
 * 非キー: 全長 48 + entryLen / キー付き: 54 + entryLen + keyLen。TemplateLen 22。
 */
export declare function buildWrite(name: string, library: string, entry: Uint8Array, key?: Uint8Array): Uint8Array;
/**
 * 受信要求（0x0002）。
 * 非キー: 全長 48 / キー付き: 54 + keyLen。TemplateLen 28。
 */
export declare function buildRead(opts: ReadOptions): Uint8Array;
/** クリア要求（0x0006）。非キー: 全長 41 / キー付き: 47 + keyLen。TemplateLen 21 */
export declare function buildClear(name: string, library: string, key?: Uint8Array): Uint8Array;
/** 属性取得要求（0x0001）。全長 40 / TemplateLen 20 */
export declare function buildRequestAttributes(name: string, library: string): Uint8Array;
/** 応答の ReqRep ID */
export declare function replyId(frame: Uint8Array): number;
/** 共通応答（0x8002）の戻りコード（offset 20 の 16 ビット） */
export declare function commonReplyRc(frame: Uint8Array): number;
/**
 * 受信正常応答（0x8003）を解いてエントリを返す。
 *
 * 配置は**実機のダンプで確定**（research F2）:
 * 送信者情報 offset 22〜57（36 バイト固定）、エントリは offset 58 から LL/CP（CP=0x5001）。
 * **宣言テンプレート長からは導かない**（IFS で踏んだ罠。20+templateLen と一致するのは
 * 送信者情報が 36 バイト固定であることに依存した偶然に近い）。
 * 送信者情報の先頭が 0x40（スペース）なら「情報なし」として落とす。
 */
export declare function parseReadReply(frame: Uint8Array): DtaqEntry;
/**
 * 属性取得正常応答（0x8001）を解く。
 *
 * 原典（JTOpen `DQQueryReplyDataStream`）の仮定: maxEntryLength@22(4B),
 * saveSender@26(0xF1/0xF0), type@27 の下位 4bit（0=FIFO/1=LIFO/2=KEYED）, keyLength@28(2B)。
 * **実機採取（T9）で確定させる**。原典どおりに書いて壊れたら固定オフセットを差し替える。
 */
export declare function parseAttributesReply(frame: Uint8Array): DtaqAttributes;
/**
 * 共通応答（0x8002）のフレームから CPF などのメッセージ ID を取り出す。
 *
 * **固定オフセットを決め打ちしない**——エラー応答のメッセージ位置は実機未採取なので、
 * フレーム全体を走査して「接頭辞 3 文字（英字）＋数字 4 桁」の EBCDIC 並びを探す。
 * 位置に依存しないぶん、実機のレイアウトが原典と食い違っても壊れない。見つからなければ undefined。
 */
export declare function parseCpfId(frame: Uint8Array): string | undefined;
/**
 * 共通応答（0x8002）の rc と CPF メッセージを、**呼び出し側が区別できる** `As400Error` に写す。
 *
 * まとめて `PROTOCOL_ERROR` にすると server 側で 502（＝上流の通信失敗）に落ち、
 * 「ホストが落ちている」と「指定が間違っている」を利用者が区別できなくなる（IFS の `fileFailure` と同じ理由）。
 * rc=0xF006（データなし）はここに来ない——`read` が undefined に写す。
 */
export declare function dtaqFailure(what: string, frame: Uint8Array): As400Error;
//# sourceMappingURL=dtaq-datastream.d.ts.map