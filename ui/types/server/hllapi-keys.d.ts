/**
 * HLLAPI の ASCII ニーモニック（`@` 接頭辞）を解析する——**純関数だけ**。
 *
 * 出典は **SunLink SNA 3270 9.1 EHLLAPI Programmer's Manual** の 3.5 ASCII Mnemonics
 * （`20260803-hllapi-bridge` の research F4 で PDF を直読み）。
 *
 * ## 5250 に無いキーは黙って捨てない
 *
 * ニーモニックの表は **3270 由来**で、**5250 に写せないキー**が含まれる。ts5250 の AID キーは
 * `Enter` / `F1`〜`F24` / `PageUp` / `PageDown` / `Clear` / `Help` / `Print` / `RecordBackspace` / `PA1`〜`PA3` / `SysReq` / `Attn` / `TestRequest`
 * （`mcp-tools.ts` の `AID_KEYS`。~~`PA1`〜`PA3`（`@x`/`@y`/`@z`）は 5250 に存在しない~~——5250 にも AID 0x6C・0x6E・0x6B がある。`20260927-key-edit-rest`）。
 *
 * **写せないものは `unsupported` として返し、呼び出し側が `HRC.UNDEFINED_COMBINATION`(20) で断る。**
 * 黙って無視すると「送ったつもりで送られていない」になり、自動化の失敗として最悪の形。
 */
/** 解析した 1 要素 */
export type KeyStroke =
/** 普通の文字（そのまま入力する） */
{
    kind: "text";
    text: string;
}
/** AID キー（ホストへ送る） */
 | {
    kind: "aid";
    key: AidKey;
}
/** 画面内の移動・編集（ホストへ送らない。こちら側で処理する） */
 | {
    kind: "local";
    action: LocalAction;
}
/** 写せないニーモニック（`rc=20` で断る） */
 | {
    kind: "unsupported";
    mnemonic: string;
};
/** ts5250 が受け付ける AID キー（`mcp-tools.ts` の `AID_KEYS` と一致させる） */
export type AidKey = "Enter" | "F1" | "F2" | "F3" | "F4" | "F5" | "F6" | "F7" | "F8" | "F9" | "F10" | "F11" | "F12" | "F13" | "F14" | "F15" | "F16" | "F17" | "F18" | "F19" | "F20" | "F21" | "F22" | "F23" | "F24" | "PageUp" | "PageDown" | "Clear" | "Help" | "Print" | "RecordBackspace" | "PA1" | "PA2" | "PA3" | "SysReq" | "Attn" | "TestRequest";
/** ホストへ送らない操作 */
export type LocalAction = "tab" | "backtab" | "home" | "up" | "down" | "left" | "right" | "eraseEof" | "eraseInput" | "delete" | "backspace" | "newline" | "reset";
/**
 * ニーモニック列を解析する。
 *
 * `"ABC@E"` → text("ABC") ＋ aid(Enter)。**普通の文字はそのまま**。
 * `"@@"` は文字の `@`（表 3-3）。
 *
 * **知らないニーモニックは `unsupported` として残す**（捨てない）。
 */
export declare function parseMnemonics(input: string): KeyStroke[];
/** 解析結果に写せないものが含まれるか（`rc=20` の判定） */
export declare function hasUnsupported(strokes: readonly KeyStroke[]): boolean;
//# sourceMappingURL=hllapi-keys.d.ts.map