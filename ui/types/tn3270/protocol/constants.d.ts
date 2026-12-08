/**
 * 3270 データストリームの定数。
 *
 * **すべて実測で確定させた**（推測で書いていない）。手法は `s3270` の `-trace` が
 * 受信ストリームを意味へ復号して残す性質を利用したもので、既知のバイトを流して
 * 復号結果を読んだ。採取したトレースは `.aidev/works/20260815-tn3270-emulator/artifacts/`
 * に置いてある（`attr.trc` / `order.trc` / `wcc3.trc` / `negotiation-hercules.trc`）。
 */
/**
 * ホスト → 端末のコマンド（レコードの先頭 1 バイト）。
 *
 * **コマンドコードは 2 系統ある。** 実測（`cmd.trc`。両系統を s3270 に流して復号名を読んだ）:
 *
 * | コマンド | EBCDIC 系 | SNA 系 |
 * |---|---|---|
 * | Write | F1 | 01 |
 * | Erase/Write | F5 | 05 |
 * | Erase/Write Alternate | 7E | 0D |
 * | Read Buffer | F2 | 02 |
 * | Read Modified | F6 | 06 |
 * | Read Modified All | 6E | 0E |
 * | Erase All Unprotected | 6F | 0F |
 * | Write Structured Field | F3 | **11** |
 *
 * **どちらが来るかはホスト次第**——Hercules（MVS 3.8j）は EBCDIC 系、
 * **IBM i は SNA 系**を使う（実測: 接続直後に `11 00 00 01 ff 02` を送ってくる）。
 * s3270 は両方を受理する。**片方だけ実装すると、もう片方のホストに繋がらない**
 * （実際、EBCDIC 系だけで IBM i に繋いだら画面が来ないまま止まった）。
 */
export declare const CMD3270: {
    /** 消さずに書く */
    readonly WRITE: 241;
    /** 消して書く。**標準サイズ（24x80）**で（RFC 1576 / spec D5） */
    readonly ERASE_WRITE: 245;
    /** 消して書く。**代替サイズ（モデル依存）**で（spec D5） */
    readonly ERASE_WRITE_ALTERNATE: 126;
    /** バッファ全体を返させる */
    readonly READ_BUFFER: 242;
    /** 変更された欄を返させる */
    readonly READ_MODIFIED: 246;
    /** 変更された欄を返させる（AID によらず全部） */
    readonly READ_MODIFIED_ALL: 110;
    /** 非保護欄を消し MDT を落とす */
    readonly ERASE_ALL_UNPROTECTED: 111;
    /** 構造化フィールド */
    readonly WRITE_STRUCTURED_FIELD: 243;
};
/**
 * コマンドコードを EBCDIC 系に正規化する。
 *
 * **判定を 1 か所に閉じる**——ここを通してからパーサに渡せば、
 * 以降は系統を気にしなくてよい。未知の値はそのまま返す（呼び出し側が未知として記録する）。
 */
export declare function normalizeCommand(byte: number): number;
/**
 * オーダー（コマンドの後ろに並ぶ）。
 *
 * 実測（`order.trc`）: 流したバイトに対する `s3270` の復号は次のとおりだった。
 * `11`→SetBufferAddress / `1D`→StartField / `13`→InsertCursor / `29`→StartFieldExtended /
 * `28`→SetAttribute / `3C`→RepeatToAddress / `12`→EraseUnprotectedAll /
 * `08`→GraphicEscape / `05`→ProgramTab / `2C`→ModifyField
 */
