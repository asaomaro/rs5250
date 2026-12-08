import { SessionManager } from "./session-manager.js";
import type { WatchRegistry } from "./watch-registry.js";
import type { AuthUser } from "./auth.js";
import type { ConfigResolver, ResolvedTarget } from "./config-resolver.js";
import type { MacroStore } from "./macro-store.js";
import type { Tn3270Manager } from "./tn3270-manager.js";
import type { VtManager } from "./vt-manager.js";
/**
 * **例外を「値を漏らさない形」でログに載せる。**
 *
 * 返すのは `code`（`As400Error` のもの）と**スタックのフレームだけ**。
 * message を外すのは、検証エラーの文言が**打鍵した値をそのまま埋めていた**ため
 * （`packages/tn5250/src/screen/field-validate.ts` の `JSON.stringify(value)`。
 * **その埋め込みは `20260920-field-error-no-value` で撤去した**——いまの文言は
 * `field at (20,7) accepts digits only` のように位置と理由だけ）。
 * その値はマクロ由来の秘密でもありうる（`resolveSecret`）。
 * **撤去後もここで message を外し続ける**のは、core 側で値を出さないことと
 * ログに値を出さないことは**別々に保たれるべき**だから（片方が緩んでも漏れない）。
 *
 * **まず message のぶんを長さで切り落とし、そのうえで `at ` の行だけを残す。**
 *
 * この形に辿り着くまでに 3 回間違えた（どちらも**測らずに書いた**のが原因。
 * `AGENTS.md` 判断の原則 2。`20260920-restore-screen-parity` review ラウンド 2・3・4）:
 * - ~~`String(e)`~~ → message ごと出る
 * - ~~`stack` の 1 行目を落とす~~ → **message は複数行になりうる**
 *   （当時 `resolveField` が投げていた `invalid secretRef: ${ZodError.message}` は整形 JSON で、実測で 12 行中 3 行。
 *   **その文言は `20260920-field-error-no-value` で撤去した**が、複数行 message は他にも来うるので防御は残す）
 * - ~~`at ` の行だけを残す~~ → **message の行頭が `at ` なら残る**
 *   （合成した例外で再現した。**いまの経路でそうなる値は確かめていない**——
 *   当時の `field-validate.ts` は `JSON.stringify(value)` で打鍵値の改行をエスケープしており行頭を作れず、
 *   zod の整形 JSON の行頭は `"`/`{`/`[` になる。**いまはどちらの文言も値を含まない**。
 *   塞ぐ理由は「実際に漏れた」ではなく
 *   **行の形で選ぶ方式そのものが保証を持たない**こと）
 *
 * **`message` が占める行数ぶんを先頭から落とし、そのうえで `at ` の行だけを残す。**
 *
 * ~~`stack` が `<name>: <message>` で始まると見なして長さで切る~~ は**この Node でも外れる**
 * （実測。同 review ラウンド 5）:
 * - Node 内部の `ERR_*` は頭が `TypeError [ERR_INVALID_ARG_TYPE]: …` なのに `name` は `"TypeError"`
 * - `message` が空だと V8 は `": "` を出さない（`"As400Error\n    at …"`）
 *
 * どちらも `startsWith` が外れ、**閉じる側に倒すと `at` が丸ごと消える**
 * ——`setField` / `resolveField` の失敗をいちばん切り分けたい場面で位置が残らない。
 * 行数で落とせば、上の 2 形と通常・複数行の 4 形すべてでフレームが採れる（実測で確認）。
 * **message の行数は message からしか作れないので、どんな頭でも値は残らない。**
 *
 * フレームは**先頭 3 つまで**。どこで投げたかが分かれば足りるうえ、全部載せると
 * node_modules まで含む十数行が warn 1 本に付く。
 *
 * `AGENTS.md`「セキュリティ / 秘密の扱い」の「ログにも値を出さない」。
 */
