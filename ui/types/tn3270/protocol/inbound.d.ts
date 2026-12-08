import type { Screen3270 } from "../screen/buffer.js";
import { type QueryRequest } from "./query-reply.js";
/**
 * ホスト → 端末のデータストリームを `Screen3270` に適用する。
 *
 * **状態を持たない**（design D9）。状態は `Screen3270` とセッションだけが持つ。
 * パーサに状態を持たせると trace の replay と実接続で挙動が分かれる余地ができるので、
 * ここは「バッファを受け取って書き換えるだけ」に留める——**replay がそのまま単体テストになる**。
 *
 * コマンド・オーダーのコードはすべて実測で確定した（`protocol/constants.ts` 参照）。
 */
/** ホストが応答を求めてきたときの種別（応答の生成は `outbound.ts` = subtask 03） */
export type ReadRequest = "read-buffer" | "read-modified" | "read-modified-all" | null;
export interface UnknownItem {
    kind: "command" | "order" | "structured-field";
    byte: number;
    offset: number;
}
export interface InboundResult {
    /** WCC の restore。**キーボードのロックが解ける**（セッションの状態機械が使う） */
    keyboardRestored: boolean;
    /** WCC の resetMDT */
    resetMdt: boolean;
    alarm: boolean;
    /** ホストが応答を求めた場合 */
    read: ReadRequest;
    /** 構造化フィールドの要求（Query）。**応答しないとホストが画面を出さない** */
    structuredField?: QueryRequest;
    /** 未知のコマンド／オーダー。**落とさずに記録する**（spec のエラー処理） */
    unknown: UnknownItem[];
    /**
     * **応答モードの指定**（`Set Reply Mode`）。受け取ったらセッションが覚える。
     * `types` は文字モードで載せる属性の種類（ホストが並べてくる）。
     */
    replyMode?: {
        mode: number;
        types: number[];
    };
    /**
     * **応答モードを既定へ戻す合図。**
     *
     * 条件は 2 つ揃ったときだけ——**`Erase/Write` 系**であり、かつ
     * **WCC のリセットビット（0x40）が立っている**こと。
     * 「`Erase/Write` なら戻る」と思って書いたら s3270 と食い違った
     * （`WCC.RESTORE` だけの `Erase/Write` では戻らない）。
     */
    resetReplyMode?: boolean;
}
export interface InboundOptions {
    /**
     * **DBCS のセッションか**（CCSID 930 / 939 など）。
     *
     * 立っているときだけ、書き込みの後に DBCS の後始末をする（`normalizeDbcs`）。
     * x3270 も同じ作りで、SBCS のコードページでは DBCS の対を一切作らない。
     */
    dbcs?: boolean;
}
export declare function applyInbound(screen: Screen3270, record: Uint8Array, opts?: InboundOptions): InboundResult;
//# sourceMappingURL=inbound.d.ts.map