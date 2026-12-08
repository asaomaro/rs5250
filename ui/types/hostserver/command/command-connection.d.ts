import type { TcpKeepAliveOptions } from "@ts5250/base";
/**
 * コマンドサーバー（QZRCSRVS）への接続と、CL コマンド実行・プログラム呼び出し。
 *
 * 手順:
 *   1. signon サーバーへ接続してパスワードレベルを得る（用が済んだら閉じる）
 *   2. コマンドサーバー（0xE008）へ接続し `0x7001`→`0x7002` で認証する
 *   3. **交換属性（0x1001）を送る** — データストリームレベルが分からないと
 *      コマンド文字列の書式を決められない。呼び出し側に忘れさせないため手順に組み込む
 *
 * 参照: JTOpen(jtopenlite) の CommandConnection に対応する。
 */
import { As400Error } from "@ts5250/base";
import { type HostTlsOptions } from "../transport/host-connection.js";
import { type CommandServerInfo, type ProgramParameter } from "./command-datastream.js";
import { type HostMessage } from "./command-message.js";
export interface CommandConnectOptions {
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
export interface CommandResult {
    /**
     * 戻りコードが 0 か。
     * **メッセージの有無で判断してはいけない**——成功したコマンドでも
     * 情報メッセージ（重大度 0）が返る（例 CPC2101 "Library list changed."）。
     */
    success: boolean;
    returnCode: number;
    messages: HostMessage[];
}
/** コマンド失敗。メッセージを**型として**公開する */
export declare class CommandError extends As400Error {
    readonly command: string;
    readonly result: CommandResult;
    constructor(command: string, result: CommandResult);
    /** 最初のエラー以上のメッセージ（原因を指していることが多い） */
    get primary(): HostMessage | undefined;
}
export declare class CommandConnection {
    private readonly conn;
    readonly info: CommandServerInfo;
    readonly host: string;
    readonly port: number;
    /**
     * ホストの版。`(V << 16) + (R << 8) + M`。
     *
     * signon サーバーが返す値をそのまま持つ。PCML の `minvrm` / `maxvrm` は
     * **引数の本数を変える**ので、これが無いと版つきの記述を安全に扱えない。
     */
    readonly hostVrm: number;
    private closed;
    private constructor();
    static connect(opts: CommandConnectOptions): Promise<CommandConnection>;
    /**
     * CL コマンドを実行する。**失敗しても例外にせず結果で返す**
     * （呼び出し側がメッセージを見て判断できるように）。
     */
    run(command: string): Promise<CommandResult>;
    /** 失敗を例外にする版。呼び出し側で分岐したくない場合に使う */
    runOrThrow(command: string): Promise<CommandResult>;
    /**
     * プログラムを呼び出す。
     *
     * 出力パラメータの値は**呼び出し順に対応する配列**で返る
     * （入力専用・NULL の位置は undefined）。
     */
    call(program: string, library: string, params: readonly ProgramParameter[], opts?: {
        /**
         * **この 1 往復だけ**の read タイムアウト（ミリ秒。`0` で無効＝無限に待つ）。
         *
         * 待つプログラム（`QMHRCVM` の待ち時間つき受信など）を呼ぶために要る——
         * 既定は 20 秒なので、それより長く待つ呼び出しはソケットが先に切る。
         *
         * **接続既定は変えない**（同じ接続の他の呼び出しまで永久に待つようになる）。
         * 相手が黙って消えた場合は TCP キープアライブが拾う（`transport/host-connection.ts`）。
         */
        readTimeoutMs?: number;
    }): Promise<{
        result: CommandResult;
        outputs: (Uint8Array | undefined)[];
    }>;
    close(): void;
    get isClosed(): boolean;
    private assertOpen;
    /**
     * 応答から戻りコードとメッセージを取り出す。
     *
     * @param strictReturnCode コマンド実行のように取りうる値が決まっている場合 true。
     *   プログラム呼び出しは 0 以外に様々な値を返すため false にする
     *   （実機で `QGYOLSPL` が 0x0501 を返すのを観測した）。
     */
    private toResult;
}
//# sourceMappingURL=command-connection.d.ts.map