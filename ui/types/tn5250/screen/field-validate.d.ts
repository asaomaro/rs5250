import type { Codec } from "@ts5250/ebcdic";
import type { InternalField } from "./buffer.js";
import type { DbcsFieldType } from "./types.js";
/** 欄の位置（1 起点）。例外の文言に「どの欄か」を入れるためだけに使う */
export interface FieldAt {
    row: number;
    col: number;
}
/**
 * フィールド入力値の内容検証（FFW シフト種別・DBCS 種別・コードページ許容文字）。
 * 違反は FIELD_TYPE エラー（decisions D4）。長さ検証は呼び出し側で別途行う。
 *
 * **これは実機に無い層。** 実機の端末はシフト種別を**打鍵のときだけ**見て、バッファの中身は
 * そのまま送る（GNU tn5250 の `tn5250_field_valid_char` の呼び出し元は打鍵処理の 1 か所だけ）。
 * ここが要るのは MCP・マクロ・ペーストという**実機に無い入口**を守るため。
 *
 * @param current その欄の**現在値**（ホストが書いた内容）。ここに含まれる文字は違反にしない。
 *   数値欄に `EDTCDE` / `EDTWRD` を書くと `$` `*` `/` `CR` などが**欄の中に入って**来る
 *   （実機で実測。用途 B でも書けて、EDTMSK のような分解は起きない）。
 *   弾いてしまうと**ホスト自身が書いた値を送り返せず、画面ごと送信できなくなる**。
 * @param at その欄の位置（1 起点の行・桁）。**例外の文言に「どの欄か」を入れるためだけに使う。**
 *   `InternalField` は線形アドレスしか持たず、変換に要る `cols` もここには無いので、
 *   呼び出し側（`Session.setField`）が `ScreenBuffer.rowColOf()` で作って渡す。
 *   **省略してよい**（位置を省いた文言になる。既存の呼び出しを壊さないため）。
 */
export declare function validateFieldContent(value: string, field: InternalField, codec: Codec, current?: string, at?: FieldAt): void;
/**
 * **DBCS しか入らない欄か**（`only`＝0x8200 の J 型 / `pure`＝0x8220）。
 * `open` / `either` は SBCS も通す。web-ui の打鍵時検査（`fieldValidate.ts`）も同じ判定を使う。
 */
export declare function isDbcsOnly(dbcsType: DbcsFieldType | undefined): boolean;
/**
 * **自己点検欄の検算**（DDS の `CHECK(M10)` / `CHECK(M11)`。FCW 0xB1A0 / 0xB140）。
 *
 * ACS `Field5250.checkModulusField()` / `modulusCheck()` をそのまま写した:
 * - **末尾 1 桁がチェック・ディジット**。残りを右から重み付けして合計する
 * - `mod10`: 重みは右端から 1,2 の交互。2 倍した桁が 10 以上なら 9 を引く（Luhn と同じ）
 * - `mod11`: 重みは右端から 2,3,4,5,6,7 の繰り返し（7 の次は 2 へ戻る）
 * - 合計 % 法 が 0 ならチェック・ディジットも 0 のとき合格、
 *   0 でなければ「余り + チェック・ディジット == 法」のとき合格
 * - **全桁が 0（または空）なら検査しない**（ACS も全桁を OR して下位 4 ビットが 0 なら素通し）
 *
 * 桁の値は ACS と同じく**文字コードの下位 4 ビット**で取る（EBCDIC の `F0`〜`F9` でも
 * ASCII の `30`〜`39` でも同じ値になる）。9 を超えたものは 0 として数える。
 *
 * **ホストはこれを検証しない。** 端末が止めなければ誤入力がそのまま通る
 * （`MANDATORY_ENTER` / `MANDATORY_FILL` と同じ性質）。
 */
export declare function selfCheckDigitOk(value: string, kind: "mod10" | "mod11"): boolean;
//# sourceMappingURL=field-validate.d.ts.map