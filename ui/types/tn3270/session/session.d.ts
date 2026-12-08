import type { TcpKeepAliveOptions } from "@ts5250/base";
import type { Transport } from "../transport/types.js";
import { type Model3270, type TerminalFamily } from "../telnet/terminal-type.js";
import type { ScreenSnapshot } from "../screen/types.js";
import { parseFieldAttr } from "../screen/attributes.js";
import { type AidKey } from "./aid-keys.js";
export type SessionState = "disconnected" | "negotiating" | "ready" | "locked" | "closed";
export interface Connect3270Options {
    host: string;
    port?: number;
    /** TLS（telnet over SSL）。証明書検証は既定 ON */
    tls?: boolean | {
        rejectUnauthorized?: boolean;
        ca?: string | string[];
    };
    /** 端末モデル。**代替サイズを決める**（RFC 1576。標準は常に 24x80） */
    model?: Model3270;
    /** 3279=拡張属性対応 / 3278=非対応（RFC 1576） */
    family?: TerminalFamily;
    /** 拡張データストリーム（構造化フィールド）対応を申告する `-E` */
    extended?: boolean;
    /** 装置名。端末タイプ文字列に `@<値>` を付けて申告する（実測で Hercules が受理） */
    deviceName?: string;
    /** 画面文字の CCSID。既定 37。930 / 939 で DBCS */
    ccsid?: number;
    /**
     * TN3270E（RFC 2355）を使うか。既定 `true`。
     *
     * ホストが `DO TN3270E` を提示したときだけ効く。提示しないホスト
     * （実測: TK4- / IBM i）とは**従来どおり基本 TN3270 で繋ぐ**。
     * `false` にすると提示されても断って基本へ後退する。
     */
    tn3270e?: boolean;
    connectTimeoutMs?: number;
    /**
     * **TCP キープアライブを入れるか**（既定 false。ACS は端末の種類を問わず既定で入れない——`SESSION_KEEPALIVE` の既定 false）。入れると、一時的な回線断で
     * 無通信のあいだに探査が失敗して接続が落ちる（Windows は 10 秒ほど）。途中の機器が無通信の接続を落とす環境だけ true（`20260930-display-keepalive-off`）
     */
    keepAlive?: boolean;
    keepAliveOptions?: TcpKeepAliveOptions;
    negotiateTimeoutMs?: number;
}
type Events = {
    screen: [ScreenSnapshot];
    close: [string];
    error: [Error];
};
/**
 * TN3270 の表示セッション。
 *
 * **画面の真実は `Screen3270` 一箇所**で、ここは状態機械と入力の検証だけを持つ。
 *
 * ```
 * disconnected → negotiating → ready ⇄ locked → closed
 * ```
 *
 * `send()` でキーボードをロックし、ホストが **WCC の restore**（実測: 0x02）を
 * 返すと `ready` に戻る。**ロック中の入力は拒否する**——実機と同じ挙動にしないと、
 * 自動化スクリプトが「入れたつもりで入っていない」状態を作る。
 */
