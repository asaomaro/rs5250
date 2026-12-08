import type { TcpKeepAliveOptions } from "@ts5250/base";
import { Emitter } from "./emitter.js";
import type { Transport } from "../transport/types.js";
import { type LogicalPage } from "@ts5250/scs";
/** 受信した 1 スプール（帳票）。ジョブ完了ごとに 1 件。 */
export interface SpoolReport {
    id: string;
    pages: LogicalPage[];
    /** 受信した SCS 生バイト（保存/将来の PDF 変換用） */
    raw: Uint8Array;
}
export interface PrinterConnectOptions {
    host?: string;
    port?: number;
    tls?: boolean | {
        rejectUnauthorized?: boolean;
        ca?: string | string[];
    };
    /** 仮想プリンターデバイス名。省略時はホスト採番（QPADEVxxxx） */
    /** 装置名。表示セッションと同じく置換記号を展開して大文字で送る（`%` は `P`。`telnet/device-name.ts`） */
    deviceName?: string | undefined;
    /** 置換記号の展開に使う機械名・利用者名（`&COMPN` / `&USERN`） */
    deviceNameEnv?: {
        computerName?: string;
        userName?: string;
    } | undefined;
    /** 記号の無い装置名でも、使用中なら末尾の数字を繰り上げて答え直す（当 PJ の `deviceNameRetry`） */
    deviceNameRetry?: boolean | undefined;
    /**
     * **TCP キープアライブを入れるか**（既定 false。ACS はプリンターも端末と同じ設定 `SESSION_KEEPALIVE`〔既定 false〕）。入れると、一時的な回線断で無通信のあいだに探査が
     * 失敗して接続が落ちる（Windows は 10 秒ほど）。**途中の機器が無通信の接続を落とす環境**（常駐プリンターが 15 分のアイドルで届かなくなる実測。`transport/tcp.ts`）だけ true にする
     * （`20260930-printer-keepalive-off`）
     */
    keepAlive?: boolean | undefined;
    keepAliveOptions?: TcpKeepAliveOptions;
    /**
     * 自動サインオンの代替パスワードを作る関数（渡せば ACS と同じく暗号化して送る。`telnet.ts` の `passwordSubstitute`）。
     * 計算は QPWDLVL で分かれ、その値はサインオン・サーバーに聞く——このパッケージはホストサーバーに依存しないので呼び出し側が渡す
     */
    passwordSubstitute?: ((serverSeed: Uint8Array) => Promise<{
        clientSeed: Uint8Array;
        substitute: Uint8Array;
    }>) | undefined;
    user?: string | undefined;
    password?: string | undefined;
    /** SBCS=37/273…。DBCS(1399) は後続対応 */
    ccsid?: number;
    /**
     * ホスト側で印刷データへ変換させる（Host Print Transform）。
     *
     * **指定すると届くのは SCS ではなく、その機種の印刷データ（PCL 等）になる。**
     * 実プリンターへそのまま流せる代わりに、当アプリでは中身を解釈できない
     * （帳票のページは作られず `raw` だけが載る）。値はプリンター機種（"*HP4" 等）。
     *
     * 装置に IGC などの能力が無くて書き出せない帳票も、変換を通せばホストが処理できる。
     */
    transformTo?: string;
    /** セッション ID（server が randomUUID を渡す。省略時は連番）。推測不能化のため */
    id?: string;
    connectTimeoutMs?: number;
    negotiationTimeoutMs?: number;
    /** テスト注入（ReplayTransport 等）。指定時は host 不要 */
    transport?: Transport;
    warn?: (message: string) => void;
    /**
     * **帳票を確定したとき、ホストへ応答する前に待つもの**（`20260921-printer-hold-response`）。
     *
     * ACS は印刷先へ書き終えてから応答し、書けなければ応答を止めて利用者の再試行・取消を待つ
     * （`PSNVT5250P.sendPrintData` → `processPrinterError`）。応答が来るまでホストの書き出しプログラムは待つので、
     * 出力に失敗しても**スプールは印刷済みにならない**（SAVE(*NO) でも消えない）。当 PJ の実際の出力（PDF・自動印刷）は
     * ジョブの終わりにサーバーが行うので、その成否をここで待つ。返した Promise が解決したら応答する（拒否でも応答する）。
     * 待っている間に届いたレコードは溜めて、応答のあとに順に処理する（ACS も同じスレッドで待つので先へ進まない）。
     * 指定が無ければ従来どおりすぐ応答する。
     *
     * **CLEAR で閉じた帳票（`cleared`）は待たない**（呼ぶが、返り値を待たずに CLEAR_PROCESSED を返す）。ACS がエラーで止まるのは
     * データを書くとき（`sendPrintData`）だけで、ジョブを閉じるときの失敗（`closePrinterIfRequired`）は記録するだけ。
     * CLEAR はホストが途中のジョブを取り消す・保留する合図で、スプールはホストに残る——止めても守るものが無い
     */
    respondAfter?: (report: SpoolReport, ctx: {
        cleared: boolean;
    }) => Promise<void> | void;
    /**
     * 帳票の連番を採る（`SpoolReport.id` の `spool-<n>`）。無ければ接続ごとに 1 から。
     * **張り直す側が渡す**——接続ごとに 1 から振ると、張り直した後の帳票が前の接続の帳票と同じ id になり、
     * id ごとに持つ出力の結果（server の `outputStatuses`）が取り違えられる
     */
    nextReportSeq?: () => number;
}
interface PrinterSessionEvents extends Record<string, unknown[]> {
    report: [SpoolReport];
    status: [{
        startupCode: string;
        connected: boolean;
    }];
    closed: [string];
}
/**
 * TN5250E プリンターセッション。ホストのスプール出力を SCS として受信し、論理ページに展開して
 * ジョブ完了ごとに `report` を発火する。表示セッション（Session5250）とは別系統。
 *
 * 交渉・GDS 封筒・print-complete 応答は tn5250 lp5250d/printsession.c に準拠し、実機（PUB400）で
 * I902（Session successfully started）と実 SCS 受信を確認済み。IBMFONT/IBMTRANSFORM を申告しないと
 * デバイス作成が 8925 で失敗するため、交渉時に必ず送る。
 */
