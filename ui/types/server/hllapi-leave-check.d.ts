/**
 * **欄を出るキー（Tab・Backtab・Home）と AID の前の検査**——ACS `PS5250.moveCursorWithMandFillCheck`・`processAIDCode`。
 *
 * AID の前は、カーソル下の欄の MF → 自己点検、画面が変更済みなら ME（CA キーを除く）を見る（`fieldViolation`・`mandatoryEnterViolation`。
 * `20260928-hllapi-aid-checks`。実機の ACS のコアで 9 場合を測ってある——`scripts/acs-probe/mandatory-me-mf.txt`）。
 *
 * ACS は Tab・Backtab・Home（ホーム位置でないとき）で行き先を決めたあと、**出る欄と行き先の欄が違えば**
 * 出る欄を MF（必須埋め）→ 自己点検の順に見て、違反ならカーソルを出る欄の先頭へ戻してエラー 20 / 21 で止まる。
 * 実機の ACS のコアでも、MF 欄に `AB` を打って Tab・欄頭からの Backtab・Home でどれも欄頭・入力禁止になり、
 * Tab の後ろに続けた字は入らなかった。欄の途中からの Backtab（同じ欄の先頭へ戻るだけ）は止まらない
 * （`scripts/acs-probe/hllapi-tab-mandatory.txt`。`20260927-hllapi-tab-mandatory`）。
 *
 * 判定の意味はペイン（`packages/web-ui/src/composables/mandatoryCheck.ts`）とそろえる——同じ画面で HLLAPI とペインの
 * 結果が食い違わないように（差は非表示欄と符号の桁。下の各所に書いた）。**空白を空とみなす**のもペインと同じ近似（ACS はヌルだけを空とみなすが、HLLAPI の書き込みは
 * 欄を空白で埋めるので、ヌルでは判定できない）。web-ui は未送信の編集を前提にしていてサーバーから使えないので、
 * スナップショットだけで判定する版をここに置く（HLLAPI の書き込みは core に即時に入る）。
 */
import type { Field, ScreenSnapshot } from "@ts5250/tn5250";
/**
 * `from` の欄を出て `to` へ動くとき、止めるべき違反があればその（出る）欄を返す。
 * `from` / `to` は 1 起点の PS 位置。**同じ欄の中の移動は見ない**（ACS も `getField(元) != getField(行き先)` のときだけ）。
 */
export declare function leaveViolation(snapshot: ScreenSnapshot, from: number, to: number): Field | undefined;
/**
 * 欄 1 つの MF → 自己点検（ACS `checkMandatoryFillField` → `checkModulusField`）。違反なら true。保護欄は見ない。
 */
export declare function fieldViolation(snapshot: ScreenSnapshot, here: Field): boolean;
/** MF だけの違反（AID の前の検査で、ACS の順〔MF → 0x20 → 自己点検〕に並べるため。保護欄・非表示欄は `fieldViolation` と同じく見ない） */
export declare function mandatoryFillOnly(snapshot: ScreenSnapshot, here: Field): boolean;
/**
 * **ME（必須入力）の違反**（ACS `FFT5250.checkMandatoryFieldCheck`）: 画面が変更済み（ACS の `masterMDT`。ペインと同じく「どこかの欄に MDT」で近似）のとき、
 * MDT の無い ME の欄のうち最初のもの（欄の表の順＝番号の順）。保護欄は見ない。**内容ではなく MDT**——打ってから消した欄は通る
 */
export declare function mandatoryEnterViolation(snapshot: ScreenSnapshot): Field | undefined;
//# sourceMappingURL=hllapi-leave-check.d.ts.map