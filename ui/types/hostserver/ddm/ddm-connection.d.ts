import type { TcpKeepAliveOptions } from "@ts5250/base";
import type { HostTlsOptions } from "../transport/host-connection.js";
import { type DdmMessage } from "./ddm-datastream.js";
import { buildRecordLayout, type ColumnLayoutInput, type RecordLayout } from "./record-layout.js";
export interface DdmConnectOptions {
    host: string;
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
/** 開いたファイルのハンドル。`recordIncrement - recordLength` が NULL 指標マップ */
export interface DdmFile {
    library: string;
    file: string;
    member: string;
    /** 宣言名（DCLNAM）。接続内で一意 */
    dclNam: Uint8Array;
    recordLength: number;
    recordIncrement: number;
    nullFieldByteMapOffset: number;
    /**
     * 1 バッチに実際に詰める件数。**open の応答が来てから決まる**——
     * 要求値・形式上の上限（32767）・`recordIncrement` から決まる上限の最小。
     */
    effectiveBatchSize: number;
}
export declare class DdmConnection {
    private readonly transport;
    readonly host: string;
    readonly port: number;
    private closed;
    private correlation;
    private constructor();
    private nextCorrelation;
    /** DCLNAM は EBCDIC の数字 8 桁（接続内の連番）。原典 `generateDCLNAM` に対応 */
    private nextDclNam;
    static connect(opts: DdmConnectOptions): Promise<DdmConnection>;
    /** EXCSAT → ACCSEC → SECCHK（research F1） */
    private handshake;
    /**
     * ファイルを**書き込み用に**開く。
     * 読み取りは扱わない（SQL があるため。spec D3）。
     */
    open(library: string, file: string, opts?: {
        member?: string;
        recordFormat?: string;
        blockingFactor?: number;
    }): Promise<DdmFile>;
    /**
     * レコードを 1 件追記する。
     *
     * ⚠ **巻き戻らない**——コミット制御を使っていないため、失敗しても
     * それまでに書いたレコードは残る。
     */
    write(file: DdmFile, record: DdmRecord | Uint8Array): Promise<void>;
    /**
     * レコードをまとめて追記する。**1 バッチ = 1 往復**なので、
     * 往復数は件数ではなくバッチ数になる（実機は 1 往復 4〜7 秒）。
     *
     * ⚠ **巻き戻らない**。途中のバッチで失敗したとき、そのバッチの何件目まで
     * 確定したかは**ホストの応答から特定できない**。よって「n 行目で失敗」とは言わず、
     * 確定した件数と、確定したか不明な範囲を分けて返す（design DD4）。
     */
    writeAll(file: DdmFile, records: readonly DdmRecord[]): Promise<WriteAllResult>;
    /** S38PUTM ＋ S38BUF を 1 往復で送る（1 件でも N 件でも同じ経路） */
    private sendBatch;
    /** ファイルを閉じる。ホストからのメッセージを返す */
    close(file: DdmFile): Promise<DdmMessage[]>;
    /** チェインされた後続フレームを読み捨てる */
    private drain;
    private assertOpen;
    disconnect(): void;
    get isClosed(): boolean;
}
/**
 * レコード配置に従って値をバイト列に詰める。
 *
 * 値は**列の宣言順**で渡す。数が合わなければ失敗させる（黙って詰めない）。
 */
export interface WriteAllResult {
    /** **成功が確定したバッチ**までの累計行数（確実に書けた下限） */
    committedRows: number;
    /**
     * 失敗したバッチの行範囲（1 始まり）。この範囲は**書けたか書けなかったか不明**。
     * 成功時は付かない。
     */
    uncertainRange?: {
        from: number;
        to: number;
    };
    /** 失敗の理由（`uncertainRange` があるときのみ） */
    error?: string;
}
export interface DdmRecord {
    /** 固定部のバイト列（recordLength ぶん） */
    data: Uint8Array;
    /** 列ごとの NULL かどうか。**指標マップに反映される**（列の宣言順） */
    nulls: boolean[];
}
export declare function buildDdmRecord(layout: RecordLayout, values: readonly (string | number | bigint | null)[]): DdmRecord;
export { buildRecordLayout, type ColumnLayoutInput, type RecordLayout };
/**
 * ACCSEC。SECMEC はパスワードレベル 2 以上なら SHA（8）、0/1 なら DES（6）、SECTKN にクライアント乱数 8 バイト
 * （jt400 `DDMACCSECRequestDataStream` の `useStrongEncryption`＝`passwordLevel >= 2`）
 */
export declare function buildAccsec(clientSeed: Uint8Array, passwordLevel: number): Uint8Array;
/** SECCHK。USRID は EBCDIC 10 バイト、PASSWORD は置換値 */
export declare function buildSecchk(userEbcdic: Uint8Array, substitute: Uint8Array): Uint8Array;
/**
 * 1 バッチに詰められる最大件数。
 *
 * S38BUF の LL は **2 バイト**で、外側フレームが `total + 10`、内側が `total + 4` を書く
 * （原典 `sendS38BUFRequest`）。よって `N * recordIncrement + 10 <= 65535`。
 * 加えて原典が `batchSize & 0x7FFF` で丸めるので 32767 件が形式上の上限。
 */
export declare function maxBatchSize(recordIncrement: number): number;
/** 要求値・形式上の上限・レコード長から決まる上限の最小 */
export declare function effectiveBatchSizeFor(requested: number, recordIncrement: number): number;
//# sourceMappingURL=ddm-connection.d.ts.map