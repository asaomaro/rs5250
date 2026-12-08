import type { VtColor, VtSnapshot } from "@ts5250/vt";
/**
 * **VT の画面をブラウザへ渡す形に畳む。**
 *
 * VT は 1 打鍵ごとにホストがエコーを返す。素直に全画面（24x80＝1,920 セル）を毎回流すと、
 * **入力しているだけで秒間何十回も全画面が飛ぶ**。ここで 3 つ削る（spec D3）。
 *
 * 1. **変わった行だけ**送る（`row` つきの疎な配列）
 * 2. **見た目は palette に括る**——1 メッセージで使う `VtStyle` を配列にし、run は添字で指す
 * 3. **同じ見た目の連なりをまとめる**（run-length）。行末の空白は落とす
 *
 * さらに **全角の継続セルは送らない**——等幅フォントなら全角そのものが 2 桁を占めるので、
 * 送ると 1 桁ぶん余計にずれる。
 */
/** 見た目。**既定値は省く**（大半のセルは既定なので、これだけで送る量が大きく減る） */
export interface WsVtStyle {
    fg?: VtColor;
    bg?: VtColor;
    bold?: true;
    dim?: true;
    italic?: true;
    underline?: true;
    blink?: true;
    reverse?: true;
    hidden?: true;
    strike?: true;
}
/** 同じ見た目が続く一区切り。`col` は 0 起点の桁 */
export interface WsVtRun {
    col: number;
    text: string;
    /** `styles` の添字。既定の見た目なら省略 */
    s?: number;
}
/** 変わった 1 行 */
export interface WsVtLine {
    row: number;
    runs: WsVtRun[];
}
export interface WsVtFrame {
    rows: number;
    cols: number;
    cursor: {
        row: number;
        col: number;
        visible: boolean;
    };
    alternate: boolean;
    title: string;
    /** この通で使う見た目の一覧（run の `s` が指す） */
    styles: WsVtStyle[];
    /** 変わった行だけ。**空なら画面は変わっていない** */
    lines: WsVtLine[];
    /** 主画面から新しく流れ出た行（前回からの増分） */
    scrollback?: WsVtRun[][];
    /** スクロールバックの古い方が捨てられた本数（上限に達したとき） */
    scrollbackDropped?: number;
    /**
     * ホストが `ECHO` を握ったか＝文字モードが成立しているか。**変わったときだけ載る。**
     *
     * `vt-opened` の時点ではまだ交渉が終わっていないことがある——実ブラウザ検証で
     * 「エコーを返していません」の案内が出たまま残った。**画面に出す値は追随させる。**
     */
    hostEchoes?: boolean;
}
/**
 * **前回送った内容を覚えていて差分を作る。** 接続 1 本につき 1 つ持つ。
 *
 * 覚えるのは「行ごとの署名」だけ——セルを丸ごと持つと画面 2 枚ぶんのメモリを食う。
 */
export declare class VtFrameBuilder {
    private prevLines;
    private prevScrollback;
    private prevTotal;
    private prevMeta;
    /**
     * 差分を作る。**変化が無ければ `undefined`** を返す（送らない）。
     * `full` を立てると全行を出す（開いた直後・再購読のとき）。
     */
    build(snap: VtSnapshot, full?: boolean): WsVtFrame | undefined;
    /** 再購読・リサイズのあとに全行を作り直させる */
    reset(): void;
}
//# sourceMappingURL=vt-wire.d.ts.map