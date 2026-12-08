import type { GuiSelectionKind } from "../screen/types.js";
/**
 * WDSF（Write to Display Structured Field, WTD オーダー 0x15）GUI 構造体パーサ。
 * ワイヤ仕様は SC30-3533 と GNU tn5250（define_selection_field / create_window_structured_field /
 * define_scrollbar）を挙動・バイト仕様の参考として実装（GPL コードは移植せず）。
 *
 * 位置はデータストリームの現在の書き込みアドレス（applyWtd 側で 1 始まり row/col に変換して付与）。
 * ここでは class 0xD9 の type ごとに構造をモデル化し、id/row/col は buffer が採番・付与する。
 */
/** WDSF type コード（tn5250 codes5250.h） */
export declare const WDSF_TYPE: {
    readonly DEFINE_SELECTION_FIELD: 80;
    readonly CREATE_WINDOW: 81;
    readonly UNREST_WIN_CURS_MOVE: 82;
    readonly DEFINE_SCROLL_BAR_FIELD: 83;
    readonly WRITE_DATA: 84;
    readonly REM_GUI_SEL_FIELD: 88;
    readonly REM_GUI_WINDOW: 89;
    readonly REM_GUI_SCROLL_BAR_FIELD: 91;
    readonly REM_ALL_GUI_CONSTRUCTS: 95;
    /** DDS の GRDATR/GRDLIN（グリッド罫線）がコンパイルされる先 */
    readonly DRAW_ERASE_GRID_LINES: 96;
    readonly CLEAR_GRID_LINE_BUFFER: 97;
};
/**
 * グリッド線の線種。Wireshark `packet-tn5250.c` の `vals_tn5250_deg_lines` と、
 * IBM の DDS リファレンス（`GRDATR` の Table 15「Valid line types」）が**完全に一致**する:
 * SLD=X'00' / THK=X'01' / DBL=X'02' / DOT=X'03' / DSH=X'08' / THKDSH=X'09' / DBLDSH=X'0A' / NONE=X'FF'。
 * 0xFF は「端末の既定」＝こちらの既定（実線）に倒す。
 */
export declare const GRID_LINE_STYLE: {
    readonly SOLID: 0;
    readonly THICK_SOLID: 1;
    readonly DOUBLE: 2;
    readonly DOTTED: 3;
    readonly DASHED: 8;
    readonly THICK_DASHED: 9;
    readonly DOUBLE_DASHED: 10;
    readonly DISPLAY_DEFAULT: 255;
};
/**
 * グリッド線のマイナー構造の種別（同上 `UPPER_HORIZONTAL_LINE` 〜
 * `HORIZONTALLY_AND_VERTICALLY_RULED_BOX`）。この 8 種の間だけ構造が続く。
 */
/**
 * **グリッド線の色は 5250 の属性バイトではない。**
 *
 * IBM の DDS リファレンス（`GRDATR` の Table 14「Valid color values」）が定める
 * 専用のコード。表示属性バイト（0x20–0x3F）とは別物なので、`decodeAttribute` に
 * 渡してはいけない（渡すと緑一色になる）。X'FF' は「表示装置の既定」。
 */
export declare const GRID_COLOR: Readonly<Record<number, string>>;
/** 「表示装置の既定を使う」を表す値（DDS リファレンスの NONE = X'FF'） */
export declare const GRID_DEFAULT = 255;
export declare const GRID_MINOR: {
    readonly UPPER_HORIZONTAL: 0;
    readonly LOWER_HORIZONTAL: 1;
    readonly LEFT_VERTICAL: 2;
    readonly RIGHT_VERTICAL: 3;
    readonly PLAIN_BOX: 4;
    readonly H_RULED_BOX: 5;
    readonly V_RULED_BOX: 6;
    readonly HV_RULED_BOX: 7;
};
export interface ParsedChoice {
    text: string;
    selected: boolean;
    available: boolean;
    numericChar?: number;
    aid?: number;
}
export interface ParsedSelectionField {
    fieldType: number;
    kind: GuiSelectionKind;
    multiple: boolean;
    choices: ParsedChoice[];
}
/**
 * WDWBORDER が指定する窓枠。**罫線文字はホストが EBCDIC 1 バイトで寄越す**
 * （原典 `dissect_create_window` の `cwbp_fields` が `ENC_EBCDIC` で読んでいる）。
 * 8 隅・辺の文字と、モノクロ/カラー用の属性バイトを持つ。
 */
