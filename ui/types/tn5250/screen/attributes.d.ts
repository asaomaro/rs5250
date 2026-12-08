import type { ScreenColor } from "./types.js";
export interface AttrProps {
    color: ScreenColor;
    reverse: boolean;
    underline: boolean;
    blink: boolean;
    columnSeparator: boolean;
    nonDisplay: boolean;
}
/** 既定属性（画面クリア直後・属性バイト前の領域）= 0x20 通常緑 */
export declare const DEFAULT_ATTR: AttrProps;
export declare function decodeAttribute(byte: number): AttrProps;
//# sourceMappingURL=attributes.d.ts.map