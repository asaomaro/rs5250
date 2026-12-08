/**
 * 5250 データストリーム定数（SC30-3533-04 / RFC 1205。名前は文書の用語に合わせる）。
 * SBCS サブセット（subtask 01 scope）。WSF/QUERY・DBCS 関連は subtask 04 で追加。
 */
/** GDS レコード種別（RFC 1205） */
export declare const GDS_TYPE = 4768;
/** レコードヘッダの opcode（RFC 1205） */
export declare const OPCODE: {
    readonly NOOP: 0;
    readonly INVITE: 1;
    readonly OUTPUT_ONLY: 2;
    readonly PUT_GET: 3;
    readonly SAVE_SCREEN: 4;
    readonly RESTORE_SCREEN: 5;
    readonly READ_IMMEDIATE: 6;
    readonly READ_SCREEN: 8;
    readonly CANCEL_INVITE: 10;
    readonly MESSAGE_LIGHT_ON: 11;
    readonly MESSAGE_LIGHT_OFF: 12;
};
/** ヘッダフラグ（1 バイト目）ビット（RFC 1205 の Flags。値は tn5250 record.h と一致） */
export declare const HDR_FLAG: {
    readonly ERR: 128;
    readonly ATN: 64;
    readonly SRQ: 4;
    readonly TRQ: 2;
    readonly HLP: 1;
};
/** コマンド（ESC 0x04 に続く 1 バイト） */
export declare const ESC = 4;
export declare const COMMAND: {
    readonly WRITE_TO_DISPLAY: 17;
    readonly CLEAR_UNIT: 64;
    readonly CLEAR_UNIT_ALTERNATE: 32;
    readonly CLEAR_FORMAT_TABLE: 80;
    readonly READ_INPUT_FIELDS: 66;
    readonly READ_MDT_FIELDS: 82;
    readonly READ_MDT_FIELDS_ALT: 130;
    readonly READ_SCREEN: 98;
    /**
     * READ SCREEN EXTENDED。READ SCREEN（0x62）の拡張版で、応答形式は同じ。
     * 拡張 5250 を Query Reply で申告している端末には、ホストは 0x62 ではなく
     * こちらを送ってくる（日本語実機の PDM F1 ヘルプで確認）。
     */
    readonly READ_SCREEN_EXTENDED: 100;
    readonly WRITE_ERROR_CODE: 33;
    /**
     * WRITE ERROR CODE TO WINDOW。**窓が開いている間のエラーはこちらで来る**（0x21 ではない）。
     * 形式は 0x21 の前に「メッセージ行の開始桁・終了桁」の 2 バイトが付くだけ。
     * 実機の DDS 窓（WINDOW(8 25 8 30)）で無効なファンクション・キーを押すと
     * `04 22 1a 38 22 0e…0f 04 52 00 00` が来た（0x1a=26・0x38=56＝窓内のメッセージ行）。
     * 未処理だと同一レコード後半の READ MDT FIELDS ごと捨ててしまい、キーボードが
     * ロックしたまま応答なしになる。
     */
    readonly WRITE_ERROR_CODE_WINDOW: 34;
    readonly SAVE_SCREEN: 2;
    readonly RESTORE_SCREEN: 18;
    /**
     * SAVE PARTIAL SCREEN。**QSH（Qshell）が起動直後に送ってくる**（実機で実測。
     * `04 03 00 00 00 00 00` ＝ ESC＋コマンド＋**パラメータ 5 バイト**）。
     *
     * SAVE SCREEN（0x02）と同じく**端末に画面を送り返させる要求**で、opcode は `PUT/GET(0x03)`
     * ——返さない限りホストは次を送ってこない。未処理のときは
     * 「unknown command 0x3 — discarding rest of record」で捨てており、
     * **QSH が「待機中・ホストから応答がない」で固まる原因**だった。
     */
    readonly SAVE_PARTIAL_SCREEN: 3;
    /** RESTORE PARTIAL SCREEN。保管しておいた内容をホストが返してくる側（0x03 の対） */
    readonly RESTORE_PARTIAL_SCREEN: 19;
    readonly ROLL: 35;
    /**
     * 印刷用の画面読み取り（4 種）と即時読み取り（2 種）。**いずれもパラメータを持たない**
     * ——原典（tn5250 `session.c`）がバイトを読まずに無視していることで確認した
     * （`20260730-tn5250-cross-check` research F5）。
     * 当方も応答は実装していないが、**レコードの残りを捨てない**ために受理だけする。
     */
    readonly READ_SCREEN_TO_PRINT: 102;
    readonly READ_SCREEN_TO_PRINT_EXTENDED: 104;
    readonly READ_SCREEN_TO_PRINT_GRID: 106;
    readonly READ_SCREEN_TO_PRINT_EXT_GRID: 108;
    readonly READ_IMMEDIATE: 114;
    readonly READ_IMMEDIATE_ALT: 131;
    readonly WRITE_STRUCTURED_FIELD: 243;
};
/** WTD オーダー */
export declare const ORDER: {
    readonly SOH: 1;
    readonly RA: 2;
    readonly EA: 3;
    readonly TD: 16;
    readonly SBA: 17;
    readonly WEA: 18;
    readonly IC: 19;
    readonly MC: 20;
    readonly WDSF: 21;
    /**
     * **「オーダー」ではなく、表示データの特殊な文字置換。** SC30-3533 / tn5250
     * （lib5250/codes5250.h）のどちらにも定義が無く（0x15〜0x1D の間の空き番地）、
     * この文字置換自体が「オーダー」ではなく表示データの一部であることは
     * `.aidev/works/20260915-acs-protocol-order-audit` research.md F2, F3 で
     * ACS のデコンパイル済みコア（`PS5250.addChar()`）から確認した。独立した
     * 参照実装（tn5250j `tnvt.java`）にはこの置換が無く（research.md F5）、
     * **ACS 固有の実装上の癖**と見られる。
     * 表示データとして書き込む際、通常はコードページ変換（`codepage.sb2uni()`）を
     * 経るところ、バイト値 28（0x1C）だけは固定で文字 `*`（42）に、対の
     * バイト値 30（0x1E、`UNKNOWN_1E`）は文字 `;`（59）に置き換えて表示する。
     * 「オーダー」としての専用 `case` で扱っているのは実装上の都合であり
     * （既存のオーダー switch の枠組みに載せるのが最小の変更だったため。design.md
     * 「設計方針」参照）、5250 プロトコル上の正式なオーダーという意味ではない。
     *
     * 元の発見の経緯（0x1C）: 実機の標準システム画面「スプール・ファイルの表示」
     * （DSPSPLF 系）のトレースで 1 回だけ観測した——桁末尾で打ち切られた DBCS 見出し
     * フィールドの直後・サブファイル明細データの直前という、フィールド境界のような位置。
     * 画面下部に「データ行で印刷桁の調整が行われた。」という同システムのメッセージが
     * 出ており、印刷用データを画面幅に収めるために桁を詰めた境界を示す印だと見られる。
     * 表示は "*" 1 文字（パラメータ無し、1 桁占有）。ACS の実際の表示（"仕*"）と
     * 突き合わせて確定した——当初は 0 引数の読み飛ばし（no-op）として実装したが、
     * その版では "*" が 1 文字欠けたまま出ていた（利用者のスクリーンショット比較で発覚）。
     */
    readonly UNKNOWN_1C: 28;
    readonly SF: 29;
    /**
     * `UNKNOWN_1C`（0x1C）の対。ACS の `PS5250.addChar()` がバイト値 30 を文字 `;`
     * （セミコロン）へ置換して表示する（`UNKNOWN_1C` の doc コメント、
     * `.aidev/works/20260915-acs-protocol-order-audit` research.md F3 参照）。
     * 実機での目撃例はまだ無く、ACS のソースコードの読解のみに基づく対応
     * （research.md F6）。research.md「実現性/リスク」の通り、WEA（`ORDER.WEA`）と
     * 同様、遭遇すれば同じ WTD 内の以降の全オーダーが失われる欠陥を予防的に
     * 塞ぐ位置づけ。
     */
    readonly UNKNOWN_1E: 30;
};
/**
 * **オーダーではない。ホストが「このコードページで表せない」と言うために置く印。**
 *
 * PUB400（英語システム）へ **CCSID 5026**（＝コードページ 290・カタカナ）で繋ぎ、
 * メインメニューや PDM で F1（ヘルプ）を押すと、ヘルプ本文の**英小文字がすべて
 * このバイトに置き換わって届く**（1076 バイトの記録に 531 個。実測）。
 * 同じ画面を CCSID 37 / 5035 で採ると 0 個で、本文もそのまま読める
 * ——つまり 290 に英小文字の割り当てが無いことをホストが埋めている。
 *
 * **オーダーとして扱ってはならない。** 扱うと解析がそこで崩れ、復帰の途中で
 * SBA の行桁パラメータ（`11 04 05`）の `0x04` を ESC と読み違え、
 * **レコード末尾の READ MDT FIELDS ごと捨てる**。読み取り要求が失われるので
 * 鍵盤が開かず、画面は途中まで出たまま「ホストからの応答待ち」で固まる（利用者報告）。
 */