export declare function errShape(e: unknown): {
    code?: string;
    at?: string;
};
export interface WsHandlerDeps {
    sessions: SessionManager;
    /**
     * サービス型の常駐ジョブ（データ待ち行列の監視）。
     * **WS はここを購読するだけ**で所有しない——`dispose()` はレジストリに触らない
     * （触ると「ブラウザを閉じたら監視が止まる」になり要件を満たさない。research F1）。
     * 未指定なら監視のメッセージは `CONFIG_ERROR` で断る。
     */
    watches?: WatchRegistry;
    /** 接続設定の唯一の解決点（system / session 参照 → 接続オプション） */
    resolver: ConfigResolver;
    /**
     * マクロのストア。**再生時の秘密の解決だけ**に使う（spec D11）。
     * 未指定なら秘密参照を含むキー送信は拒否される（黙って空文字で送らない）。
     */
    macros?: MacroStore;
    /**
     * **3270 端末のセッション**。未指定なら `terminal: "3270"` の `open` を断る。
     * 5250 の `sessions` と**別に持つ**理由は spec D5——`SessionEntry.session` の型を
     * 差し替えずに済ませ、既存経路への影響を切る。
     */
    tn3270?: Tn3270Manager;
    vt?: VtManager;
}
/**
 * **解決結果（保存済みのプリンターの設定）から、プリンターを開く材料を作る**（`onOpenPrinter` と関連付けるプリンター
 * `SessionManager.linkAssociatedPrinter` の前の起動が同じ道を通る——2 か所に手写しすると信頼設定〔PDF 出力先・自動印刷・常駐〕の扱いが
 * 片方だけ食い違う。`20260921-associated-printer-session`）。
 *
 * ⚠ **転記漏れに注意**: キーごとの手写しなので、足し忘れると「表示セッションだけ設定が効く」状態になる（表示側は `{...target.connect}`）
 */
export declare function printerOptsFrom(t: ResolvedTarget): Parameters<SessionManager["openPrinter"]>[0];
/** WSContext の最小インターフェース（@hono/node-server の WSContext / テストのモック双方に適合） */
export interface WsSender {
    send(data: string): void;
    close(): void;
}
/** ハートビート（`ping`）の間隔（ms） */
export declare const HEARTBEAT_INTERVAL_MS = 30000;
/**
 * 最後にクライアントから何か受け取ってからこの時間を超えたら、半開きと見なして破棄する。
 * 心拍 3 回ぶんの取りこぼしを許す（回線の一時的な詰まりで切らないため）。
 */
