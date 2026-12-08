import { type DeviceEnv } from "@ts5250/base";
import type { Transport } from "../transport/types.js";
/**
 * **VT の telnet 交渉。**
 *
 * 5250 / 3270 と決定的に違うのは、**`ECHO` と `SGA` をホストが握ることで文字モードが成立する**点。
 * ホストが `WILL ECHO` を出したら `DO ECHO` を返す——以後、打った文字は画面に出ず、
 * ホストがエコーを返してきてはじめて出る。
 *
 * ## 端末タイプの申告（research 1.1）
 *
 * ホストは `SB TERMINAL-TYPE SEND` を**候補が尽きるまで繰り返す**。
 * 同じ名前を 2 度返すと「これ以上は無い」の合図になる。
 *
 * IBM i は `VT220` / `VT100` を **1 回で受ける**が、`xterm-256color` は知らないので
 * 2 度目を要求してくる。**IBM i には `VT220` を申告する**（利用側が決める。既定は
 * `xterm-256color` → `xterm` → `vt220` → `vt100` の順に候補を出す）。
 *
 * ## NEW-ENVIRON は受ける（research 1.3）
 *
 * IBM i は `DO NEW-ENVIRON` を出す。**これが IBM i の見分け**でもある（5250 / 3270 と同じ）。
 * RFC 2877 の `KBDTYPE` / `CODEPAGE` / `CHARSET` を申告しないと、ホストがシステム既定の
 * コードページで装置を作り、記号入りのパスワードが化けて **CPF1120** で落ちる。
 */
export interface VtTelnetOptions {
    /** 申告する端末タイプの候補（先頭から順に出す）。既定は xterm 系 → VT 系 */
    terminalTypes?: readonly string[];
    /** 画面の大きさ（NAWS で申告する） */
    rows?: number;
    cols?: number;
    /** RFC 2877 のデバイス属性（IBM i 向け。`@ts5250/base` の `deviceEnvFor` で引く） */
    deviceEnv?: DeviceEnv;
    /** RFC 4777 の装置名（IBM i 向け） */
    deviceName?: string;
    /** 8 ビット透過を要求するか。既定 true（UTF-8 と日本語に要る） */
    binary?: boolean;
    warn?: (message: string) => void;
}
export declare class VtTelnet {
    private readonly transport;
    private readonly opts;
    private readonly types;
    private typeIndex;
    private rows;
    private cols;
    /** ホストが握ったオプション（こちらが `DO` を返したもの） */
    private readonly hostWill;
    /** こちらが握ったオプション（`WILL` を返したもの） */
    private readonly weWill;
    /** **IBM i の見分け**——`DO NEW-ENVIRON` を出してくるのは IBM i（5250 / 3270 と同じ） */
    private sawNewEnviron;
    private buf;
    constructor(transport: Transport, opts?: VtTelnetOptions);
    /** ホストが `ECHO` を握ったか＝**文字モードが成立しているか** */
    get hostEchoes(): boolean;
    get negotiatedBinary(): boolean;
    get isIbmI(): boolean;
    /** いま申告している端末タイプ */
    get terminalType(): string;
    /**
     * 受け取ったバイト列から交渉を抜き、**アプリのデータだけ**を返す。
     * `IAC IAC` は 1 つの 0xFF に戻す。
     */
    receive(data: Uint8Array): Uint8Array;
    /** `IAC SE` の位置（見つからなければ -1） */
    private findSubnegotiationEnd;
    private negotiate;
    /** こちらが提供できるもの */
    private weCanDo;
    /** ホストに握らせてよいもの。**`ECHO` と `SGA` が文字モードの本体** */
    private weAccept;
    private subnegotiate;
    /**
     * NEW-ENVIRON の `SEND` に応える。
     *
     * **要求された変数を選り分けず、こちらが申告したいものを `IS` で返す**
     * （RFC 1572 は要求に無い変数を返すことを許す）。IBM i はこれで装置を作る。
     */
    private sendEnviron;
    /** 画面の大きさが変わったらホストへ伝える（`stty size` がこれで変わる） */
    setWindowSize(rows: number, cols: number): void;
    private sendWindowSize;
    /**
     * アプリのデータを送る。**`0xFF` は `IAC IAC` に脱出する**
     * （日本語を 8 ビットで送ると必ず出る）。
     */
    sendData(bytes: Uint8Array): void;
    private send;
}
//# sourceMappingURL=telnet.d.ts.map