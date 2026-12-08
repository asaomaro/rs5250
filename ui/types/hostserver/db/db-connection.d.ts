import type { TcpKeepAliveOptions } from "@ts5250/base";
import { type HostTlsOptions } from "../transport/host-connection.js";
import { type Reply } from "../datastream.js";
import { DB_TEMPLATE_LEN, type DbTemplate } from "./db-datastream.js";
/** 本実装が使う RPB ハンドル。1 接続 1 RPB で足りる */
export declare const USE_SUPER_EXTENDED_FORMATS = 242;
export interface DbConnectOptions {
    host: string;
    user: string;
    password: string;
    /** 明示ポート。未指定なら resolvePort か既定ポート */
    port?: number;
    tls?: boolean | HostTlsOptions;
    /**
     * **TCP キープアライブを入れるか**（既定 false。ACS 同梱の `jt400` も既定で入れない——`SocketProperties` の `keepAlive` は設定しなければ JVM の既定）。
     * 入れると一時的な回線断で無通信のあいだに探査が失敗して接続が落ちる（Windows は 10 秒ほど）。**常駐の待ち受け**（DTAQ の `wait=-1`・メッセージ待ち）が
     * 途中の機器に無通信の接続を落とされる環境だけ true にする（セッション設定 `keepAlive`。`20260930-hostserver-keepalive-off`）
     */
    keepAlive?: boolean;
    keepAliveOptions?: TcpKeepAliveOptions;
    /** true でポートマッパー(449)に問い合わせる。既定 false */
    resolvePort?: boolean;
    timeoutMs?: number;
    /**
     * LOB フィールドしきい値（バイト）。**これ以下の LOB は行データに載って返る**
     * （＝ロケーター経由の追加往復が 0 になる）。超えたものはロケーター。
     *
     * **既定は 0＝常にロケーター**。上げると静かにメモリを食う（`LOB_FIELD_THRESHOLD` の注記）。
     * 原典（JTOpen）の既定は 32,768 だが、こちらは**明示的に指定したときだけ**上げる。
     * 原典に合わせて **15,728,640 で頭打ち**にする（公表の 16,777,216 は通らない）。
     */
    lobFieldThreshold?: number;
}
/** database サーバーとの接続。要求の往復と RPB を持つ */
/** database の応答。template（戻りコード）を保持する */
export interface DbReply extends Reply {
    dbTemplate: DbTemplate;
}
export declare class DbConnection {
    private readonly conn;
    readonly host: string;
    readonly port: number;
    /**
     * この接続を処理している IBM i 側のジョブ（`832122/QUSER/QZDASOINIT`）。
     * **障害切り分けで実機のジョブと突き合わせる**のに使う。
     * 相手が返さなければ undefined。
     */
    readonly jobName?: string | undefined;
    private closed;
    private busy;
    private constructor();
    static connect(opts: DbConnectOptions): Promise<DbConnection>;
    /**
     * 要求を送り、応答を返す。template のエラーはここで例外にする
     * （SQL 固有のエラーは SQLCA パラメータに載るため呼び出し側で解釈する）。
     */
    request(opts: {
        reqId: number;
        orsBitmap?: number;
        params: {
            cp: number;
            value: Uint8Array;
        }[];
        /** template のエラーを呼び出し側で扱う場合に true */
        allowTemplateError?: boolean;
        /**
         * パラメータマーカー・ディスクリプタのハンドル（template のオフセット 16）。
         *
         * **RPB ハンドル（オフセット 14）とは別の欄**である。原典も
         * `writeTemplate(parms, orsBitmap, pmHandle, rpbHandle)` と分けて書く。
         * ここを RPB ハンドルと取り違えると、準備した文を見失って
         * 「エラーにならないのに何も起きない」状態になる（スパイクで踏んだ）。
         */
        parameterMarkerHandle?: number;
    }): Promise<DbReply>;
    /**
     * 日付・時刻の書式を ISO に固定する。
     *
     * 値は書式化済みの文字列として行バッファに入るため、**書式が分からないと解釈できない**。
     * ジョブの既定に任せると年が 2 桁になり世紀が失われるので、接続時に明示する。
     */
    private setServerAttributes;
    /**
     * RPB を作る。接続ごとに 1 回。
     * **作る RPB のハンドルは template の RPB ハンドル欄で指定する**（パラメータではない）。
     */
    private createRpb;
    /**
     * 問い合わせの実行区間を占有する。
     *
     * 文名・カーソル名は接続ごとに固定なので、**同じ接続で問い合わせを重ねると踏み合う**。
     * とくに逐次取得は行の合間に制御を返すため、消費側が反復の途中で別の問い合わせを
     * 開始できてしまう。ここで明示的に弾いて、静かにデータが混ざるのを防ぐ。
     */
    acquire(): () => void;
    close(): void;
    get isClosed(): boolean;
}
/**
 * LOB フィールドしきい値を送れる範囲に丸める。
 *
 * **未指定・0 以下・非有限は 0**（＝常にロケーター）。上げるのは明示指定のときだけ
 * ——既定で上げると、大きな LOB を持つ表を引いた瞬間に静かにメモリを食う。
 * 上限は原典と同じ 15,728,640（`MAX_LOB_FIELD_THRESHOLD` の注記）。
 *
 * **export はテストの取っ手**（`index.ts` には出さない）。境界の丸めは
 * 接続を張らずに固めたい——実機に当てないと確かめられない部分と分けておく。
 */
export declare function clampLobThreshold(value: number | undefined): number;
export { DB_TEMPLATE_LEN };
//# sourceMappingURL=db-connection.d.ts.map