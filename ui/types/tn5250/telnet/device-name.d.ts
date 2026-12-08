/**
 * **装置名の置換記号の展開**（ACS `AutoDeviceName5250` と同じ規則。`20260921-device-name-acs`）。
 *
 * ACS は装置名（Workstation ID）を送るたびに（＝ホストが NEW-ENVIRON SEND で聞くたびに）ここを通し、
 * 結果を大文字にして送る（`NVT5250` の DEVNAME）。記号:
 * - `%` … 表示なら `S`、プリンターなら `P`
 * - `*` … セッション名の先頭 2 文字（1 文字の英小文字なら頭に `0`）。名前が無ければ `A`（ACS のコアの既定）
 * - `=` … **衝突を避ける番号**（0〜9・A〜Z）。聞かれるたびに進む——装置が使用中（8902）だとホストは同じ接続で
 *   聞き直してくるので、次の番号で答える。1 つなら開始番号（既定 0）から 35 まで、2 つ以上なら乱数の位置から
 *   36 進で数え、**先頭の `=` が最も速く回る**。使い切ったら記号のまま返す（ACS も同じ）
 * - `+` … `&COMPN` / `&USERN` が長すぎるとき、**右ではなく左**を残す
 * - `&COMPN` / `&USERN` … 機械名 / 利用者名。**`&` を含むパターンでは記号以外の文字は落ちる**（ACS の字面どおり。
 *   実測: `T%*&USERN` の `T` は送られない）。残す長さは「10 − パターン上の位置 − 残りの記号の数」
 *
 * 記号が 1 つも無ければそのまま（大文字にはする）。実測（PUB400・ACS のコア・タップ）で確かめたもの:
 * 小文字→大文字、`%`→`S`、`*`→`A`、`&` での文字落ち、`+` の有無での左右、`=` が使用中で同じ接続の中で 0→1 に進むこと、
 * 記号の無い名前が使用中だと同じ名前を送り直すだけで繋がらないこと。`=` が 2 つ以上のときの桁の順は原典の読み。
 */
/** 展開に使う外の値。**機械名・利用者名はここから渡す**（このパッケージは Node の API に触れない） */
export interface DeviceNameEnv {
    /** プリンターなら true（`%` が `P`） */
    printer?: boolean;
    /** セッション名（`*`）。無ければ `A` */
    sessionName?: string;
    /** `&COMPN` の値（機械名） */
    computerName?: string;
    /** `&USERN` の値（利用者名） */
    userName?: string;
    /** `=` の開始番号（ACS の「重複名を避ける」開始番号。0〜9、既定 0） */
    startIndex?: number;
    /** `=` が 2 つ以上のときの乱数（0 以上 1 未満）。テストで差し替える */
    random?: () => number;
}
/** 置換記号（`*` `%` `=` `+` か `&`）を含むか */
export declare function hasDeviceNameSymbols(pattern: string): boolean;
/** ACS と同じ大文字化（トルコ語の `İ` は `I` に寄せる） */
export declare function upperDeviceName(name: string): string;
/** 装置名の末尾数字を繰り上げる（WEBEMU01 → WEBEMU02）。数字が無ければ 2 を足す（当 PJ の `deviceNameRetry`。ACS には無い） */
export declare function nextDeviceName(name: string): string | undefined;
/**
 * **装置名を聞かれるたびに次の名前を出す**（1 本の接続につき 1 つ）。
 *
 * `retryPlain` は当 PJ の `deviceNameRetry`（記号の無い名前でも、使用中なら末尾の数字を繰り上げる。5 回まで）。
 */
export declare class DeviceNameGenerator {
    private readonly pattern;
    private readonly env;
    private readonly retryPlain;
    private collision;
    private start;
    private seeded;
    private exhausted;
    private plainTries;
    private last;
    private readonly session;
    constructor(pattern: string, env?: DeviceNameEnv, retryPlain?: boolean);
    /** 最後に出した名前（大文字） */
    get current(): string | undefined;
    /** 使用中と言われたとき、**別の名前で答え直せるか**（`=` を含む・当 PJ の繰り上げが効く、かつ使い切っていない） */
    canRetry(): boolean;
    /** 次に送る名前（大文字） */
    next(): string;
    private expand;
}
//# sourceMappingURL=device-name.d.ts.map