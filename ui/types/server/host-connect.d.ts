import type { TcpKeepAliveOptions } from "@ts5250/base";
import { CommandConnection, DbConnection, IfsConnection, NetPrintConnection, DtaqConnection } from "@ts5250/hostserver";
import { type ConnectOptions } from "@ts5250/tn5250";
/** ホストサーバー接続に必要な最小の資格情報。core の 4 種すべてがこの形を含む */
export interface HostServerAuth {
    host: string;
    user: string;
    password: string;
    tls?: boolean | {
        rejectUnauthorized?: boolean;
        ca?: string | string[];
    };
    /** TCP キープアライブ（既定 false＝ACS 同梱の `jt400` と同じ。常駐の待ち受けが途中の機器に落とされる環境だけ。`20260930-hostserver-keepalive-off`） */
    keepAlive?: boolean;
    keepAliveOptions?: TcpKeepAliveOptions;
}
/**
 * 5250 の接続設定からホストサーバー用の資格情報を取り出す。
 *
 * `tls` は **boolean へキャストしない**。`ConnectOptions.tls` は
 * `boolean | { rejectUnauthorized?, ca? }` で、core 側の `HostTlsOptions` と同じ形をしている。
 * 旧 `host-lists.ts` は `opts.tls as boolean` としており、実行時はオブジェクトがそのまま
 * 渡って動いていたが型が実態と食い違っていた（証明書検証の設定を落としているように読める）。
 */
export declare function hostAuthFrom(opts: ConnectOptions): HostServerAuth;
/** コマンドサーバー接続（CL 実行・プログラム呼び出し・各種一覧の土台） */
export declare function openCommand(opts: ConnectOptions): Promise<CommandConnection>;
/** database サーバー接続（SQL） */
export declare function openDb(opts: ConnectOptions, lobFieldThreshold?: number): Promise<DbConnection>;
/**
 * ネットワークプリントサーバー接続（スプールの取得）。
 *
 * `ccsid` は SCS のデコードに使う（既定 273）。5250 側の `ccsid` を既定に流用**しない**——
 * 5250 の CCSID は画面の文字変換用で、スプールの SCS とは別の設定である
 * （`20260718-hostserver-spool` で「経路によって扱いが違う」と指摘され、明示指定できるようにした経緯）。
 */
export declare function openNetPrint(opts: ConnectOptions, ccsid?: number): Promise<NetPrintConnection>;
/** IFS ファイルサーバー接続 */
export declare function openIfs(opts: ConnectOptions): Promise<IfsConnection>;
/** データ待ち行列サーバー接続（送受信・作成・クリア・削除・属性） */
export declare function openDtaq(opts: ConnectOptions): Promise<DtaqConnection>;
//# sourceMappingURL=host-connect.d.ts.map