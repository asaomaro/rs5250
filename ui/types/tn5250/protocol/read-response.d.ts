import { type Codec } from "@ts5250/ebcdic";
import type { ScreenBuffer } from "../screen/buffer.js";
import { type RecordHeaderFlags } from "./gds.js";
/**
 * **欄データの加工の種類**（ACS `DS5250.sendAll` の枝。`20260927-read-alt-raw`）。
 * - `"mdt"`（0x52）: 末尾の NUL を落とし、途中の NUL は空白（0x40）にし、符号付き数値の符号を畳む
 * - `"alt"`（0x82・0x83）: 末尾の NUL を落とすだけ。途中の NUL（0x00）も符号の桁もそのまま送る
 *
 * **どちらも末尾の実空白（ホストが書いた 0x40・打った空白）は送る**——落とすのは NUL だけ。
 * 実機の ACS のコア（`scripts/acs-probe/read-alt.txt`）: 欄 `AB C`＋実空白 6 は 0x52・0x82・0x83 のどれでも 10 バイト、
 * `A` NUL `B`＋NUL 7 は 0x52 で `c1 40 c2`・ALT で `c1 00 c2`、符号付き `  012-` は 0x52 で `40 40 f0 f1 d2`・ALT で `40 40 f0 f1 f2 60`
 */
export type FieldDataForm = "mdt" | "alt";
/**
 * **欄データを載せない AID**（ACS `DS5250.sendAid`。`20260921-home-record-backspace`）。
 * Clear・Help・Print・Record Backspace・PA1〜PA3 は**カーソルと AID だけ**を送る——待たされている Read の種類にも、
 * MDT の立った欄の有無にもよらない（PA1〜PA3 は実機の ACS のコアでも `07 0c 6c` などの 3 バイト。`20260927-key-edit-rest`）。
 * 実機で ACS のワイヤを採った: コマンド行に `ABC` を打って Help → `… 03 14 0a f3` の 13 バイト（欄データ無し）。
 * ~~以前は他の AID と同じく MDT の欄を載せていた~~（台帳「Clear / Help / Print / PA で欄データを送る」）。
 */
export declare const NO_DATA_AIDS: ReadonlySet<number>;
/**
 * Read MDT Fields 応答（クライアント → ホスト）を構築する。
 * 形式: カーソル行(1) 桁(1) + AID(1) + [SBA(行,桁) + フィールドデータ(EBCDIC)]*（MDT の立つフィールドのみ・画面順）
 * 送信時の再エンコードはここで行う（design: 画面は Unicode 保持・送信時変換）。
 */
export declare function buildReadMdtResponse(buf: ScreenBuffer, codec: Codec, aid: number, cursor?: {
    row: number;
    col: number;
}): {
    record: Uint8Array;
    substituted: number;
};
/**
 * **READ MDT FIELDS ALT（0x82）応答。** 形は 0x52 と同じ（利用者の AID を待ち、MDT の立った欄を SBA ＋ 値で並べる）で、
 * 違うのは**欄データを加工しない**ことだけ（`FieldDataForm` の `"alt"`。`20260927-read-alt-raw`）
 */
