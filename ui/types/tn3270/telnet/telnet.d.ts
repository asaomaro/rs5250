import type { Transport } from "../transport/types.js";
export interface TelnetOptions {
    /** 端末タイプ名（例 `IBM-3279-2-E@03C0`）。TERMINAL-TYPE IS で回答する */
    terminalType: string;
    /**
     * RFC 2877 の USERVAR KBDTYPE / CODEPAGE / CHARSET（NEW-ENVIRON で申告）。
     *
     * **IBM i に繋ぐときに要る。** 申告しないとホストはシステム既定のコードページで
     * 仮想デバイスを作り、variant 文字（`'@'` 等）が食い違う。
     * 素の 3270 ホスト（Hercules 等）は NEW-ENVIRON を送ってこないので影響しない。
     */
    kbdType?: string | undefined;
    codePage?: number | undefined;
    charSet?: number | undefined;
    /**
     * デバイス名（LU 名）。**経路によって渡し方が変わる**:
     * - 基本 TN3270 … 端末タイプ文字列に `@<名前>` を付ける（実測で通る慣行）
     * - TN3270E …… `DEVICE-TYPE REQUEST <型名> CONNECT <名前>`（RFC 2355 §7.1.2）
     *
     * どちらの経路になるかは交渉が始まるまで分からないので、**ここで保持して
     * 発火した側でだけ使う**（二重指定を避ける）。NEW-ENVIRON の `DEVNAME` にも使う。
     */
    deviceName?: string | undefined;
    /**
     * TN3270E 用の device-type（`IBM-3278-*`）。**省略すると TN3270E を使わない。**
     * 基本 TN3270 の `terminalType`（`IBM-3279-*`）とは別物（RFC 2355 §7.1）。
     */
    deviceType?: string | undefined;
    /**
     * TN3270E を使うか（既定 `true`）。`false` なら `DO TN3270E` に `WONT` で応じ、
     * **基本 TN3270 へ後退する**。後退経路をテストで踏むために要る。
     */
    tn3270e?: boolean | undefined;
    /** `FUNCTIONS` の往復上限（`Tn3270eNegotiator` へ渡す） */
    maxFunctionRounds?: number | undefined;
}
/**
 * 基本 TN3270（RFC 1576）の telnet 層。
 *
 * **交渉の並びは research F2 で Hercules から実測したものが唯一の根拠**
 * （`artifacts/negotiation-hercules.trc`）。RFC 1576 の記載とも一致する:
 *
 * ```
 * < fffd18                       DO   TERMINAL-TYPE
 * > fffb18                       WILL TERMINAL-TYPE
 * < fffa1801fff0                 SB   TERMINAL-TYPE SEND
 * > fffa1800 <型名> fff0          SB   TERMINAL-TYPE IS
 * < fffd19 fffb19                DO / WILL END-OF-RECORD
 * > fffb19 / fffd19              WILL / DO END-OF-RECORD
 * < fffd00 fffb00                DO / WILL BINARY
 * > fffb00 / fffd00              WILL / DO BINARY
 * < <3270 データストリーム> ffef
 * ```
 *
 * **5250 と違い SGA / NEW-ENVIRON は扱わない**。知らないオプションは DONT/WONT で断る
 * （落とさない——断るのが telnet の作法で、相手はそれで続行できる）。
 *
 * レコード境界は `IAC EOR`。**SB 本文中の IAC(FF) は二重化**されるので受信時に戻す。
 */