export declare const UNMAPPABLE = 31;
/**
 * **WTD のデータの中で、オーダーでも属性でもなく、表示データとして置かれる制御バイト**（0x05〜0x0D・0x16〜0x1B）。
 * ACS `DS5250.processWriteToDisplay` はオーダー 10 個と ESC 以外を全部データとして書く（`20260921-wtd-control-bytes`。実機の ACS のコアで測った）。
 * SO/SI（0x0E・0x0F）・0x1C・0x1E・0x1F・NUL は別の扱いで先に処理される
 */
export declare function isControlData(b: number): boolean;
/**
 * 制御バイトを表示データとして置くときの文字。実機の ACS のコアの表示面（`TEXT_PLANE`）は、0x07 だけが DEL（U+007F）、
 * ほかの 0x05〜0x0D・0x16〜0x1B は空白だった（`scripts/acs-probe/wtd-control-bytes.txt`）。GUI が何を描くかは未確認
 */
export declare function controlDataText(b: number): string;
/** AID コード（キーボード → ホスト） */
export declare const AID: {
    readonly ENTER: 241;
    readonly F1: 49;
    readonly F2: 50;
    readonly F3: 51;
    readonly F4: 52;
    readonly F5: 53;
    readonly F6: 54;
    readonly F7: 55;
    readonly F8: 56;
    readonly F9: 57;
    readonly F10: 58;
    readonly F11: 59;
    readonly F12: 60;
    readonly F13: 177;
    readonly F14: 178;
    readonly F15: 179;
    readonly F16: 180;
    readonly F17: 181;
    readonly F18: 182;
    readonly F19: 183;
    readonly F20: 184;
    readonly F21: 185;
    readonly F22: 186;
    readonly F23: 187;
    readonly F24: 188;
    readonly CLEAR: 189;
    readonly HELP: 243;
    readonly PAGE_UP: 244;
    readonly PAGE_DOWN: 245;
    readonly PRINT: 246;
    readonly RECORD_BACKSPACE: 248;
    readonly PA1: 108;
    readonly PA2: 110;
    readonly PA3: 107;
};
/** 属性バイトの範囲（0x20–0x3F。画面上 1 桁を占有する） */
export declare function isAttribute(byte: number): boolean;
/** FFW（Field Format Word）ビット定義。上位バイトの 01xx xxxx が FFW 識別 */
export declare const FFW: {
    readonly ID_MASK: 49152;
    readonly ID_VALUE: 16384;
    readonly BYPASS: 8192;
    readonly DUP_ENABLE: 4096;
    readonly MDT: 2048;
    readonly SHIFT_MASK: 1792;
    readonly SHIFT_ALPHA: 0;
    readonly SHIFT_ALPHA_ONLY: 256;
    readonly SHIFT_NUMERIC_SHIFT: 512;
    readonly SHIFT_NUMERIC_ONLY: 768;
    readonly SHIFT_KATAKANA: 1024;
    readonly SHIFT_DIGITS_ONLY: 1280;
    readonly SHIFT_IO: 1536;
    readonly SHIFT_SIGNED_NUMERIC: 1792;
    readonly AUTO_ENTER: 128;
    readonly FIELD_EXIT_REQUIRED: 64;
    readonly MONOCASE: 32;
    readonly MANDATORY_ENTER: 8;
    readonly ADJUST_MASK: 7;
    readonly ADJUST_RIGHT_ZERO: 5;
    readonly ADJUST_RIGHT_BLANK: 6;
    readonly ADJUST_MANDATORY_FILL: 7;
};
//# sourceMappingURL=constants.d.ts.map