import type { TcpKeepAliveOptions } from "@ts5250/base";
import { type KatakanaVariant } from "@ts5250/base";
import type { PcCommandRequest } from "../protocol/pc-command.js";
import type { ScreenSnapshot } from "../screen/types.js";
import { type StartupResponse } from "../telnet/startup-record.js";
import type { Transport } from "../transport/types.js";
import { Emitter } from "./emitter.js";
import { type AidKey } from "./aid-keys.js";
/** `reconnecting`: ホストに切られて自動で繋ぎ直している間（`ConnectOptions.autoReconnect`） */
export type SessionState = "connecting" | "negotiating" | "ready" | "locked" | "reconnecting" | "closed";
export interface ConnectOptions {
    host?: string;
    port?: number;
    ccsid?: number;
    /** 930（Katakana 系）だけが持つキーボード配列の選択（`@ts5250/base` の `KatakanaVariant` 参照。5026 は対象外——`20260922-katakana-selector-merge` D1） */
    katakanaVariant?: KatakanaVariant;
    /**
     * スプール（SCS）のデコードに使う CCSID。既定 273。上の `ccsid` を流用**しない**——
     * あちらは 5250 画面の文字変換用で、経路によって扱いが違う（spec 方針2）。
     * 5250 セッションでは使われず、ホストサーバー経由のスプール取得だけが読む。
     */
    spoolCcsid?: number;
    screenSize?: "24x80" | "27x132";
    /**
     * 装置名。**ACS と同じく置換記号（`%` `*` `=` `+` `&COMPN` `&USERN`）を展開し、大文字にして送る**
     * （`telnet/device-name.ts`）。`=` を含めば、使用中のとき同じ接続の中で次の番号で答え直す
     */
    deviceName?: string;
    /** 置換記号の展開に使う機械名・利用者名（`&COMPN` / `&USERN`）。このパッケージは Node の API に触れないので呼び出し側が渡す */
    deviceNameEnv?: {
        computerName?: string;
        userName?: string;
    };
    /** 記号の無い装置名でも、使用中なら末尾の数字を繰り上げて答え直す（当 PJ の `deviceNameRetry`。5 回まで） */
    deviceNameRetry?: boolean;
    /**
     * **TCP キープアライブを入れるか**（既定 false。ACS も既定で入れない——`SESSION_KEEPALIVE`）。入れると、一時的な回線断（LAN ケーブルの抜き差し・Wi-Fi の切り替え）でも
     * 無通信のあいだに探査が失敗して接続が落ちる（Windows は 10 秒ほど）。途中の機器が無通信の接続を落とす環境だけ true にする（`transport/tcp.ts` の注記）
     */
    keepAlive?: boolean;
    keepAliveOptions?: TcpKeepAliveOptions;
    /**
     * **関連付けプリンターの装置名**（表示セッションだけ。`20260921-associated-printer`）。空白だけなら申告しない。
     * 申告の位置と値の扱いは `TelnetOptions.associatedPrinter`
     */
    associatedPrinter?: string;
    /**
     * 自動サインオンの代替パスワードを作る関数（渡せば ACS と同じく暗号化して送る。`telnet.ts` の `passwordSubstitute`）。
     * 計算は QPWDLVL で分かれ、その値はサインオン・サーバーに聞く——このパッケージはホストサーバーに依存しないので呼び出し側が渡す
     */
    passwordSubstitute?: ((serverSeed: Uint8Array) => Promise<{
        clientSeed: Uint8Array;
        substitute: Uint8Array;
    }>) | undefined;
    /** TLS（telnet over SSL。既定ポート 992・証明書検証既定 ON） */
    tls?: boolean | {
        rejectUnauthorized?: boolean;
        ca?: string | string[];
    };
    /** RFC 4777 自動サインオン（decisions.md D3）。user と password を併せて指定する */
    user?: string;
    password?: string;
    /** 拡張 5250 GUI（Query Reply で enhanced 広告。Create Window / 選択フィールド / スクロールバーを受ける） */
    enhanced?: boolean;
    /** セッション ID（server が UUID を与える。省略時は連番） */
    id?: string;
    connectTimeoutMs?: number;
    /** ネゴシエーション〜初回画面までのタイムアウト（既定 15 秒） */
    negotiationTimeoutMs?: number;
    /** テスト・リプレイ用の Transport 注入（指定時は host 不要） */
    transport?: Transport;
    /** 警告ログの受け口（既定: 捨てる。server が pino へ接続する） */
    warn?: (message: string) => void;
    /**
     * PC Organizer（`STRPCCMD`）でホストから届いたコマンドの実行係。
     *
     * **未指定なら実行しない**（core はコマンドを実行しない。node の API を持ち込まないため）。
     * 指定しても、実行の可否・許可リスト・タイムアウトは呼び出し側の責任
     * ——ここでは「`wait` が真なら完了を待ってからホストへ実行キーを返す」だけを保証する。
     */
    onPcCommand?: (cmd: PcCommandRequest) => Promise<void> | void;
    /**
     * 受信レコードを hex で warn に流す（既定 off）。**障害切り分け専用**。
     * 「画面が変わらないのにアンロックもされない」ときに、ホストが何を送ったかを見る唯一の手段。
     * 画面の中身が warn 経由でログに出るため、常用しないこと。
     */
    traceRecords?: boolean;
    /**
     * **ホストに切られたら自動で繋ぎ直す**（ACS `ECLConnection` の自動再接続。`20260921-auto-reconnect`）。
     *
     * 確立した後にホストから切られたとき（ACS の通信状態 2＝通常の切断。`SIGNOFF ENDCNN(*YES)`・
     * 無操作の切断・回線断）だけ、**1 回目は即座に、以後 `reconnectIntervalMs` おきに上限なく**試す
     * （`ECLConnection.run()` は `Thread.sleep(20000)` して `StartCommunication`）。
     * **`disconnect()` で自分から切ったとき**と、**ホストが起動応答で拒否したとき**（自動サインオンの失敗・拒否など。
     * ACS の状態 33/34 は再接続の条件に当たらない）は繋ぎ直さない——パスワードの誤りで試し続けて
     * プロファイルを無効化させる輪にならない。
     *
     * **既定は false**。ACS も ECL のコアは既定 false（`SESSION_AUTORECONNECT`）で、画面の層（HOD の bean。
     * 既定 true）が ON にしている。自動操作の接続では、知らないうちに別の画面へ変わらないよう OFF のままにする。
     */
    autoReconnect?: boolean;
    /** 自動再接続の 2 回目以降の間隔（既定 20000＝ACS の値） */
    reconnectIntervalMs?: number;
    /**
     * 接続のたびに Transport を作る（自動再接続の試験・注入用）。指定が無ければ `transport` を最初の 1 回だけ使い、
     * それも無ければ TCP で繋ぐ。
     */
    transportFactory?: () => Promise<Transport>;
}
export interface SendAidOptions {
    cursor?: {
        row: number;
        col: number;
    };
    /**
     * キーボードアンロック待ちのタイムアウト。既定 30 秒（Attn / SysReq は待たないので無効）。
     *
     * **`"never"` は期限を設けない**——原典（tn5250j / lib5250）にも実機の OIA にも
     * 「時間で諦めて施錠を解く」という動作は無く、`X SYSTEM` は**点いたまま待つのが正常**
     * （`aid-response-timeout` の裏取り）。人が見ている端末はこちらに倒す。
     *
     * 自動操作（MCP / HLLAPI）は**必ず値を返さねばならない**ので有限値を使う。
     * `0` や負値を「無期限」の印にしないのは `idleTimeout` と同じ理由——未設定・転記漏れと
     * 見分けが付かなくなる。
     */
    timeoutMs?: number | "never";
    /**
     * **SysReq 専用**: システム要求行に打たれた文字列。セッションの CCSID で EBCDIC 化して
     * SRQ レコードのデータに載せる（空・未指定ならデータ無し＝システム要求メニューが出る）。
     * 入力欄そのものは端末側のローカル機能で、ホストとの往復を伴わない。
     * **SysReq 以外のキーに付けたら PROTOCOL_ERROR**（黙って捨てると、送ったつもりの文字列が
     * どこにも行かないまま成功したように見える）。
     */
    sysReqText?: string;
}
export interface SendAidResult {
    screen: ScreenSnapshot;
    /** タイムアウト時 true（エラーにはしない。spec「AID 応答タイムアウト」） */
    timedOut: boolean;
}
interface SessionEvents extends Record<string, unknown[]> {
    screen: [ScreenSnapshot];
    closed: [string];
    /** **自動で繋ぎ直そうとしている**（`attempt` は 1 から。`reason` は切られた理由） */
    reconnecting: [{
        attempt: number;
        reason: string;
    }];
    /** 繋ぎ直せた（新しい起動応答。装置名が変わることがある）。**新しい画面の `screen` はこれより先に届く** */
    reconnected: [StartupResponse | undefined];
    /**
     * **ホストが警報を鳴らせと言ってきた**（WTD の CC2 ビット 0x04）。
     * ACS は `ps.ringBell()` で端末のベルを鳴らす。以前は `ApplyResult.alarm` を立てるだけで
     * 読み手がどこにも無く、**実機が鳴らす場面で当方だけ無反応**だった。
     */
    alarm: [];
}
export declare class Session5250 extends Emitter<SessionEvents> {
    readonly id: string;
    private state;
    /** 繋ぎ直すたびに作り直す（前の接続の書式・退避画面を持ち越さない） */
    private buf;
    /** 接続の設定（自動再接続で同じ設定のまま繋ぎ直すために持つ） */
    private readonly opts;
    /** `disconnect()` で自分から切った（自動再接続しない） */
    private userClosed;
    private reconnectAttempt;
    private reconnectTimer;
    /**
     * **接続の世代**（張り直すたびに増やす）。前の接続のために始めた非同期の処理（PC コマンドの完了応答）を、
     * 張り直した後の接続へ送らないため（独立点検の指摘: 新しいジョブのサインオン画面へ前のジョブ宛の Enter が飛ぶ）。
     */
    private connGen;
    /**
     * 新しい接続の最初のレコードで画面を作り直す。**試行の開始では作り直さない**——交渉中に切られた試行のあと、
     * 空の画面が送られて白くなるため（D3「前の画面は新しい接続の最初のレコードまで残す」）。
     */
    private freshBufferPending;
    /**
     * **ホストのエラーのメッセージを出している間に届いた WTD と、その後ろのレコード**（`20260927-host-error-hold`）。
     * ACS は WRITE ERROR CODE のメッセージを出している間、WTD の処理の頭でデータ処理を止め（`DS5250.checkContention`）、エラー状態を
     * 抜けて（Reset・カーソルキー・AID など）から処理する——後ろのレコードも止まった WTD の後に並ぶ。実機の ACS のコアでも、
     * エラーの間に来た WTD は Reset の後に画面に出た（`20260927-error-msgline-wtd`）。`dismissHostError` で抜けて順に処理する
     */
    private hostHeld;
    /**
     * **その場で戻った否定応答のレコードの SAVE PARTIAL の応答**。ACS は次のレコードの終わりで送る（`20260927-early-return-rest`）。
     * ACS の退避データは 1 つの置き場（`saveddata`）で、新しい SAVE PARTIAL が来れば上書きされ、送るのは 1 本だけ——同じく 1 つだけ持つ
     */
    private carriedSavePartial;
    private holdingForHostError;
    /**
     * **SysReq の行を出している**（画面の側が知らせる。`setSysReqLine`）。ACS はエラーのメッセージと同じ仕組み（メッセージ行の退避＝`getMsgLinePos() != -1`）で
     * ホストの WTD を止める（`checkContention`）。実機の ACS のコア（DSM の LATEWTD・`scripts/acs-probe/sysreq-line-hold.txt`）: 行を出している間に届いた 5 行目の LATE は、
     * Reset で行を閉じるまで出なかった（`20260927-sysreq-line-hold`）
     */
    private sysReqLineOpen;
    /**
     * **保留が始まったレコードの、それより前の WTD の CC2（警報・メッセージ待ち）**。ACS は `processWCC2` をレコードの終わりで呼ぶので、
     * `checkContention` で止まっている間は効かず、抜けて残りを処理し終えてから効く（実機の ACS のコア: DSM の HOLDCC2 で、メッセージ待ちは Reset の後に点いた）。
     * 止めた出力を流し終えたときに当てる（`releaseHeld`）
     */
    private heldCc2;
    /** 保留が始まったレコードの残り（組み直して溜めの先頭へ置いたもの）。これを流し終えたときがレコードの終わり＝持ち越した CC2 を当てる時 */
    private heldRemainder;
    private readonly codec;
    private readonly terminalType;
    /** 申告する画面サイズ。Query Reply の画面能力バイトに反映する（ACS と同じ） */
    private readonly screenSize;
    private readonly enhanced;
    private telnet;
    private readonly warn;
    private readonly traceRecords;
    private readonly onPcCommand;
    /** メッセージ待ち表示灯（MESSAGE_LIGHT_ON/OFF）。OIA 表示に使える */
    messageWaiting: boolean;
    /**
     * 起動応答レコードで分かったこと（応答コード・システム名・**実際の装置名**）。
     * 接続直後の 1 レコード目で埋まる。来なければ `undefined`。
     */
    private startupInfo;
    /** 1 レコード目かどうか。起動応答の判定はここだけで行う */
    private firstRecord;
    /**
     * **いま入力待ちにさせている Read のコマンドバイト。**
     *
     * `0x52`（READ MDT FIELDS）が普通で、これが既定。`0x42`（READ INPUT FIELDS）のときだけ
     * **応答の形式が変わる**ので、AID を返すときに見る（`buildReadInputFieldsResponse`）。
     */
    private readCommand;
    private pendingAid;
    /**
     * **ホストの READ が出ていて、まだ AID で応えていないか**（ACS `DS5250.pending_read`）。READ の無い WRITE ERROR CODE だけのレコードでも
     * ACS は施錠を解くので（`initKeyboard`）、施錠が解けていても READ が出ているとは限らない（`20260927-wec-only-unlock`）
     */
    private readOutstanding;
    /**
     * **READ が出ていない間に押された AID**（ACS `DS5250.pending_aid`）。ACS は溜めて、次の READ が来たときに**そのときの画面で**送る
     * （`checkPendingAid`）。実機の ACS のコア: 0x21 だけのレコードの後に Reset → `AB` → Enter と打つと、10 秒後の READ MDT が F1・`AB` を受けた。
     * 待ち（`pendingAid`）が時間切れになっても溜めたままにする（ACS に時間切れは無く、次の READ で送る）。捨てるのは WEC・Attn / SysReq・繋ぎ直し（CC1 の施錠では捨てない——実測）。
     * ⚠ ACS との未対応の差（decisions D2）: ACS は CANCEL INVITE・WSF でも `pending_read` を下ろし、オペコード（INVITE・PUT/GET）だけで立て、RESTORE で `pending_read`・`pending_aid` を戻す
     */
    private deferredAid;
    private constructor();
    /** 画面バッファを作る。代替バッファ（27x132）は申告した画面サイズのときだけ許す */
    private static newBuffer;
    static connect(opts: ConnectOptions): Promise<Session5250>;
    /** TCP で繋ぐ（`host` が要る） */
    private openTcp;
    /**
     * telnet の交渉から初回の画面までを済ませる（最初の接続と自動再接続で共通）。
     * `initial` のときだけ、交渉中に切られたら `closed` を出す（繋ぎ直しの途中の失敗は、繋ぎ直しの輪が扱う）。
     */
    private establish;
    private onceReady;
    /** 交渉の前に届いたテキストの桁の位置（`nvt-text.ts`） */
    private readonly nvt;
    /**
     * **交渉の前に届いたテキストを画面へ書く**。合成した WTD を通常のレコードと同じ道（`handleRecord`）へ流す。
     * ただし**起動応答の候補（最初の 5250 のレコード）には数えない**——バナーの後に本物の起動応答が来る構成を壊さないため。
     * 画面に出したら接続の待ちは解く（時間切れにしない）が、**キーボードは施錠のまま**（ACS はここで解錠して NVT の入力を送れるが、
     * 当 PJ は 5250 の AID を交渉前の相手へ送らない。読むだけ）
     */
    private handleNvtText;
    /**
     * 交渉中の失敗を接続待ちへ返す口（`20260802-device-busy-record`）。
     * ホストが**失敗の起動応答**を返してきたときに使う——`onClose` では
     * 「切れた」としか言えず、理由（`8902` 等）が落ちる。
     */
    private onNegotiationError;
    /** 要求した装置名。失敗の起動応答には装置名が入らないので、文言に添えるために持つ */
    private requestedDevice;
    /**
     * 8902（使用中）を受けて次の名前で答え直している最中なら、その拒否の文言。ホストが聞き直してこないまま時間切れ・切断に
     * なったとき、**理由（8902）を失わない**ために持つ（`20260921-device-name-acs`）
     */
    private retriedRejection;
    get currentState(): SessionState;
    /**
     * **自動で繋ぎ直している間だけ**、何回目かを返す（交渉中も含む）。ブラウザが開き直した・後から入ったときに
     * 「繋ぎ直し中」を知らせるため——経過の通知（`reconnecting`）は購読している間にしか届かない（独立点検の指摘）。
     */
    get reconnecting(): {
        attempt: number;
    } | undefined;
    get keyboardLocked(): boolean;
    snapshot(): ScreenSnapshot;
    /**
     * ローカル編集のみ（ホスト送信なし）。Ready 時のみ許可。
     *
     * `opts.eitherDbcsOn` は **E（either）欄の全角・半角の状態を画面の側から明示する**（`20260927-either-field-so`）。
     * ACS は欄ごとに状態を持ち続け（`Field5250.EitherFieldDBCSOn`）、空にしても保つ——コアは値からしか
     * 状態を読めない（空の値では変えない。`noteEitherMode`）ので、画面の側で切り替えが起きた回だけ渡る。
     * 渡らない呼び出し（MCP・HLLAPI・マクロ）は従来どおり値から推す
     */
    setField(target: {
        index: number;
    } | {
        row: number;
        col: number;
    }, value: string, opts?: {
        eitherDbcsOn?: boolean;
    }): void;
    /**
     * GUI 選択フィールドの選択状態を更新（ローカルのみ・ホスト送信なし）。
     * 単一選択（ラジオ/プッシュボタン/メニュー）は他を解除、複数選択（チェック）は独立トグル。
     * 変更後に画面イベントを発火する。fieldId/choiceIndex は snapshot.gui の値。
     */
    selectGuiChoice(fieldId: number, choiceIndex: number, selected?: boolean): boolean;
    /**
     * GUI 選択フィールドの確定送信。選択済み選択肢が AID を持てばその AID を、
     * 無ければ指定 key（既定 Enter）を Read MDT 応答として送る。
     * メニューバー・プッシュボタンの主経路（AID で動作を識別）に対応する。
     */
    submitGuiSelection(fieldId: number, opts?: SendAidOptions & {
        key?: AidKey;
    }): Promise<SendAidResult>;
    /**
     * **ホストのエラー状態を抜ける**（ACS `PS5250.clearErrorMode`）。メッセージを外し（ACS はメッセージ行を元に戻す）、エラーの間に止めた
     * ホストの出力を順に処理する（`hostHeld`）。`seq` を渡せば、そのエラー（`systemMessageSeq`）のときだけ抜ける——画面の側が古い
     * エラーを抜けたつもりで新しいエラーを消さないため。エラー中でなければ何もしない
     */
    dismissHostError(seq?: number): boolean;
    /**
     * **SysReq の行を出した・閉じた**（画面の側の知らせ。`sysReqLineOpen`）。出している間はホストの WTD を止め、閉じたら止めた出力を順に流す。
     * 行から SysReq を送ったときは送った後で閉じる（`sendAid`。ACS もシステム要求を送ってから `clearSysreqMode`）
     */
    setSysReqLine(open: boolean): void;
    /** 止めていたホストの出力を順に流す（エラーのメッセージ・SysReq の行のどちらかがまだ出ていれば、流す途中でまた止まる） */
    private releaseHeld;
    /**
     * AID キー送信。MDT フィールド＋カーソル位置を送り、キーボードアンロックまで待つ。
     * タイムアウトはエラーにせず timedOut: true で現画面を返す。
     */
    sendAid(key: AidKey, opts?: SendAidOptions): Promise<SendAidResult>;
    /** AID キー名 → 送信レコード。SysReq/Attn はヘッダフラグ、他は Read MDT 応答 */
    private buildAidRecord;
    /** 待たされている Read の種類に合う応答の組み方（AID の送信と PC コマンドの応答で共有する） */
    private readResponseBuilder;
    /**
     * レコードを送信し、キーボードアンロック（新画面）まで待つ共通ロジック。
     *
     * **時間切れでも施錠は解かない。** 施錠は「ホストがまだ入力を受け付けていない」という
     * **ホスト側の事実**であって、こちらの待ちくたびれで書き換えてよいものではない。
     * 以前は `locked → ready` に戻していたため、時間の掛かるプログラムを CALL しただけで
     * OIA の 🔒 が消え、入力プロテクトが外れ、ホストが Read を出していないのに次の AID を
     * 通してしまっていた（`.aidev/backlog/aid-response-timeout.md`）。
     *
     * 待ちを打ち切っても呼び出し側は `timedOut: true` で戻れる（自動操作は値を返せる）。
     * 施錠から抜ける口は時間ではなく **Attn / SysReq**——原典と同じ形にする。
     */
    private sendAndWait;
    /** AID の応答を待つ（施錠して `pendingAid` を積む。送るのは呼び出し側——溜めた AID は READ が来たときに送る） */
    private waitAid;
    /**
     * 次の画面更新を待つ（ホスト発の非同期更新・遅延応答用。spec wait_screen の実体）。
     * until 指定時は条件成立する画面まで待つ。タイムアウトは timedOut: true で現画面を返す。
     */
    waitForScreen(opts?: {
        timeoutMs?: number;
        until?: {
            text: string;
            row?: number;
        };
    }): Promise<SendAidResult>;
    /**
     * 起動応答レコードで分かったこと。接続直後に埋まる（来なければ `undefined`）。
     *
     * `device` は**実際に割り当てられた装置名**で、設定で指定していなくても（ホスト採番でも）分かる。
     * 対話ジョブのジョブ名は装置名と同じなので、ジョブ情報の起点になる。
     */
    get startup(): StartupResponse | undefined;
    /** 画面の文字変換に使っている CCSID（attach したタブがセッションの種類——SBCS だけか DBCS か——を知るため。`20260921-monocase-non-ascii`） */
    get ccsid(): number;
    /** 930 のキーボード配列の選択（サーバーが「開いた」通知へ載せるため。`20260922-katakana-variant-setting`。5026 は対象外） */
    get katakanaVariant(): KatakanaVariant | undefined;
    disconnect(): void;
    private assertNotClosed;
    private assertReady;
    private resolveField;
    private handleRecord;
    /**
     * PC コマンドを実行係へ渡し、**必ず**ホストへ実行キーを返す。
     *
     * `wait`（`PAUSE(*YES)`）のときだけ完了を待つ。実行係が無い・拒否した・失敗した場合でも
     * 応答は返す——ホストは実行の有無を検証しておらず、返さなければ待ち続けるだけだから
     * （research D5）。実行係のタイムアウトは呼び出し側（server）が持つ。
     */
    private runPcCommand;
    /** 確立した後に切られた。自動再接続が有効で自分から切ったのでなければ繋ぎ直す */
    private handleClose;
    /** 終わる。応答待ちの AID は時間切れとして返す */
    private finalClose;
    private settlePendingAid;
    private scheduleReconnect;
    /**
     * 1 回繋ぎ直してみる。失敗したら次を予約する（上限なし）。**ホストが起動応答で拒否したら諦める**
     * （ACS: 状態 33/34 は再接続の条件に当たらない。自動サインオンの誤りで試し続けないため）。
     */
    private tryReconnect;
    /** 購読者の例外で繋ぎ直しの輪を止めない（タイマーの中から呼ばれ、投げると未処理の rejection になる） */
    private emitSafely;
}
export {};
//# sourceMappingURL=session.d.ts.map