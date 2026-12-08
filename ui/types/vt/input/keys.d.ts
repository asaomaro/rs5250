import { type VtEncoding } from "../text/codec.js";
import type { VtModes } from "../screen/modes.js";
/**
 * **打鍵をホストへ送るバイト列に落とす。**
 *
 * ブロックモード（5250 / 3270）と違い、VT では**押した瞬間に送る**。画面が変わるのは
 * ホストがエコーを返してきたときで、クライアントは自分で画面を書かない。
 *
 * ここは**純関数**にしてある——現在のモードを引数で受け取り、状態を持たない。
 * `DECCKM` / `DECKPAM` / `2004` の分岐はテストで固定したい部分そのものなので、
 * セッションの中に埋めない。
 */
/** 名前つきのキー。ここに無いものは `text` として渡す */
export type VtKeyName = "Enter" | "Tab" | "Backspace" | "Escape" | "Delete" | "Insert" | "ArrowUp" | "ArrowDown" | "ArrowRight" | "ArrowLeft" | "Home" | "End" | "PageUp" | "PageDown" | "F1" | "F2" | "F3" | "F4" | "F5" | "F6" | "F7" | "F8" | "F9" | "F10" | "F11" | "F12" | "F13" | "F14" | "F15" | "F16" | "F17" | "F18" | "F19" | "F20" | "KeypadEnter" | "Keypad0" | "Keypad1" | "Keypad2" | "Keypad3" | "Keypad4" | "Keypad5" | "Keypad6" | "Keypad7" | "Keypad8" | "Keypad9" | "KeypadPlus" | "KeypadMinus" | "KeypadMultiply" | "KeypadDivide" | "KeypadDecimal";
export interface VtKeyEvent {
    /** 名前つきのキー（`ArrowUp` など）。文字を打つときは省いて `text` を使う */
    key?: VtKeyName;
    /** 打った文字（1 文字とは限らない——IME の確定でまとめて来る） */
    text?: string;
    ctrl?: boolean;
    alt?: boolean;
    shift?: boolean;
    /** `Backspace` が `DEL`(0x7f) ではなく `BS`(0x08) を送る端末に合わせる */
    backspaceSendsBackspace?: boolean;
}
/**
 * 打鍵 → バイト列。**送るものが無ければ空配列**を返す（未対応キーで例外にしない）。
 */
export declare function encodeKey(e: VtKeyEvent, modes: VtModes, encoding?: VtEncoding): Uint8Array;
/**
 * 貼り付け。`?2004` が有効なら `ESC[200~` … `ESC[201~` で包む。
 *
 * **包むと、貼った内容がシェルの補完やエディタの自動字下げに食われない**——
 * これが bracketed paste の目的。`\r\n` は `\r` に寄せる（端末は CR を Enter として扱う）。
 */
export declare function encodePaste(text: string, modes: VtModes, encoding?: VtEncoding): Uint8Array;
/** マウスのボタン */
export type VtMouseButton = "left" | "middle" | "right" | "wheelUp" | "wheelDown";
export interface VtMouseEvent {
    button: VtMouseButton;
    /** 0 起点 */
    row: number;
    col: number;
    kind: "down" | "up" | "move";
    ctrl?: boolean;
    alt?: boolean;
    shift?: boolean;
}
/**
 * マウス報告。**`?1006`（SGR 拡張）を主に使う**——旧来の x10 形式は座標を
 * `32 + n` の 1 バイトで送るので **223 桁までしか表せない**。
 *
 * 送るべきでないとき（`mouse: "off"`、`click` 中の移動など）は空を返す。
 */
export declare function encodeMouse(e: VtMouseEvent, modes: VtModes): Uint8Array;
//# sourceMappingURL=keys.d.ts.map