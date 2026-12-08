import type { TcpKeepAliveOptions } from "@ts5250/base";
import type { IfsListResult } from "./ifs-types.js";
import { type HostConnection, type HostTlsOptions } from "../transport/host-connection.js";
export interface IfsListOptions {
    /**
     * 1 回で取る最大件数。巨大ディレクトリ対策に必須——
     * 実機の `/QSYS.LIB` は直下だけで 21,192 件あり、1 エントリ = 1 フレームで返る（research F5）。
     */
    maxCount?: number;
    /** 続きから取るときに、前回の最後のエントリの `restartId` を渡す */
    restartId?: number;
    /**
     * 受信した生フレームを覗く診断用のフック（`tools/hostserver-check` の `ifs-list --raw`）。
     *
     * **解析の前に呼ぶ**——レイアウトが想定と違って解析に失敗する場面こそダンプが要るため。
     * 生の接続を外に出さずに、レイアウトを実機で確かめ直せるようにするための口。
     */
    onRawFrame?: (frame: Uint8Array) => void;
}
/** テキスト表示・編集のための読み取り結果。内容とその文字コードのタグ */
export interface IfsTextFile {
    data: Uint8Array;
    /**
     * ファイル内容の CCSID タグ。取れなければ `undefined`（タグを持たない・OA2 が返らない場合）。
     *
     * **タグは中身を説明しているとは限らない**——我々が書いた UTF-8 のファイルに 850 が付く
     * （research F4）。復号する側は中身の推定を先に置くこと。
     */
    ccsid?: number;
}
export interface IfsConnectOptions {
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
export declare class IfsConnection {
    private readonly conn;
    readonly host: string;
    readonly port: number;
    /**
     * 交換属性でサーバーが報告したデータストリームレベル。
     * **OA2 の CCSID をどのオフセットで読むかがこれで決まる**（`parseContentCcsid`）。
     * 要求値（8）とは違う値が返る（PUB400 は 24）ので、応答の値を持ち回る。
     */
    readonly datastreamLevel: number;
    private closed;
    private constructor();
    /**
     * 既に確立した接続から組み立てる。**テスト専用**（`connect()` を使うこと）。
     *
     * signon も交換属性も行わないため、実機に対しては使えない。
     * これが無いと `listFiles` の連鎖ループ・`.`/`..` の除外・打ち切り判定・
     * 失敗時の接続破棄が**どれも単体テストできない**（実ソケットを開く経路しか無くなる）。
     *
     * module 直下の関数にできれば公開クラスの表面を増やさずに済むが、
     * **private constructor は同一 module でもクラス宣言の外からは呼べない**（TS2673）。
     * 引数の `HostConnection` 型は `index.ts` から出していないので、
     * パッケージの外からはそもそも呼び出しを書けない。
     */
    static forTesting(conn: HostConnection, datastreamLevel?: number): IfsConnection;
    static connect(opts: IfsConnectOptions): Promise<IfsConnection>;
    /** ファイルを読む（バイト列だけ。ダウンロード・zip はこちら） */
    readFile(path: string): Promise<Uint8Array>;
    /**
     * ファイルを内容の CCSID タグ付きで読む（テキストの表示・編集用）。
     *
     * **タグ取得は読み取りと同じハンドルで行う**——OA 構造体はハンドル指定でしか返らないので
     * （`buildListAttrsByHandleRequest`）、open し直すと往復が倍になる。増えるのは 1 往復だけ。
     *
     * タグが取れなくても**読み取りは続ける**。復号できるかは呼び出し側の決定表の問題で、
     * バイト列自体は返せる（ダウンロードや手動指定の道が残る）。
     */
    readTextFile(path: string): Promise<IfsTextFile>;
    /**
     * ファイルを書く（既定で無ければ作る）。**全文を置く**——渡した内容がファイルの中身になる。
     *
     * そのため OPEN は**既存を置き換える**指定で開く（`replace`）。ここを「開くだけ」にすると
     * 書き込みが先頭からの上書きになり、**元の方が長いと末尾が残る**。
     * 41 バイトのファイルに 19 バイト保存しても 41 バイトのまま、後半が旧内容という
     * 壊れ方を実機で踏んだ（編集の保存・アップロードの上書きの両方）。
     *
     * `dataCcsid` は**新規作成時に付くタグ**を決める（既存ファイルのタグは変わらない。
     * 置き換えでも実機は元のタグを保つ——`verify-browser-ifs-fileops.mjs` と
     * `research-ifs-dataccsid.mjs` の両方で確認）。
     *
     * **指定しないと中身と食い違うタグが付く。** 既定の 0 は「サーバー既定」で、
     * 中身に関係なく実機の既定が付く（実機は **1041** / PUB400 は **850**）。
     * 読む側は決定表①（中身推定）で救えるが、**他ツールから見ると嘘のタグ**になるので、
     * **どの文字コードで符号化したか分かっている経路は必ず渡すこと**
     * （`/api/host/ifs/write` のテキスト保存は渡している。`20260801-ifs-write-dataccsid`）。
     * バイナリ（base64・アップロード）は文字コードの概念が無いので渡さない。
     */
    writeFile(path: string, data: Uint8Array, opts?: {
        create?: boolean;
        dataCcsid?: number;
    }): Promise<void>;
    /**
     * ディレクトリの中身を一覧する。
     *
     * **終端は 0x8001（rc=18）の受信で判定する。連鎖指示では判定しない**——
     * 実機では最後のエントリでも連鎖指示が 0x0001 のままで 0 に落ちず、
     * 連鎖ビットで抜けようとすると来ないフレームを待ってハングする（research F1-2）。
     *
     * `.` と `..` はサーバーが返してくるので、ここで落とす。
     *
     * 件数を絞りたいときは `maxCount` を使う（受信側で打ち切ると連鎖の残骸が
     * 次の要求に混ざるため）。打ち切られたら `hasMore: true` を返すので、
     * 最後のエントリの `restartId` を次の呼び出しに渡すと続きが取れる。
     */
    listFiles(path: string, opts?: IfsListOptions): Promise<IfsListResult>;
    /**
     * ディレクトリを作る。
     *
     * **応答は 0x8001 で返るが、これはエラーを意味しない**——rc=0 が成功。
     * 既存の `replyReturnCode()` は「0x8001 ならエラー」という前提で使われているので、
     * ここでは rc を直接見る（research F2）。
     */
    makeDirectory(path: string): Promise<void>;
    /** ファイル（シンボリックリンクを含む）を削除する */
    deleteFile(path: string): Promise<void>;
    /**
     * **空の**ディレクトリを削除する。
     *
     * 中身が残っていれば rc=9 → `NOT_EMPTY` で失敗する（再帰的に消すのは呼び出し側の責任）。
     * **ファイルにこれを使わないこと**——rc=3 で「見つからない」に化ける。
     * 逆に**ディレクトリに `deleteFile` を使うと rc=13**（権限がありません）になり、
     * 原因を説明しないメッセージが出る（research F4）。
     */
    removeDirectory(path: string): Promise<void>;
    /**
     * 名前を変える。**元も先もフルパス**（プロトコル上は別フォルダへの移動も同じ要求）。
     *
     * 既定では**既存の名前を上書きしない**（rc=4 → `ALREADY_EXISTS` で失敗する）。
     */
    rename(from: string, to: string, opts?: {
        replace?: boolean;
    }): Promise<void>;
    close(): void;
    get isClosed(): boolean;
    /** 開いたハンドルから最後まで読む。終端はエラー応答で返るので例外にしない */
    private readAll;
    /**
     * 開いているファイルの内容 CCSID タグ。取れなければ `undefined`。
     *
     * **`requestStream()` を使わない**——この応答に終端フレームは来ない。連鎖指示 0 の
     * `0x8005` が 1 フレーム返って終わりで、次を待つとタイムアウトまで固まる（research F2）。
     */
    private contentCcsid;
    private open;
    /** 片付けの失敗で結果を捨てない */
    private closeQuietly;
    private assertOpen;
}
//# sourceMappingURL=ifs-connection.d.ts.map