export interface ParsedWindowBorderChars {
    /** 左上 / 上辺 / 右上 / 左辺 / 右辺 / 左下 / 下辺 / 右下 */
    ulbc: string;
    tbc: string;
    urbc: string;
    lbc: string;
    rbc: string;
    llbc: string;
    bbc: string;
    lrbc: string;
}
export interface ParsedWindowBorder {
    /** モノクロ用の属性バイト */
    mba: number;
    /** カラー用の属性バイト */
    cba: number;
    /**
     * 罫線文字。**ホストが指定したときだけ入る**——`WDWBORDER((*COLOR PNK))` のように
     * 色だけを指定すると、ホストは文字を載せない短い構造を送ってくる（実機で確認）。
     */
    chars?: ParsedWindowBorderChars;
}
/** 窓の見出し／脚注（原典 `CW_TITLE_FOOTER`） */
export interface ParsedWindowTitle {
    text: string;
    /** 枠の辺に沿った寄せ方（既定は中央） */
    align: "center" | "left" | "right";
    /** true なら窓の**下辺**に出る脚注 */
    footer: boolean;
    /** カラー用の属性バイト。`WDWTITLE((*COLOR YLW))` なら 0x32 */
    cba: number;
}
export interface ParsedWindow {
    width: number;
    height: number;
    title?: ParsedWindowTitle;
    restrictCursor: boolean;
    pulldown: boolean;
    /** ホストが WDWBORDER で指定した枠（無ければクライアント設定の枠を使う） */
    border?: ParsedWindowBorder;
}
/** グリッド線 1 本（または箱）の指定 */
export interface ParsedGridItem {
    /** GRID_MINOR のいずれか */
    minorType: number;
    /** true = 消去、false = 描画（原典 `ms_flag1` bit0） */
    erase: boolean;
    /** 1 始まり */
    row: number;
    col: number;
    /** 桁数（横の広がり） */
    width: number;
    /** 行数（縦の広がり） */
    height: number;
    /** 色コード（`GRID_DEFAULT` なら主構造の既定色を使う） */
    color: number;
    /** 線種（`GRID_DEFAULT` なら主構造の既定線種を使う） */
    lineStyle: number;
    /**
     * **意味が minorType で変わる 2 つの数値**（DDS `*TYPE` の後ろの引数）。
     * 名前を付けずに生のまま持つのは、片方の意味で名付けると他方の読み手を誤らせるため。
     *
     * | minorType | value1 | value2 |
     * |---|---|---|
     * | 0x00–0x03 単独罫線（GRDLIN） | 繰り返し本数 | 本の間隔 |
     * | 0x04–0x07 箱（GRDBOX） | 横罫の**行間隔** | 縦罫の**桁間隔** |
     *
     * 実機で実測: `GRDLIN((*POS (4 3 40)) (*TYPE UPPER 3 2))` → 3, 2（3 本を 2 行おき）。
     * `GRDBOX((*POS (15 5 6 40)) (*TYPE HRZVRT 2 8))` → 2, 8（2 行ごと・8 桁ごと）。
     */
    value1: number;
    value2: number;
}
export interface ParsedGridLines {
    /** 主構造 flag1 bit0: 既存のグリッドバッファを消してから描く */
    clearBuffer: boolean;
    /** 主構造の既定色（属性バイト） */
    defaultColor: number;
    /** 主構造の既定線種（GRID_LINE_STYLE） */
    defaultLine: number;
    items: ParsedGridItem[];
}
export interface ParsedScrollBar {
    horizontal: boolean;
    total: number;
    sliderPos: number;
    size: number;
}
export type WdsfEvent = {
    kind: "selection";
    field: ParsedSelectionField;
} | {
    kind: "window";
    window: ParsedWindow;
} | {
    kind: "scrollbar";
    scrollbar: ParsedScrollBar;
} | {
    kind: "grid-lines";
    grid: ParsedGridLines;
}
/** WRITE DATA（0x54）。`flag` の 0x80＝EBCDIC の形・0x40＝CCSID の形。`data` は予約の 1 バイトの後ろ（欄へ書くバイト列） */
 | {
    kind: "write-data";
    flag: number;
    data: Uint8Array;
}
/** CLEAR GRID LINES（0x61）。`rect` は消す矩形（1 始まり）。形が崩れていれば無し */
 | {
    kind: "clear-grid-lines";
    rect?: {
        row: number;
        col: number;
        width: number;
        height: number;
    };
} | {
    kind: "remove-selection";
}
/** REMOVE GUI WINDOW（0x59）。`flag` は 0x40＝引き下げの窓・0x00＝普通の窓（ほかは ACS は何も外さない） */
 | {
    kind: "remove-window";
    flag: number;
} | {
    kind: "remove-scrollbar";
} | {
    kind: "remove-all";
}
/** 窓のカーソル制限の解除（0x52）。`bodyLength` は class・type の後ろのバイト数（ACS は 2 のときだけ受ける） */
 | {
    kind: "unrestrict-cursor";
    bodyLength: number;
} | {
    kind: "unknown";
    type: number;
};
type Decode = (b: number) => number;
/**
 * WDSF 構造体（[class, type, ...body]）を GUI イベントへ。
 * 破損入力は ByteReader が例外を投げる（呼び出し側で捕捉し警告読み飛ばし）。
 */
export declare function parseWdsf(sf: Uint8Array, decode: Decode): WdsfEvent;
export {};
//# sourceMappingURL=wdsf-parser.d.ts.map