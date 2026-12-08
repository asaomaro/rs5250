/**
 * **East Asian Width による全角判定。**
 *
 * 5250 の DBCS は 2 桁を占める。桁を数える側（入力欄の桁送り・貼り付け・列ビュー）と
 * 描く側（web-ui のセル、配布 HTML の箱）が**同じ判定を使う**必要があり、
 * 表を 2 つ持つとどちらかがずれる。私用領域の扱いを含めてここ 1 箇所に閉じ込める
 * （同じ取り違えを 3 度繰り返した経緯があるため。web-ui の `fieldValidate` から移設）。
 *
 * 表も I/O も引き込まない純関数なので、ブラウザ入口（`browser.ts`）からも出す。
 */
/** その 1 文字がフォントに依らず 2 桁幅で描かれるか（描画側の幅保証の要否判定に使う）。 */
export declare function isCertainWideGlyph(ch: string): boolean;
/** 全角判定（East Asian Width の Wide/Fullwidth/Ambiguous ＋私用外字。DBCS 相当の判別に使う）。 */
export declare function isFullWidth(ch: string): boolean;
//# sourceMappingURL=east-asian-width.d.ts.map