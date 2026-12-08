/**
 * 手動で選べる文字コードの候補。
 *
 * **表を一切引き込まない**——UI（ブラウザ）が選択肢を組み立てるためだけの一覧なので、
 * `codec.js`（DBCS の巨大な表を同梱する）に依存させない。復号・符号化そのものは
 * `ccsid-text.ts` が行う（そちらは表を使う）。
 */
/**
 * 行末の流儀。
 *
 * EBCDIC のストリームファイルは行末に **0x15（復号すると U+0085 NEL）** を使うことがあり、
 * そのまま返すと `<textarea>` でもブラウザでも改行に見えない。
 * 復号時に `\n` へ正規化し、書き戻すときに元へ戻すためにどちらだったかを持ち回る。
 */
export type LineEnding = "lf" | "nel";
/**
 * 手動選択に出す候補。**実機で多い順**に並べる（research F4: 819 が最多、次いで 850・1208）。
 *
 * `writable: false` は「読めるが書けない」＝保存に使えないもの。
 *
 * **850 / 437 は同梱の表で読み書きする**（`TextDecoder` に無い。`oem-tables.ts`）。
 * 実機で 850 タグが付くのはたいてい中身が UTF-8 / ASCII のときで、決定表では
 * 中身の推定が先に当たる——ここに出すのは**本当に CP850 の内容だったとき**に
 * 利用者が選び直せるようにするため。
 */
export declare const TEXT_CCSIDS: readonly {
    ccsid: number;
    label: string;
    writable: boolean;
}[];
/** 表示用の名前。候補に無い CCSID はそのまま番号を返す */
export declare function ccsidLabel(ccsid: number): string;
//# sourceMappingURL=ccsid-catalog.d.ts.map