export declare class Tn3270Session {
    private readonly opts;
    private transport;
    /**
     * 画面に中身が届いたか。**レコードの有無では見分けられない**——
     * 装置名を断るホストも、閉じる前に構造化フィールドの問い合わせは 1 つ送ってくる（実測）。
     */
    private get gotScreen();
    private telnet;
    private screen;
    private events;
    private state;
    private ccsid;
    constructor(opts: Connect3270Options);
    /**
     * **端末が覚えている AID。**
     *
     * ホスト起因の読み（`Read Modified` / `Read Modified All` / `Read Buffer`）は、
     * **直前に操作者が押したキーの AID を先頭に置く**——0x60 固定ではない（実測）。
     * キーボードが復旧すると（WCC の復旧ビット、または `EAU`）**忘れる**。
     */
    private lastAid;
    /**
     * **応答モード**（`Set Reply Mode`）。既定は欄モード。
     * `Erase/Write` 系で既定へ戻る——平の `Write` では戻らない（実測）。
     */
    private reply;
    /**
     * **挿入モード。** 打った文字が上書きではなく**割り込み**になり、欄の後ろがずれる。
     * **AID を送るかキーボードが復旧すると解ける**（実測）——取引が変わるので持ち越さない。
     */
    private insert;
    get status(): SessionState;
    /** TN3270E で接続しているか */
    get isTn3270e(): boolean;
    /** サーバが割り当てた device-name（TN3270E 時のみ） */
    get assignedDeviceName(): string | undefined;
    /** ホストが NEW-ENVIRON を交渉してきたか（素の事実） */
    get negotiatedNewEnviron(): boolean;
    /**
     * **相手が IBM i か。**
     *
     * 根拠は「NEW-ENVIRON を交渉してきたか」——実測で IBM i だけが `DO NEW-ENVIRON` を出し、
     * 5250 流のシードまで送ってくる。TK4- / z/OS は出さない。
     *
     * **`isTn3270e` では見分けられない**。IBM i は `DO TN3270E` を提示しない（実測）。
     *
     * これが要るのは**キーの割り当てが違う**ため。IBM i では 3270 の `PF3` は F3 ではなく
     * 「画面の消去」で、5250 の F1〜F12 は `PA1` ＋ `PFn` で送る（`sendFunctionKey`）。
     */
    get isIbmI(): boolean;
    on<K extends keyof Events>(event: K, fn: (...args: Events[K]) => void): void;
    connect(): Promise<void>;
    /**
     * 既存の Transport に載せる（trace の replay・テスト用）。
     *
     * `connect()` を経由しない入口なので、**ここでも `negotiating` へ遷移させる**——
     * さもないと交渉が終わっても `disconnected` のままで `ready` にならない。
     */
    attach(transport: Transport): void;
    private onRecord;
    private waitNegotiated;
    snapshot(): ScreenSnapshot;
    setCursor(row: number, col: number): void;
    /**
     * カーソル位置から文字を入力する。**非保護欄にしか書けない**。
     *
     * 書いた欄の **MDT を立てる**（実機と同じく属性桁のビットに持つ）。
     */
    type(text: string): void;
    /**
     * **1 文字を置く。**
     *
     * 桁数の勘定が文字ごとに変わるので、バイト列をまとめて流し込むことはできない
     * （s3270 実測——欄に入り切らない文字は**手前まで書いて、その 1 文字だけを撥ねる**）:
     *
     * | 状況 | 要る桁 | 置くもの |
     * |---|---|---|
     * | DBCS 欄の日本語 | 2 | 生の 2 バイト |
     * | 混在欄の日本語（区間の外） | 4 | `SO` ＋ 2 バイト ＋ `SI` |
     * | 混在欄の日本語（`SI` の上） | 3 | 2 バイト ＋ `SI` を 1 つ右へ |
     * | 英数 | 1 | 1 バイト |
     */
    private typeOne;
    /**
     * `from` から `len` 桁が書けるか。
     *
     * **打ち始めた欄から外れたら「入り切らない」**（`FIELD_OVERFLOW`）。
     * 欄の切れ目に当たったのか、そもそも保護欄なのかで利用者が次に取る手が変わるので分けている
     * ——欄を埋め切った続きは属性桁ではなく**次の欄の中**に当たることがあり、
     * そこを `FIELD_PROTECTED` と言うと「非保護欄に打ったのに保護と言われる」ことになる。
     */
    private assertRoom;
    /** 挿入モードか */
    get insertMode(): boolean;
    /** 挿入モードを切り替える（`Reset` に相当するのは `setInsertMode(false)`） */
    setInsertMode(on: boolean): void;
    /** **入力欄をすべて消してホームへ**（入力消去キー）。MDT も落ちる（実測） */
    eraseInput(): void;
    /** **重複キー**。0x1c を置いて**次の欄へ飛ぶ**（実測） */
    dup(): void;
    /** **欄区切りキー**。0x1e を置いてカーソルを 1 つ進めるだけ（実測） */
    fieldMark(): void;
    /** 制御文字を 1 桁置く（`Dup` / `Field Mark`）。カーソルは呼び手が決める */
    private putControl;
    /** **最初の非保護桁へ**（ホームキー）。非保護欄が無ければ 0 桁目 */
    home(): void;
    /** **次の非保護欄の先頭へ**（タブ）。最後まで行ったら先頭へ回り込む */
    tab(): void;
    /**
     * **手前の非保護欄の先頭へ**（後退タブ）。
     * **欄の途中にいるなら、まずその欄の先頭へ**戻る（実測）——1 回で前の欄まで飛ばない。
     */
    backTab(): void;
    /**
     * **カーソルを 1 文字ぶん左右へ。**
     *
     * **欄をまたぐ**——属性桁の上にも乗る（実測。移動キーは欄を見ない）。
     * DBCS の上だけは 1 文字＝2 桁として動く。
     */
    left(): void;
    right(): void;
    /**
     * **上下は真上・真下へ**（1 行ぶん）。
     * **DBCS の右半分に着いてもそのまま**（実測。左右と違って寄せない）。
     */
    up(): void;
    down(): void;
    /**
     * **次の行の頭へ**（改行キー）。そこが打てない桁なら**その先の非保護欄の先頭**まで進む
     * （実測: 行頭が非保護ならそこで止まり、保護なら次の欄まで飛ぶ）。
     */
    newline(): void;
    /**
     * **カーソルを 1 文字ぶん左へ**（3270 の後退キー。**消さない**）。
     * DBCS の上では 2 桁動く（実測: s3270 の `BackSpace()` はカーソルだけを動かす）。
     */
    backspace(): void;
    /**
     * **カーソルの手前の 1 文字を消す**（破壊的な後退）。
     * 混在欄で区間が空になったら `SO` と `SI` も落とす（実測）。
     */
    erase(): void;
    /**
     * **カーソル位置の 1 文字を消し、後ろを詰める**（削除キー）。
     * DBCS なら 2 桁ぶん詰める。カーソルは動かない。
     */
    delete(): void;
    /** **カーソルから欄の終わりまで消す**（EOF 消去）。カーソルは動かない */
    eraseEof(): void;
    /**
     * **挿入のために欄の中身を右へずらす。**
     *
     * ずらせるのは**欄の末尾に NUL が `n` 桁ある**ときだけ——足りなければ何も動かさず
     * `FIELD_OVERFLOW`（実測: 満杯の欄への挿入は s3270 も撥ねる）。
     */
    private shiftRight;
    /** `from` から `len` 桁を NUL にして MDT を立てる */
    private blank;
    /** その桁を含む欄の**次の属性桁**の位置 */
    private fieldEnd;
    private distance;
    /** その桁の DBCS 状態（SBCS のセッションでは常に `DB.NONE`） */
    private dbcsAt;
    /**
     * **編集の後始末。** ホストの書き込みと同じ均しを掛ける
     * ——成立しない DBCS の対を空白に、宙に浮いた左半分を NUL に。
     * s3270 もキー操作の後に同じ処理を通している（実測: DBCS 欄で消した桁が空白になる）。
     */
    private afterEdit;
    /** カーソルのいる欄が DBCS をどう受け取るか */
    private fieldKind;
    /** AID キーを送る。送信後はキーボードがロックされ、ホストの restore で解ける */
    send(key: AidKey): void;
    /**
     * **5250 の F キー（1〜24）を送る。**
     *
     * IBM i では 3270 の `PFn` は F キーではない——`PF3` は「画面の消去」で、
     * F キーを押すには **`PA1` を押してから `PFn`** を押す（IBM i 自身の
     * 「ヘルプ－ 3270 キーボード・マッピング」画面。3270 で繋いで `PF2`）。
     *
     * ```
     * PA1 PF1..PF12 → F1..F12
     * PA2 PF1..PF12 → F13..F24
     * ```
     *
     * **F13〜F24 は素の `PF13`〜`PF24` で足りる**（実測。往復が 1 回で済むので短い方を採る）。
     *
     * `PA1` を送ると**キーボードが施錠される**ので、解けるのを待ってから `PFn` を送る。
     * 実測では **31 ミリ秒**で解けた。解けなければ時間切れで断る——
     * 黙って握ると「押したのに何も起きない」になり、原因にたどり着けない。
     *
     * メインフレーム（z/OS / TK4-）では素の `PFn` をそのまま送る（従来どおり）。
     */
    sendFunctionKey(n: number, opts?: {
        timeoutMs?: number;
    }): Promise<void>;
    /** 施錠が解けるまで待つ。解けなければ**理由を言って断る** */
    private waitUnlocked;
    /** 変更された欄（MDT が立っている欄）の一覧。デバッグ・検証用 */
    modifiedFields(): {
        row: number;
        col: number;
        value: string;
    }[];
    close(): void;
    private assertUnlocked;
}
/** テスト・検証で属性を直接読みたいとき用 */
export { parseFieldAttr };
//# sourceMappingURL=session.d.ts.map