export declare const HEARTBEAT_DEAD_MS = 90000;
/** ハートビートの調整（テストで間隔と時刻を差し替えるための口） */
export interface HeartbeatOptions {
    intervalMs?: number;
    deadMs?: number;
    now?: () => number;
}
export declare class WsConnection {
    private readonly deps;
    private readonly ws;
    private readonly user?;
    /**
     * **この接続が結びついている 5250 表示セッション / プリンター**（id と役割）。
     *
     * id・「見に来ただけか」・持ち主の印を独立フィールドに持っていた頃は、3 つの整合を
     * 呼び出し側が保つ必要があり、後始末の判断が `ws-handler` と `SessionManager` に
     * またがって散った（`20260908-session-lifetime-rules-fold`）。**1 欄に畳むと、
     * 「id はあるが役割が無い」という状態が型で作れなくなる。**
     *
     * 役割の意味と、それが後始末の処分をどう決めるかは `session-lifetime.ts`。
     */
    private link;
    /**
     * 5250 表示セッション / プリンターの id。**`link` からの導出**（読み取り専用）。
     * 書き換えは `link` を通す——片方だけ更新される形を作らないため。
     */
    private get sessionId();
    /**
     * **3270 セッションの id**。`sessionId`（5250）とは別枠にしてある——
     * 同じ枠に入れると、5250 専用の経路（予約・watch・PC コマンド）が
     * 型では通ってしまい、実行時に初めて壊れる。
     */
    private session3270;
    private detach3270;
    /**
     * **VT セッションの id**。5250 / 3270 とさらに別枠——画面の型も入力の経路も違うので、
     * 同じ枠に入れると 5250 専用の経路が型では通ってしまう（3270 と同じ理由）。
     */
    private sessionVt;
    private detachVt;
    /** VT の差分を作る器。**接続 1 本につき 1 つ**（前回送った内容を覚えている） */
    private vtFrames;
    private detachScreen;
    private detachReport;
    private heartbeatTimer;
    /** 後始末（`dispose`）に入ったか。開く途中で切れた接続が、誰も持たないセッションを作らないための印 */
    private disposed;
    /** 監視の購読解除。**購読だけを畳む**（監視そのものは止めない） */
    private detachWatch;
    /** 最後にクライアントから何かを受け取った時刻。**pong 専用にしない**（下記 `handle`） */
    private lastSeen;
    private readonly hbIntervalMs;
    private readonly hbDeadMs;
    private readonly hbNow;
    constructor(deps: WsHandlerDeps, ws: WsSender, user?: AuthUser | undefined, hb?: HeartbeatOptions);
    handle(raw: string): Promise<void>;
    /** WebSocket 切断時に呼ぶ（セッションを破棄） */
    onSocketClose(): void;
    /** ホストのエラー状態を抜けた（`WsDismissHostError`）。5250 のセッションだけ。自動操作の予約中は触らない */
    private onDismissHostError;
    /** SysReq の行を出した・閉じた（`WsSysReqLine`）。5250 のセッションだけ。自動操作の予約中は触らない */
    private onSysReqLine;
    /** この接続が SysReq の行を開いた（接続を破棄するときに閉じる。画面の側が閉じる知らせを送れないまま切れても、コアの保留を残さない） */
    private sysReqLineOpened;
    /**
     * 在席の合図を受けて `lastActivity` を進める。**id はこの接続が開いたものだけ**なので
     * クライアントから受け取らない（所有者検査が要らないのはそのため）。
     * `open` 前に来たら何もしない（`requireSession` で投げると無害な合図で接続が壊れる）。
     */
    private onActivity;
    private requireWatches;
    /** 一覧を配る（購読直後・開始・停止の後に使う） */
    private sendWatchList;
    /**
     * 購読する。**再接続のたびに「今ある監視の一覧」を配り直す**——
     * ブラウザを閉じている間も監視は続いているので、開き直した側は状態を知らない。
     *
     * 併せてハートビートを始める。監視だけの WS はセッションを持たないので
     * `onSocketClose` 以外に死を知る手が無く、半開きのまま push し続けるのを避ける。
     */
    /**
     * 予約を強制的に外す（利用者の非常口）。
     *
     * **自分のセッションにしか効かない**（`forceRelease` が `get` を通す）ので権限の穴にならない。
     * これが無いと、自動化が落ちて `Release` を送れないまま期限（2 分）が切れるのを
     * 待つしかなくなる。
     */
    private onReserveBreak;
    private onWatchSubscribe;
    /**
     * 保存済みセッション設定から監視を始める。
     *
     * **常駐の対象は保存済み設定だけ**（research F3）——資格情報をサーバー側だけで
     * 解決できるので、ブラウザが居なくても張り直せる。
     */
    /**
     * 待ち受けの開始／停止。**プリンターと監視で同じ操作**（`20260801-service-start-stop`）。
     * どちらも冪等——画面から二重に押されても壊れない。
     */
    private onPrinterStart;
    /**
     * **定義からプリンターサービスを立ち上げる**（`20260801-services-pane`）。
     *
     * `openPrinter` は `ref` で既存に繋ぐので、**一度も開いていない定義にも、
     * 停止中の常駐にも同じ 1 通で効く**（前者は作って開始、後者は既存を返すので開始し直す）。
     *
     * **サービス ✅ の定義だけ受ける。** `resolve` が `service` を立てるのは
     * サーバー設定由来のときだけなので、個人設定のプリンターをここから常駐化できない
     * （信頼境界 5 層目。`config-resolver.ts`）。
     */
    private onPrinterServiceStart;
    /**
     * **`void` で捨てない。** 捨てると 2 つ壊れる（認証ありの実機 E2E で踏んだ）:
     *
     * - 拒否（他人のサービスを止めようとした）が**利用者に返らない**——
     *   `handle()` の catch が `error` を送る経路を、`void` が迂回してしまう
     * - 未処理の rejection として**プロセスごと落ちる**
     */
    private onPrinterStop;
    private onWatchResume;
    private onWatchStart;
    private onWatchStop;
    private onWatchHistory;
    /**
     * ハートビートを始める（`open` 成功後。display / printer 共通）。
     *
     * **死判定を ping の送信より先に行う**——送ってから判定すると 1 周期ぶん遅れる。
     */
    private startHeartbeat;
    private stopHeartbeat;
    private onOpen;
    /**
     * **3270 端末のセッションを開く。**
     *
     * 5250 の `onOpen` と分けているのは spec D5——保存済み設定（system / session）の解決や
     * 自動サインオン・予約・ジョブ情報は 5250 の世界のもので、3270 には無い。
     * **ホスト直指定だけ**を受ける（保存済み設定への対応は要求が出てから）。
     */
    private onOpen3270;
    /**
     * **VT のセッションを開く。**
     *
     * 3270 と同じく、保存済み設定（`system` / `session`）もホスト直指定も受ける
     * ——解決は 5250 と同じ `ConfigResolver` に通し、接続先と資格情報の決まり方を
     * 端末の種類ごとに分岐させない。
     *
     * **画面の大きさはブラウザが測って渡す。** VT は 24x80 固定ではなく、
     * ペインの寸法がそのまま `stty size` になる。
     */
    private onOpenVt;
    /**
     * **VT への入力。**
     *
     * 打鍵は意味のまま届き、バイト列への符号化は `VtSession` が現在のモードで行う（spec D4）。
     * 監査は**キーの名前だけ**を残す——`text` には打った文字そのものが入るので、
     * パスワードを入力している最中の内容を記録に残してはならない。
     */
    private onVtInput;
    /** ペインの大きさが変わった。**NAWS でホストへ伝わり `stty size` が追随する** */
    private onVtResize;
    /**
     * 3270 のキー送信。
     *
     * 5250 と違い**ホスト応答を待たない**——3270 は AID を送るとキーボードが施錠され、
     * ホストが `WCC` の復旧ビットで解く。応答画面は `screen` イベントで届くので、
     * `key-done` には**送った直後の画面**（施錠状態が見える）を載せる。
     */
    private onKey3270;
    /**
     * 表示を開く前の**関連付けるプリンターの準備**。装置名が分かれば `opts.associatedPrinter` に入れる（IBMASSOCPRT）。
     * 使えないときは**関連付けなしで開き**、その理由を返す（`opened.associatedPrinterIssue`。ACS はポップアップで知らせる）:
     * `invalid`＝指した設定が使えない（無い・プリンターでない・権限が無い）／`failed`＝プリンターを開始できなかった／`timeout`＝装置名が決まる前に待ち時間が切れた
     */
    private prepareAssociation;
    /** `prepareAssociation` の本体（指定があるときだけ呼ぶ）。結果の意味は上の JSDoc */
    private startAssociatedPrinter;
    private onOpenPrinter;
    /** 自動出力（PDF 保存・自動印刷）の有効/無効を切り替える */
    private onPrinterOutput;
    /**
     * **止めている帳票の再試行・取消**（`20260921-printer-hold-response`）。権限は自動出力の切り替えと同じ
     * （`getPrinter` の所有者/admin）。結果は `printer-output-result` の push で画面へ届く
     */
    private onPrinterOutputHeld;
    /** system / session 参照を解決する（認可・復号・printer 出力の判定は ConfigResolver 内） */
    /**
     * 開いた設定の**安定した名前**を記録する（`SessionEntry.target`）。
     *
     * 実行中のセッション id は起動のたびに変わるので、外部の自動化（HLLAPI）が
     * 「**どのシステムのどのセッション**を操作したいか」を書けない。設定の参照と名前を
     * 添えておけば、開き直しても同じ指定で当たる。
     */
    /**
     * 画面・PC コマンド・予約を購読し、**見ている人として数える**。
     *
     * 新規に開いたときも既存へ繋いだときも同じことをするので 1 箇所にまとめる
     * ——**片方に足し忘れると、attach したタブだけ通知が来ない**という壊れ方をする。
     */
    private subscribeSession;
    /**
     * **既存のセッションへ繋ぐ**（新規に開かない）。
     *
     * MCP や HLLAPI が開いた画面を、あとからブラウザで見るための経路。
     * 既定（`resume` なし）は**状態を変えない**——繋ぎ直しただけで勝手に何かを再開しない
     * （プリンターの `20260801-printer-attach-by-ref` と同じ判断）。
     *
     * **`resume: true` だけは状態を変える**（`20260908-session-survives-disconnect` D4）:
     * 猶予を解き、持ち主の座を引き取る。「見に来た人」ではなく「回線が落ちて戻ってきた
     * 持ち主」なので、去るときにセッションを畳む責任も持つ。
     *
     * 「存在し、自分のものか」の判定は **`sessions.get(id, user)` に任せる**。
     * 画面側だけで見ると、リロード直後はまだ一覧が届いておらずすり抜ける。
     *
     * **この経路に来るのは 5250 表示セッションだけ**——`kind: "printer"` と
     * `terminal: "3270" | "vt"` は `onOpen` の手前で振り分けられ、`sessionId` ごと見られない。
     * `sessionId` の無い `resume: true` も同じく無視される（新規 open として扱う）。
     */
    private attach;
    /**
     * 留守中に実行された PC コマンドを `opened` に載せる（無ければ載せない）。
     *
     * `pc-command` の push は**購読者にしか届かない**ので、ブラウザを閉じている間の分は
     * 誰にも知らされないまま記録だけが残る。繋ぎ直しで渡す
     * （backlog `pc-command.md`「常駐セッションでの扱い」）。
     */
    private pcCommandBacklog;
    private targetOf;
    private resolveTarget;
    private onKey;
    /** セッションの側の SysReq の行を閉じる（セッションが無ければ何もしない） */
    private closeSysReqLineQuietly;
    private onKey5250;
    /**
     * 書き込む 1 欄を「値」に確定する。マクロの秘密参照ならここで復号する（spec D11）。
     *
     * **平文はこの関数の戻り値としてしか存在しない**——ログにも監査にも残さず、
     * `setField` へ渡してそのまま捨てる。`ws_key` 監査には既に `key` が載っており、
     * どのマクロを再生したかは参照（macroId/step/field）だけで追える。
     *
     * 解決できないときは throw して**キー送信自体を落とす**。空文字で代替すると、
     * ホストには「パスワード欄が空」で届き、サインオン失敗の原因が分からなくなる。
     */
    private resolveField;
    private onGuiSelect;
    private onGuiSubmit;
    private requireSession;
    private dispose;
    private send;
    private sendError;
}
//# sourceMappingURL=ws-handler.d.ts.map