import type { Transport } from "../transport/types.js";
import { type DeviceNameEnv } from "./device-name.js";
export interface TelnetOptions {
    /** 端末タイプ名（例 IBM-3179-2）。TERMINAL-TYPE IS で回答する */
    terminalType: string;
    /**
     * RFC 4777 デバイス名（NEW-ENVIRON の USERVAR DEVNAME）。省略時はホスト採番。
     * **ACS と同じく置換記号を展開し、大文字にして送る**（`device-name.ts`。聞かれるたびに `=` の番号が進む）
     */
    deviceName?: string | undefined;
    /** 置換記号の展開に使う外の値（機械名・利用者名・プリンターか） */
    deviceNameEnv?: DeviceNameEnv | undefined;
    /** 当 PJ の `deviceNameRetry`: 記号の無い名前でも、使用中なら末尾の数字を繰り上げて答え直す */
    deviceNameRetry?: boolean | undefined;
    /**
     * **自動サインオンの代替パスワードを作る**（ホストの SEND のサーバーのシードを受け取り、自分のシードと代替パスワードを返す）。
     * 渡せば ACS と同じく暗号化して送る。無ければ従来どおり平文。計算（QPWDLVL ごとの DES・SHA）は呼び出し側が持つ
     * （server が `@ts5250/hostserver` の `bypassSignonSubstitute` で作る）
     */
    passwordSubstitute?: ((serverSeed: Uint8Array) => Promise<{
        clientSeed: Uint8Array;
        substitute: Uint8Array;
    }>) | undefined;
    /** RFC 4777 自動サインオン: ユーザープロファイル（USER 変数）。password と併せて指定（**password が無ければ送らない**。ACS と同じ） */
    user?: string | undefined;
    /**
     * RFC 4777 自動サインオン: パスワード。user と併せて指定すると NEW-ENVIRON で
     * IBMRSEED（ゼロシード）＋IBMSUBSPW（非暗号化パスワード）を送る（decisions.md D3）。
     * ゼロシードのためパスワードは平文で送られる（暗号化＝非ゼロシードは将来拡張）。
     */
    password?: string | undefined;
    /**
     * RFC 2877 の USERVAR KBDTYPE / CODEPAGE / CHARSET。クライアントの EBCDIC コードページを
     * ホストに申告する。ホストはこの値で仮想デバイスを作り、ジョブ CCSID との差を変換する。
     * 申告しないとホストはシステム既定を使うため variant 文字（'@' 等）が食い違う
     * （PUB400 実機で確認: 無申告だと '@' 入りパスワードが化けて CPF1120）。
     * KBDTYPE は必須。CODEPAGE/CHARSET だけでは PUB400 は反応しない。
     */
    kbdType?: string | undefined;
    codePage?: number | undefined;
    charSet?: number | undefined;
    /**
     * **DEVNAME の後ろに、この順で送る USERVAR**（`20260921-printer-acs-declaration`）。
     * プリンターは ACS の組（`NVT5250.userVarPRTSB` ほか）をそのまま並べて渡す——個別の口（ibmFont 等）を
     * 組み合わせる形では、ACS に無い変数を混ぜたり並びが違ったりする（実機で当 PJ の組だけ 8925・CPA3303 になった）。
     * `value` を省くと値なし（`IBMFORMFEED`）。`raw` は値を生のバイトで送る（用紙入れの ESC＋0x00）。
     */
    userVars?: readonly UserVar[] | undefined;
    /**
     * IBMSENDCONFREC=YES を送るか（既定 true）。**プリンターは送らない**——ACS は `startupResponse = false` にする
     * （`NVT5250.getHostDeviceOptions`）。プリンターの起動応答は申告しなくても届く（実機・PUB400 で I902 を確認）。
     */
    sendConfRec?: boolean | undefined;
    /**
     * **関連付けプリンターの装置名**（表示セッション。`20260921-associated-printer`）。Java の `trim()` で空でなければ、応答の**最後に**
     * `USERVAR IBMASSOCPRT` として送る——ACS `NVT5250` は変数表の最後（IBMSENDCONFREC の後ろ）に積み、値は空白も大文字小文字も
     * そのまま書く（実測でも同じ。ホストはジョブの印刷装置をその装置にする。存在しない名前だと起動応答を I901 にして接続は通す）
     */
    associatedPrinter?: string | undefined;
}
/** NEW-ENVIRON で送る USERVAR 1 つ（`TelnetOptions.userVars`） */
export interface UserVar {
    name: string;
    value?: string | undefined;
    raw?: readonly number[] | undefined;
}
/**
 * telnet 層（design: RFC 1205 の telnet 層と SC30-3533 のデータストリーム層の文書境界に一致させる）。
 * - IAC ネゴシエーション（BINARY/SGA/TERMINAL-TYPE/EOR/NEW-ENVIRON）に応答する
 * - IAC エスケープを解除し、IAC EOR 区切りの完全な 5250 レコードだけを onRecord に渡す
 * - sendRecord は IAC エスケープ＋IAC EOR 付与を行う
 */
