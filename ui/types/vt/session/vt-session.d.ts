import type { TcpKeepAliveOptions } from "@ts5250/base";
import { VtTerminal } from "../screen/terminal.js";
import type { VtSnapshot } from "../screen/types.js";
import { type VtKeyEvent, type VtMouseEvent } from "../input/keys.js";
import { type VtEncoding } from "../text/codec.js";
import { type TcpConnectOptions } from "../transport/tcp.js";
import type { Transport } from "../transport/types.js";
/**
 * **VT の表示セッション。**——telnet・パーサ・画面・打鍵を 1 本に繋ぐ。
 *
 * ```
 * ホスト → transport → telnet.receive（交渉を抜く）→ parser.feed（命令に割る）
 *        → terminal.handle（画面に効かせる）→ 返答があれば telnet.sendData
 * 打鍵   → encodeKey（モードで分岐）→ telnet.sendData → ホスト
 * ```
 *
 * **クライアントは自分で画面を書かない。** 打った文字が見えるのは、ホストがエコーを
 * 返してきたときだけ（`ECHO` をホストが握る＝文字モード）。5250 / 3270 との最大の違い。
 */
export interface VtSessionOptions {
    host: string;
    port?: number;
    tls?: TcpConnectOptions["tls"];
    rows?: number;
    cols?: number;
    /** 受信・送信の符号化（既定 `utf-8`） */
    encoding?: VtEncoding;
    /** 申告する端末タイプの候補。**IBM i には `["VT220"]`** を渡す（research 1.1） */
    terminalTypes?: readonly string[];
    /** IBM i にコードページを申告するための CCSID（`deviceEnvFor` で引く） */
    ccsid?: number;
    /** RFC 4777 の装置名（IBM i 向け） */
    deviceName?: string;
    /** スクロールバックの行数（既定 1,000） */
    scrollback?: number;
    /**
     * 打鍵を 1 文字ずつ送るときの間隔（ミリ秒）。
     * **IBM i と判定したら既定 20ms**（research 1.4: 一括で流すと欄の移動が間に合わず取りこぼす）。
     * 明示すればその値、`0` なら間を空けない。
     */
    writeDelayMs?: number;
    connectTimeoutMs?: number;
    /**
     * **TCP キープアライブを入れるか**（既定 false。ACS は端末の種類を問わず既定で入れない——`SESSION_KEEPALIVE` の既定 false）。入れると、一時的な回線断で
     * 無通信のあいだに探査が失敗して接続が落ちる（Windows は 10 秒ほど）。途中の機器が無通信の接続を落とす環境だけ true（`20260930-display-keepalive-off`）
     */
    keepAlive?: boolean;
    keepAliveOptions?: TcpKeepAliveOptions;
    warn?: (message: string) => void;
}
export interface VtSessionEvents extends Record<string, unknown[]> {
    /** 画面が変わった（描き直しの合図） */
    screen: [VtSnapshot];
    /** `OSC 0/2` のタイトル */
    title: [string];
    bell: [];
    close: [string];
    error: [Error];
}
export declare class VtSession {
    private readonly opts;
    private readonly emitter;
    private readonly parser;
    readonly terminal: VtTerminal;
    private telnet;
    private transport;
    private closed;
    /** 打鍵を順に流すための待ち行列（間合いを空けるときに使う） */
    private writeChain;
    constructor(opts: VtSessionOptions);
    on<K extends keyof VtSessionEvents>(e: K, fn: (...a: VtSessionEvents[K]) => void): void;
    /** ホストが `ECHO` を握ったか＝文字モードが成立しているか */
    get hostEchoes(): boolean;
    /** IBM i か（`DO NEW-ENVIRON` を出してくるのは IBM i） */
    get isIbmI(): boolean;
    get terminalType(): string;
    snapshot(): VtSnapshot;
    static connect(opts: VtSessionOptions): Promise<VtSession>;
    open(): Promise<void>;
    /** 任意の `Transport` に繋ぐ（試験・再生用） */
    attach(transport: Transport): void;
    private receive;
    /** 打鍵を 1 つ送る */
    key(e: VtKeyEvent): void;
    /** 文字を送る（IME の確定など、まとまった文字列でもよい） */
    text(s: string): void;
    /** 貼り付け（`?2004` が有効なら包む） */
    paste(s: string): void;
    /** マウス（報告が切れていれば何も送らない） */
    mouse(e: VtMouseEvent): void;
    /** 生のバイト列を送る（試験・診断用） */
    sendRaw(bytes: Uint8Array): void;
    /**
     * 送信。**IBM i には 1 バイトずつ間を空けて流す**（spec D12）。
     *
     * research 1.4 で、サインオン画面に `ユーザー名 TAB パスワード CR` を一括で流すと
     * 欄の移動が間に合わずパスワードが入らなかった。**利用側に間合いの責任を持たせない**ため
     * ここで吸収する。
     */
    private write;
    private writeDelay;
    /** 画面の大きさを変え、ホストへも伝える（`stty size` がこれで変わる） */
    resize(rows: number, cols: number): void;
    close(): void;
    private handleClose;
    /**
     * 切断の理由に、**分かっている手掛かりを足す**。
     *
     * research 1.2: 実機は交渉まで進んでから画面を 1 バイトも出さずに閉じる。
     * ホスト側でサブシステムが仮想装置をオフにしているのが原因で、これが分からないと
     * 「繋がらない」としか言えない。
     */
    private annotate;
}
//# sourceMappingURL=vt-session.d.ts.map