export declare function buildReadMdtAltResponse(buf: ScreenBuffer, codec: Codec, aid: number, cursor?: {
    row: number;
    col: number;
}): {
    record: Uint8Array;
    substituted: number;
};
/**
 * **READ MDT IMMEDIATE ALT（0x83）応答。**
 *
 * `0x72` と同じく**利用者を待たずに即送信**し、**AID は 0**。違うのは**欄の選び方**——
 * 名前どおり **MDT の立った欄だけ**を送る（`0x72` は全ての欄）。
 *
 * ## なぜ実装したか（2026-08-22）
 *
 * ~~2 実装で扱いが割れているので入れない~~ ← **実機で測ったら固まった。**
 *
 * IBM の DSM API `QsnReadMDTImmAlt`（`QSYSINC/H(QSNAPI)`）で実機から発行させると:
 *
 * ```
 * 受信  12B  04 83        ← パラメータ無し
 * 送信  （無し）           ← 当方は返していなかった
 * 結果  こちらは応答待ちで時間切れ／ホスト側は QsnReadMDTImmAlt から戻ってこない
 * ```
 *
 * **返さないとホストが待つ**——backlog `datastream-commands.md` が存在する理由そのもの
 * （「捨てた後ろに READ があると入力待ちに入り、利用者には『待機中』としか見えない」）。
 *
 * ## 中身の根拠
 *
 * tn5250j `ScreenFields.readFormatTable` が `CMD_READ_MDT_IMMEDIATE_ALT` を
 * `masterMDT` の門番 ＋ `sf.mdt` の絞り込みで送る。欄の選び方は `buildReadMdtResponse` に AID 0 を渡したものと同じ
 * （門番は「MDT の立った欄が 0 個なら何も送らない」に畳める）。~~`buildReadMdtResponse` に AID 0 を渡したものと同値~~ ——
 * **欄データの加工は違う**: ALT なので NUL も符号の桁もそのまま送る（`FieldDataForm` の `"alt"`。ACS `DS5250.sendAll` の case 131。`20260927-read-alt-raw`）。
 *
 * tn5250(C) は `0x83` を無視するが、**無視すると固まる**ことが実機で分かった以上、
 * 「2 実装が一致した点だけ」の原則より**実測を採る**。
 */
export declare function buildReadMdtImmediateAltResponse(buf: ScreenBuffer, codec: Codec, cursor?: {
    row: number;
    col: number;
}): {
    record: Uint8Array;
    substituted: number;
};
/**
 * **READ INPUT FIELDS（0x42）応答。** 形式は `buildFlatFieldResponse` の JSDoc を参照。
 * `0x72` と違い**利用者が押した鍵の AID を載せる**（原典も `aidcode != 0` を assert する）。
 */
export declare function buildReadInputFieldsResponse(buf: ScreenBuffer, codec: Codec, aid: number, cursor?: {
    row: number;
    col: number;
}): {
    record: Uint8Array;
    substituted: number;
};
/**
 * **READ IMMEDIATE（0x72）応答。** 形式は `buildFlatFieldResponse` の JSDoc を参照。
 * **AID は 0**（利用者が押した鍵ではなく、ホストが「いま送れ」と言っているだけ）。
 */
export declare function buildReadImmediateResponse(buf: ScreenBuffer, codec: Codec, cursor?: {
    row: number;
    col: number;
}): {
    record: Uint8Array;
    substituted: number;
};
/**
 * **欄の値を送るときのバイト数**（`writeValue` と同じ符号化）。純 DBCS の欄（G）は SO/SI を数えない。
 * `Session.setField` の長さ検査と送信（`buildFieldResponse`）が同じ数え方をするための入口（`20260921-g-field-sosi` の独立点検 A-M1）
 */
export declare function encodedFieldLength(value: string, codec: Codec, pure: boolean): number;
/**
 * ヘッダフラグのレコード（SysReq=SRQ / Attn=ATN）。opcode NO_OP。
 * （tn5250 handle_aidkey の SysReq/Attn 送信と一致）。
 *
 * `data` は **SysReq のシステム要求行に打たれた文字列**（EBCDIC）を載せるためにある。
 * Attn とデータ無し SysReq は従来どおり空で送る（tn5250j `tnvt#systemRequest(String)` は
 * `writeGDS(4, 0, ebcdic(str))`＝flag1 に SRQ・opcode NO-OP・データに文字列、という同じ形）。
 */
export declare function buildFlagRecord(flags: Partial<RecordHeaderFlags>, data?: Uint8Array): Uint8Array;
/**
 * Cancel Invite（ホストが送ってくる opcode 0x0A）への返事。**同じ opcode を** フラグ 0・データ無しで返す。
 *
 * ホストは Attn / SysReq を受けると invite を取り消し、この返事が来るまで**次のデータを送らない**。
 * 返さないとホストが止まり、画面が変わらずキーボードもロックしたままになる
 * （実機で対照実験済み。返さない場合、次の AID を送った時点で 1 手遅れて出てくる）。
 * tn5250j `tnvt#cancelInvite` の `writeGDS(0, 10, null)` と同じバイト列。
 */
export declare function buildCancelInviteAck(): Uint8Array;
//# sourceMappingURL=read-response.d.ts.map