export declare class TelnetLayer {
    private readonly transport;
    private readonly opts;
    private buf;
    private recordFn;
    private negotiatedFn;
    /** BINARY と EOR の双方が合意できたら「3270 モード」に入ったとみなす */
    private binaryAgreed;
    private eorAgreed;
    private announced;
    /** TN3270E の交渉器。`DO TN3270E` を受理したときだけ作る */
    private tn3270e;
    private tn3270eFailure;
    /**
     * ホストが NEW-ENVIRON を交渉してきたか。
     *
     * **これが IBM i の見分けになる**（実測）。IBM i は `DO NEW-ENVIRON` を出し、
     * 5250 流のシード（`IBMRSEED …`）まで送ってくる。TK4- / z/OS は出さない。
     * `DO TN3270E` では見分けられない——**IBM i は TN3270E を提示しない**（実測）。
     */
    private sawNewEnviron;
    constructor(transport: Transport, opts: TelnetOptions);
    onRecord(fn: (record: Uint8Array) => void): void;
    /** TN3270E で接続しているか（交渉完了後に確定する） */
    get isTn3270e(): boolean;
    /** サーバが割り当てた device-name（TN3270E 時のみ） */
    get deviceName(): string | undefined;
    /** TN3270E の交渉が失敗した理由（REJECT / impasse）。成功なら undefined */
    /** ホストが NEW-ENVIRON を交渉してきたか（IBM i の見分けに使う素の事実） */
    get negotiatedNewEnviron(): boolean;
    get tn3270eError(): string | undefined;
    /** BINARY / EOR の合意が揃った時点で 1 回だけ発火する */
    onNegotiated(fn: () => void): void;
    /**
     * アプリのレコードを送る（IAC を二重化し、末尾に IAC EOR を付ける）。
     *
     * **TN3270E なら 5 バイトヘッダを前置する**（`3270-DATA`。RFC 2355 §8.1）。
     * ヘッダは封筒なので**この層で付ける**——上位（`outbound.ts` / `session`）は
     * 基本 TN3270 と同じものを渡すだけでよい。
     */
    sendRecord(payload: Uint8Array): void;
    /**
     * 受信バイトを食わせる。telnet の制御列を取り除き、`IAC EOR` ごとに
     * アプリのレコードとして `onRecord` へ渡す。
     *
     * **TCP はどこで切れるか分からない**ので、途中で終わった telnet 列（`IAC` だけ、
     * `IAC DO` だけ、`IAC SB …` の SE 待ち）は `pending` に持ち越して次の chunk と繋ぐ。
     * ここを持ち越さないと、**分割されたときだけ交渉が壊れる**——再現しにくい形で。
     */
    private pending;
    private feed;
    /**
     * 1 レコードを上位へ渡す。
     *
     * **TN3270E なら 5 バイトヘッダを剥がし、`3270-DATA` だけを渡す**（§8.1 / §9）。
     * `NVT-DATA` はモード切替の要求（§9.1）だが NVT は実装しないので読み飛ばす。
     * 未知の種別も**落とさずに記録して読み飛ばす**。
     */
    private emitRecord;
    /**
     * 既に応答済みの (方向, オプション) 対。**再応答を抑えるために要る。**
     *
     * RFC 854 は「状態が変わらないなら応答してはならない」と定める——さもないと
     * 双方が肯定応答を返し続けて**交渉が無限ループになる**。Hercules は各オプションを
     * 1 回しか送らないので実測では踏まなかったが、踏んだときに黙ってループするのは最悪なので
     * 実装で塞ぐ（`will:0` / `do:25` のような鍵で持つ）。
     */
    private answered;
    private handleOption;
    /** その応答をまだ返していなければ true（返したことを記録する） */
    private once;
    private markAgreed;
    /**
     * 交渉完了を 1 回だけ知らせる。
     *
     * **TN3270E のときは交渉器が `ready` になるまで待つ。** BINARY / EOR だけで発火させると、
     * セッションが使える気になった直後に送信してホストに弾かれる。
     */
    private maybeAnnounce;
    /**
     * `IAC SB <opt> … IAC SE` を処理する。`pending` 内の `start`（opt の位置）から読む。
     * 戻り値は SE の次の位置。**SE がまだ届いていなければ -1**（持ち越しの合図）。
     */
    private handleSubnegotiation;
    /**
     * NEW-ENVIRON の SEND に応える。
     *
     * **ホストが要求した変数を選り分けずに、こちらが申告したいものを IS で返す**
     * （RFC 1572 は要求に無い変数を返すことを許す）。IBM i はこれでデバイスを作る。
     *
     * ## 装置名はここで渡す（`@名前` ではない）
     *
     * IBM i は **`DEVNAME`（RFC 4777）で装置名を受け取る**。実測（pub400）:
     *
     * ```
     * 装置名なし        → Display name: QPADEV000N
     * DEVNAME=TSTDEV01 → Display name: **TSTDEV01**
     * ```
     *
     * 一方、端末タイプに `@名前` を付けると**交渉が 15 秒で時間切れ**になる
     * （pub400 / 実機の 2 台で同じ）。だから IBM i には `@名前` を付けない。
     *
     * ⚠ **受け入れるかはホストの設定次第。** 実機は同じ要求で
     * **画面を送らずに接続を閉じる**（仮想装置の自動作成が効いていない等）。
     * そのときは `session.ts` が理由を添えて閉じる。
     */
    private sendEnviron;
    /**
     * `IAC SB TN3270E … IAC SE` の本文を交渉器に渡し、返ってきた本文を包んで送り返す。
     * **交渉のロジックは `tn3270e.ts` に閉じている**（この層はソケットへの出し入れだけ）。
     */
    private handleTn3270e;
    private sendTerminalType;
}
//# sourceMappingURL=telnet.d.ts.map