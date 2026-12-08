import type { Field } from "../screen/types.js";
/**
 * **送信前の必須検証**（FFW の `MANDATORY_ENTER` 0x0008 / `MANDATORY_FILL` 0x0007 と自己点検）。
 *
 * ホストはこれを検証しない——実機で `CHECK(ME)` 欄を空・`CHECK(MF)` 欄を部分入力のまま
 * Enter を送ったところ、RPG が値をそのまま受け取った（`scripts/research-ffw.mjs` の実験 A）。
 * **端末が止めなければ誰も止めない。**
 *
 * **いつ・何で判定するかは ACS に合わせる**（`20260921-mandatory-check-acs`。実機の ACS で 9 通りを測った）:
 * ME は全 AID（CA キーを除く）で・MDT で・画面が変更済みのときだけ、MF と自己点検はカーソル下の欄だけを
 * AID のときと欄を出るときに見る。~~Enter のときだけ・全欄を内容で判定する（`20260729-ffw-behavior-bits` D1）~~
 * は破棄した。
 *
 * `ScreenGrid.vue` ではなくここに置くのは、判定が純関数で単体テストできるため
 * （コンポーネントに埋めると「空振りしていないか」を確かめる手段が無くなる）。
 */
export type MandatoryViolation = "mandatory-enter" | "mandatory-fill" | "self-check" | "field-exit-required";
export interface MandatoryFinding {
    field: Field;
    reason: MandatoryViolation;
}
/**
 * **MF（必須埋め）の違反か**（ACS `Field5250.checkMandatoryFillField`）。
 * MF 欄で MDT があり、**満杯でも空でもない**（部分入力）とき。空を弾くのは ME の役目で別の指定。
 * 空の判定は従来どおり空白も空とみなす（ACS はヌルだけを空とみなす。空白だけ打った欄の差は未確認）。
 */
export declare function mandatoryFillViolated(f: Field, edits: ReadonlyMap<number, string>, fields?: readonly Field[]): boolean;
/**
 * **自己点検（CHECK(M10)/CHECK(M11)）の違反か**（ACS `Field5250.checkModulusField`。MDT は見ない）。
 * **非表示欄で未編集のものは見ない**（snapshot は値を持たないので判定できない。分からないものは弾かない）。
 */
export declare function selfCheckViolated(f: Field, edits: ReadonlyMap<number, string>): boolean;
/**
 * **1 つの欄の検査**（MF → 自己点検の順）。AID のときは**カーソル下の欄**に、**欄を出るとき**は出る欄に掛ける
 * （ACS `PS5250.processAIDCode` / `moveCursorWithMandFillCheck`。実機でも、カーソルの無い欄の部分入力は
 * Enter で送れ、Tab で出ようとすると止まった。research F2 の場合 6・7）。
 */
export declare function findFieldViolation(f: Field | undefined, edits: ReadonlyMap<number, string>, fields?: readonly Field[]): MandatoryFinding | undefined;
/**
 * **Field Exit・Field± で欄を出る前の検査**（ACS `PS5250.processFieldPlusMinusAndExit`。`20260921-field-exit-checks`）。
 * ACS はこの順に見て、引っかかれば**値を変えずに**止まる（消去・右寄せ・欄の移動をしない）:
 * 1. 入力不可（DDS の `I`）の欄 → エラー 4（0004）
 * 2. ME の欄で、カーソルが欄の先頭か MDT が無い → エラー 33（0x21）。**打ってあっても先頭で押せば止まる**
 * 3. MF の欄で MDT があり、カーソルが先頭でなく、満杯でも空でもない → 欄の先頭へ戻してエラー 20（0x14）。符号付き数値の MF は見ない
 * （Field− の欄の種類の検査（0x16）は呼び出し側）。実機の ACS のコアで ME・入力不可を測った（`scripts/acs-probe/field-exit-checks.txt`）
 */
export type ExitRejection = "kbd-inhibited" | "mandatory-enter" | "mandatory-fill";
export declare function fieldExitRejection(f: Field, edits: ReadonlyMap<number, string>, caretAtStart: boolean, fields?: readonly Field[]): ExitRejection | undefined;
/**
 * **ME（必須入力）の違反**（ACS `FFT5250.checkMandatoryFieldCheck`）。画面順で最初のものを返す。
 *
 * - **内容ではなく MDT で判定する**——打ってから消した欄（MDT あり・空）は通る（実機の場合 8）
 * - **画面のどこも変更していなければ見ない**（ACS の `masterMDT`。実機の場合 1: 未変更の Enter は送れた）
 * - CA キー（SOH の申告）では呼ばないこと（呼び出し側の `sendKey` が決める）
 */
export declare function findMandatoryEnterViolation(fields: readonly Field[], edits: ReadonlyMap<number, string>): MandatoryFinding | undefined;
/**
 * **欄を出ないまま AID を押せない欄か**（ACS のエラー 0020。`20260921-aid-without-field-exit`）。
 *
 * ACS `PS5250.processAIDCode` は、カーソル下の欄が**符号付き数値・CHECK(RZ)・CHECK(RB)** で、
 * 打ったあと欄を出ていなければ送らない。**自動 Enter 欄は除く**（満杯で自分から Enter を送るため）。
 * 右寄せは端末の仕事なので、出ずに送ると**左詰めのまま**ホストへ届く（実機で `12    `。research F2）。
 */
export declare function needsFieldExit(f: Field): boolean;
/**
 * **Field Exit が必須の欄か**（ACS `Field5250.isFieldExitRequired`。`20260921-field-exit-required-types`）。
 *
 * FFW の FER ビットだけでなく、**右寄せ（CHECK(RZ)/(RB)）と符号付き数値**も Field Exit 必須として扱う。
 * 満杯になっても次の欄へ自動送りせず（自動 Enter もしない）、欄に留まる。実機の ACS でも、RZ 欄を満杯まで
 * 打つとカーソルは欄の最終桁に留まった（`20260921-aid-without-field-exit` research F2 の場合 10）。
 */
export declare function isFieldExitRequired(f: Field): boolean;
//# sourceMappingURL=mandatoryCheck.d.ts.map