export declare class PrinterSession extends Emitter<PrinterSessionEvents> {
    private readonly opts;
    readonly id: string;
    private telnet;
    private readonly warn;
    private readonly codec;
    private readonly decoder;
    /** HPT で受けているか。true なら受信データは SCS ではないので解釈しない */
    private readonly transformed;
    private started;
    private startupCodeValue;
    private jobBytes;
    /**
     * **いまの応答**（ACS `DS5250.response_string`）。レコードを処理するたびに、決まっていればこれを返す。
     * ACS は**一度決まった応答を消さない**——データを書くと NO_ERROR、CLEAR で CLEAR_PROCESSED になり、以後の
     * レコード（ジョブの終わりなど、応答を変えないもの）にも同じものを返す。起動の直後は何も返さない。
     */
    private response;
    private closed;
    private readonly reportList;
    private seq;
    private constructor();
    static connect(opts: PrinterConnectOptions): Promise<PrinterSession>;
    private onStartup;
    get startupCode(): string;
    /**
     * **ホストが実際に割り当てた装置名**（起動応答の装置名。無ければ送った名前）。置換記号の展開・大文字化・使用中での答え直しの後の名前で、
     * 設定の値とは違いうる（`20260921-device-name-acs`）。装置名＝OUTQ を使う側（スプールの救出）はこれを見る
     */
    get deviceName(): string | undefined;
    private startupDevice;
    /** 8902 を受けて次の名前で答え直している最中の拒否の文言（時間切れ・切断で理由を失わないため。表示セッションと同じ） */
    private retriedRejection;
    reports(): readonly SpoolReport[];
    disconnect(): void;
    /** 応答を待たせている間（`respondAfter`）に届いたレコード。応答のあとに順に処理する */
    private held;
    private onRecord;
    private handleRecord;
    private handleStartup;
    private finishJob;
    private handleClose;
}
export {};
//# sourceMappingURL=printer-session.d.ts.map