export declare class TelnetLayer {
    private readonly transport;
    private readonly opts;
    private state;
    private negCmd;
    private record;
    private sb;
    private recordFn;
    /**
     * **交渉が済むまでに届いた通常データ（NVT のテキスト）**の溜めと渡し先（`nvt-text.ts`）。BINARY か EOR の交渉に応じるまでが対象で、
     * ACS `NVT5250.process_outbound` も両方の状態（`optstate[0]`・`optstate[25]`）のどちらも成立していない間は 5250 のレコードとして扱わない
     */
    private nvtBuf;
    private nvtFn;
    private binaryOn;
    private eorOn;
    /** 装置名（聞かれるたびに次を出す。`deviceName` が無ければ無い） */
    private readonly devNames;
    constructor(transport: Transport, opts: TelnetOptions);
    /** 最後に送った装置名（展開・大文字化の後）。まだ送っていなければ指定のまま */
    get deviceName(): string | undefined;
    /**
     * 装置が使用中（8902）と言われたとき、**同じ接続の中で別の名前で答え直せるか**。ホストは使用中だと
     * NEW-ENVIRON SEND で聞き直してくる（実測）ので、そのとき次の名前を送る。答え直せないなら拒否として扱う
     */
    canRetryDeviceName(): boolean;
    onRecord(fn: (record: Uint8Array) => void): void;
    /** 交渉の前に届いたテキストの渡し先。1 回の受信（IAC のコマンドで区切る）ごとに 1 度呼ばれる */
    onNvtText(fn: (text: Uint8Array) => void): void;
    private nvtMode;
    private flushNvt;
    /** 通信路が閉じたか。**交渉の返事を閉じた先へ送らない**ための門番 */
    private closed;
    onClose(fn: (reason: string) => void): void;
    onError(fn: (err: Error) => void): void;
    close(): void;
    /** 5250 レコードを IAC エスケープして IAC EOR 付きで送信する */
    sendRecord(record: Uint8Array): void;
    /**
     * **非同期の返事（暗号化した自動サインオンの IS）を作っている間は、後続の受信を溜めて処理しない**。
     * 平文なら SEND を受けた直後に IS を返し、それから端末タイプ・BINARY・EOR の交渉に答える。代替パスワードの計算を待つ間に
     * 後続へ答えてしまうと IS が交渉の後に届き、ホストは IS を待たずにサインオン画面を出した（PUB400 で実測。`20260921-encrypted-autosignon`）
     */
    private paused;
    private stash;
    private resume;
    private feed;
    private handleIac;
    /** DO→WILL/WONT・WILL→DO/DONT の応答（クライアント側はネゴを開始しない） */
    private handleOptNeg;
    private handleSubnegotiation;
    /**
     * **交渉の返事を送る。閉じた後は黙って捨てる**（`20260802-device-busy-record`）。
     *
     * ここは**受信データの処理中に呼ばれる**——ホストが交渉の途中でソケットを閉じると、
     * 既に届いていたバイトの処理が続き、閉じた通信路へ送りに行く。
     * `TcpTransport.send` は閉じていると投げるので、その例外は
     * **ソケットのコールバックから飛び出して捕まえる相手がいない**（プロセスが落ちる）。
     *
     * 実機で、**装置名が使用中で断られたとき**に踏んだ
     * （`transport is closed` が `handleSubnegotiation` から飛んだ）。
     * 交渉の返事は相手が居てこそ意味があるので、閉じた後は送らないのが正しい。
     */
    private sendDuringNegotiation;
    private sendCmd;
    private sendSb;
}
/** NEW-ENVIRON の表の 1 行（`answerEnvSend`）。値は答えるたびに作る（DEVNAME は聞かれるたびに次の名前） */
interface EnvVar {
    name: string;
    value: () => number[];
}
/**
 * **ホストの SEND に、聞かれた順で答える**（ACS `NVT5250` の NEW-ENVIRON の応答。`20260927-telnet-rest`）。`sb` は OPT から。
 * - `VAR`（名前なし）: 自動サインオンなら `VAR USER <値>`、そうでなければ `VAR` だけ。`VAR USER` も同じ。他の名前は名前だけ返す
 * - `USERVAR`（名前なし）: 表の全部を表の順で
 * - `USERVAR <名前>`: 表にあればその変数、無ければ名前だけ返す（値の印を付けない）。`IBMRSEED` はホストのシード 8 バイトが名前の後ろに続く
 * IBM i の SEND は `USERVAR IBMRSEED<シード> VAR USERVAR` なので、自動サインオンなら答えは `IBMRSEED`・`USER`・表の全部（IBMRSEED が 2 回）、
 * そうでなければ `IBMRSEED<シードの頭>` の返し・`VAR`・表の全部（IBMRSEED は無い）になる——ACS のワイヤ
 * （`20260921-telnet-signon-vars` research F4）と同じ順。~~固定の順（DEVNAME・KBDTYPE…・USER・IBMRSEED・IBMSUBSPW）~~ だった。
 * ⚠ ACS は名前を当てた後もその名前とシードのバイトを 1 バイトずつ読み続け、シードに 0x00・0x03 があるとそこを新しい変数として答える（原典の読み）。
 * シードは乱数なので答えが壊れるだけの欠陥として写さない（decisions D2）
 */
export declare function answerEnvSend(sb: Uint8Array, table: readonly EnvVar[], user: number[] | undefined): number[];
export {};
//# sourceMappingURL=telnet.d.ts.map