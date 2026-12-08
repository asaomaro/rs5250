import type { VtParam } from "../protocol/parser.js";
import { type VtStyle } from "./types.js";
/**
 * **`SGR`（見た目の指定）を 1 つの `VtStyle` に畳む。**
 *
 * `SGR` は 1 つの列に複数の指定が並ぶ（`ESC[1;31;4m`）。ここは純関数で、
 * 「今の見た目」＋「パラメータ列」→「新しい見た目」を返す。
 *
 * ## 落とし穴
 *
 * - **個別解除を実装する。** `22`(太字/淡色) `23`(斜体) `24`(下線) `25`(点滅) `27`(反転)
 *   `28`(隠蔽) `29`(取り消し線)。実機の `vi` が `27m 23m 29m` を並べて出してくる
 *   （research 2.1）ので、`0` の全解除だけでは足りない
 * - **`38` / `48` の引数はセミコロン形とコロン形の両方がある。**
 *   `38;5;n` / `38;2;r;g;b`（旧来）と `38:5:n` / `38:2::r:g:b`（ITU T.416 由来）。
 *   コロン形はパーサが配列にして渡してくる
 * - **明色（90-97 / 100-107）は 8-15 の indexed に写す。** `bold` と混ぜない
 *   （`SGR 1` は太字であって色ではない。混ぜると太字を消したときに色まで戻る）
 */
export declare function applySgr(style: VtStyle, params: readonly VtParam[]): VtStyle;
//# sourceMappingURL=sgr.d.ts.map