export declare const ORDER: {
    /** Program Tab: 次の非保護欄の先頭へ */
    readonly PT: 5;
    /** Graphic Escape: 次の 1 文字を拡張文字集合として扱う */
    readonly GE: 8;
    /** Set Buffer Address（アドレス 2 バイトが続く） */
    readonly SBA: 17;
    /** Erase Unprotected to Address（アドレス 2 バイトが続く） */
    readonly EUA: 18;
    /** Insert Cursor: カーソルを現在アドレスへ */
    readonly IC: 19;
    /** Start Field（基本属性 1 バイトが続く）。**属性はバッファの 1 桁を占める** */
    readonly SF: 29;
    /** Set Attribute（type, value の 2 バイトが続く） */
    readonly SA: 40;
    /** Start Field Extended（対の個数 1 バイト＋ (type,value) × n が続く） */
    readonly SFE: 41;
    /** Modify Field（対の個数 1 バイト＋ (type,value) × n が続く） */
    readonly MF: 44;
    /** Repeat to Address（アドレス 2 バイト＋繰り返す文字 1 バイト） */
    readonly RA: 60;
};
/**
 * WCC（Write Control Character）のビット。**実測**（`wcc3.trc`）:
 *
 * | 値 | s3270 の復号 |
 * |---|---|
 * | 0x01 | resetMDT |
 * | 0x02 | restore |
 * | 0x04 | alarm |
 * | 0x40 | reset |
 * | 0x08 / 0x10 / 0x20 / 0x80 | （表示端末では無視） |
 *
 * 0x08/0x10/0x20 はプリンタ関連、0x80 はバイトを EBCDIC の図形文字にするための埋め。
 */
export declare const WCC: {
    readonly RESET_MDT: 1;
    /** キーボードのロックを解除する。**セッションの状態機械はこれで待機へ戻る** */
    readonly RESTORE: 2;
    readonly ALARM: 4;
    readonly RESET: 64;
};
/**
 * 基本フィールド属性バイトのビット。**実測**（`attr.trc`。単一ビットを流して復号を読んだ）:
 *
 * | 値 | s3270 の復号 |
 * |---|---|
 * | 0x01 | modified（MDT） |
 * | 0x04 | detectable |
 * | 0x08 | intensified |
 * | 0x0C | nondisplay |
 * | 0x10 | numeric |
 * | 0x20 | protected |
 * | 0x02 / 0x40 / 0x80 | default（**無視される**） |
 * | 0xF0（protected+numeric） | protected,**skip** |
 *
 * **保護と数字が同時に立つと「自動スキップ」**になる（カーソルが飛ばす欄）。
 * 0x40 / 0x80 はバイトを EBCDIC の図形文字にするための埋めで、意味を持たない——
 * だから `0xE0` と `0x20` は同じ「保護」を意味する。
 */
export declare const ATTR: {
    readonly MDT: 1;
    /** 表示種別の 2 ビット。下の DISPLAY_* と比較する */
    readonly DISPLAY_MASK: 12;
    readonly NUMERIC: 16;
    readonly PROTECTED: 32;
    /**
     * **意味を持つビットだけを残すマスク**（MDT｜表示種別｜数字｜保護）。
     * 残りの 3 ビット（0x02・0x40・0x80）は仕様上「未使用」で、
     * ホストが何を入れて来ても無視してよい——というより、**送り返すときは落とす**
     * （`encodeAttribute()` を参照）。
     */
    readonly MEANINGFUL: 61;
};
export declare const DISPLAY: {
    readonly NORMAL: 0;
    readonly DETECTABLE: 4;
    readonly INTENSIFIED: 8;
    readonly NONDISPLAY: 12;
};
/**
 * 拡張属性の type コード（SFE / SA / MF の対で使う）。
 *
 * 実測（`order.trc`）: `C0` の対は `3270(protected,intensified)` と復号され基本属性そのもの、
 * `42` は `foreground(red)`、`41` は `highlighting(blink)` と復号された。
 */
