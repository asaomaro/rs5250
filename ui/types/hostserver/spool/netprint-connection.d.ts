import type { TcpKeepAliveOptions } from "@ts5250/base";
import { type LogicalPage } from "@ts5250/scs";
import { type HostTlsOptions } from "../transport/host-connection.js";
import type { SpoolId } from "./spool-types.js";
/** スプールに付いたメッセージ（MSGW の中身） */
export interface SpoolMessage {
    /** 例 "CPA3394" */
    id: string;
    text: string;
    help: string;
    /** 応答に使うハンドル。取得できない場合は応答できない */
    handle?: Uint8Array;
}
export interface NetPrintConnectOptions {
    host: string;
    /** SCS の CCSID。既定 273。日本語環境では 930 / 939 / 5035 を指定する */
    ccsid?: number;
    user: string;
    password: string;
    port?: number;
    tls?: boolean | HostTlsOptions;
    /**
     * **TCP キープアライブを入れるか**（既定 false。ACS 同梱の `jt400` も既定で入れない——`SocketProperties` の `keepAlive` は設定しなければ JVM の既定）。
     * 入れると一時的な回線断で無通信のあいだに探査が失敗して接続が落ちる（Windows は 10 秒ほど）。**常駐の待ち受け**（DTAQ の `wait=-1`・メッセージ待ち）が
     * 途中の機器に無通信の接続を落とされる環境だけ true にする（セッション設定 `keepAlive`。`20260930-hostserver-keepalive-off`）
     */
    keepAlive?: boolean;
    keepAliveOptions?: TcpKeepAliveOptions;
    resolvePort?: boolean;
    timeoutMs?: number;
}
export declare class NetPrintConnection {
    private readonly conn;
    readonly host: string;
    readonly port: number;
    /** SCS の解釈に使う CCSID */
    readonly ccsid: number;
    /** メッセージ文字列の CCSID（サインオンが申告したサーバー CCSID） */
    private readonly messageCcsid;
    private closed;
    private constructor();
    static connect(opts: NetPrintConnectOptions): Promise<NetPrintConnection>;
    /** スプールを指すコードポイント（属性の集まり） */
    private spoolIdCodePoint;
    /**
     * 1 往復。許容する戻りコード以外なら例外にする。
     * READ の終端（`readEof`）はエラーではないため、呼び出し側で許容できるようにする。
     */
    private exchange;
    /**
     * スプールの生バイト列（SCS）を読む。
     *
     * ネットワーク印刷サーバーが返すのは**印刷用の SCS ストリーム**であって
     * テキストではない。テキストが欲しい場合は `readSpooledPages` を使う。
     *
     * 権限の範囲でしか読めない——他人のスプールは開けない。
     */
    readSpooledFileRaw(id: SpoolId): Promise<Uint8Array>;
    private readSpooled;
    /**
     * スプールを論理ページとして読む。
     *
     * **push 型（`PrinterSession`）と同じ `ScsDecoder` を使う**——
     * 同じ SCS を同じ規則で解釈するため、経路が違っても結果が揃う。
     *
     * @param ccsid SCS の文字コード。既定はサーバーの CCSID に合わせて指定する
     */
    readSpooledPages(id: SpoolId, opts?: {
        ccsid?: number;
    }): Promise<LogicalPage[]>;
    /** 論理ページを行の配列にする（ページ区切りは失われる） */
    readSpooledText(id: SpoolId, opts?: {
        ccsid?: number;
    }): Promise<string[]>;
    /**
     * スプールに付いているメッセージを取得する（MSGW の検出）。
     *
     * 状態が `MESSAGE_WAIT` のスプールは、応答待ちのメッセージを持つ。
     * メッセージが無い場合は undefined を返す（`RET_SPLF_NO_MESSAGE`）。
     *
     * ---
     * **⚠ 実際の MSGW に対しては未検証。**
     *
     * 開発環境（PUB400）では writer を常駐させられず、MSGW 状態を作れなかった
     * （特殊権限が `*NONE`、`STRPRTWTR` が `CPF3464` で弾かれる）。
     * 「メッセージが無い」経路は実機で確認済みで、要求/応答のバイト構成は妥当だが、
     * **メッセージが有る場合に期待どおり解析できるかは確かめられていない**。
     * 権限のある環境で最初に使うときは、結果を検証してから頼ること。
     */
    retrieveMessage(id: SpoolId): Promise<SpoolMessage | undefined>;
    /**
     * メッセージに応答する（MSGW の解除）。
     *
     * **`retrieveMessage` が返したハンドルが必要**。権限が足りない場合は失敗する。
     *
     */
    answerMessage(message: SpoolMessage, reply: string): Promise<void>;
    /**
     * スプールを削除する。
     *
     * **取り消せない。** 呼ぶのは利用者が明示的に「取得後に削除する」を選んだときだけにする
     * （既定は保留＝残す）。中身を届ける前に呼んではいけない——読めていないのに消すと帳票が失われる。
     */
    deleteSpooledFile(id: SpoolId): Promise<void>;
    close(): void;
    get isClosed(): boolean;
    private assertOpen;
}
/**
 * NUL 終端の EBCDIC 文字列を読む。
 *
 * `ccsid` を渡さないと 37 で読む——**日本語ホストでは本文が化ける**ので、
 * メッセージのようにジョブの文字コードで来るものは接続が申告した CCSID を渡すこと。
 */
export declare function decodeNpString(raw: Uint8Array | undefined, ccsid?: number): string;
//# sourceMappingURL=netprint-connection.d.ts.map