export declare const XA: {
    /**
     * **全属性**。`SA 00 00` で**それまでの `SA` 指定をまとめて取り消す**。
     * 取り消しに `BASIC`(0xc0) を使うのは誤り（x3270 は 0x00 で見ている）。
     */
    readonly ALL: 0;
    /** 基本 3270 属性（SFE の中で SF と同じ属性バイトを運ぶ） */
    readonly BASIC: 192;
    readonly HIGHLIGHT: 65;
    readonly FOREGROUND: 66;
    readonly CHARSET: 67;
    readonly BACKGROUND: 69;
    /**
     * **入力制御**。値 1 で「この欄は SBCS と DBCS の混在入力を受け付ける」。
     * これが立っていない普通の欄に日本語を打とうとすると、**s3270 は入力を撥ねる**（実測）。
     */
    readonly INPUT_CONTROL: 254;
};
/**
 * **文字セット属性（`XA.CHARSET`）の値。**
 *
 * `0xf8` が DBCS——**これが SO/SI と並ぶ「もう一つの DBCS の入口」**。
 * SFE で欄ごと DBCS にする／SA で文字の並びだけ DBCS にする、の 2 通りで効く。
 * `0xf1` は APL で DBCS ではない（x3270 も `0xf1` だけを APL に振り分けている）。
 * それ以外の値は基本文字集合として扱う。
 */
export declare const CHARSET: {
    readonly BASE: 0;
    readonly APL: 241;
    readonly DBCS: 248;
};
/**
 * 拡張ハイライト（XA.HIGHLIGHT の値）。**実測**（`color2.trc`。F0〜F4 を流して復号を読んだ）:
 * `F0`→normal / `F1`→blink / `F2`→reverse / `F3`→**unknown（未定義）** / `F4`→underscore。
 *
 * `0x00` は「指定なし（既定に従う）」で、`F0`（normal）とは別物。
 */
export declare const HILITE: {
    readonly DEFAULT: 0;
    readonly NORMAL: 240;
    readonly BLINK: 241;
    readonly REVERSE: 242;
    readonly UNDERSCORE: 244;
};
/**
 * 前景色（XA.FOREGROUND の値）。**実測**（`color2.trc`。F0〜F7 を流して復号を読んだ）:
 *
 * | 値 | s3270 の呼び名 |
 * |---|---|
 * | F0 | neutralBlack |
 * | F1 | blue |
 * | F2 | red |
 * | F3 | pink |
 * | F4 | green |
 * | F5 | turquoise |
 * | F6 | yellow |
 * | F7 | neutralWhite |
 *
 * **`F0` は「既定」ではなく黒**。指定なしは `0x00` で、
 * 「フィールドの強度から決める」を意味する（3279 の既定色は緑）。
 */
export declare const COLOR: {
    readonly DEFAULT: 0;
    readonly NEUTRAL_BLACK: 240;
    readonly BLUE: 241;
    readonly RED: 242;
    readonly PINK: 243;
    readonly GREEN: 244;
    readonly TURQUOISE: 245;
    readonly YELLOW: 246;
    readonly NEUTRAL_WHITE: 247;
};
/** DBCS の切り替え（バッファ上でそれぞれ 1 桁を占める。research F5 実測） */
/**
 * **重複キー**（Dup）。ホストへは 0x1c として送られ、「上の行と同じ」を意味する。
 * 打つと**次の欄へ飛ぶ**（実測）。
 */
export declare const DUP = 28;
/** **欄区切り**（Field Mark）。0x1e。欄の中の区切りを表す。カーソルは 1 つ進むだけ */
export declare const FIELD_MARK = 30;
export declare const SO = 14;
export declare const SI = 15;
/** 空の桁（Erase/Write 後の初期値） */
export declare const NUL = 0;
/**
 * **応答モード**（構造化フィールド `Set Reply Mode` 0x09）。
 *
 * ホストが「読み取りの応答に拡張属性まで載せろ」と指示するための設定。
 * 既定は `FIELD`——`Erase/Write`・`Erase/Write Alternate` で**この既定に戻る**が、
 * **平の `Write` では戻らない**（実測で切り分けた）。
 */
export declare const REPLY_MODE: {
    /** 属性桁は `SF`＋属性バイトだけ */
    readonly FIELD: 0;
    /** 属性桁を `SFE` で返し、欄の拡張属性も載せる */
    readonly EXTENDED_FIELD: 1;
    /** さらに**文字ごとの属性**を `SA` オーダーで載せる（載せる種類はホストが指定する） */
    readonly CHARACTER: 2;
};
//# sourceMappingURL=constants.d.ts.map