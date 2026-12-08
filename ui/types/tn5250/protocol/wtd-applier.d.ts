import { type Codec } from "@ts5250/ebcdic";
import { type ScreenBuffer } from "../screen/buffer.js";
import type { WriteExtent } from "../screen/types.js";
import { type PcCommandRequest } from "./pc-command.js";
/** 応答の要る命令 1 つ（`ApplyResult.responses`） */
export type ResponseSlot = {
    kind: "save";
    index: number;
} | {
    kind: "wsf";
    index: number;
}
/**
 * READ SCREEN（0x62）系。**応答は命令の時点の画面で組む**（`record`。ACS は READ SCREEN の命令に達した時点で画面を送る——実機の ACS のコア〔DSM の READSCRTIMING〕で
 * `[READ SCREEN][WTD で OLD→NEW]` の応答は OLD、`[WTD][READ SCREEN]` は NEW。`20260929-response-content-timing`）。~~レコードを適用し終えた画面~~
 */
 | {
    kind: "read-screen";
    record?: Uint8Array;
} | {
    kind: "read-screen-ext" | "read-immediate" | "read-mdt-imm-alt";
};
/** WSF への応答の 1 本（`ApplyResult.wsfReplies`） */
export type WsfReply = {
    kind: "query";
} | {
    kind: "d972";
    flags: number;
    next: number;
};
/** データストリーム適用の結果（キーボード状態の遷移は Session が判断する） */
export interface ApplyResult {
    lockKeyboard: boolean;
    unlockKeyboard: boolean;
    /** Read 系コマンドを受けた（＝ホストが入力を待っている） */
    readRequested: boolean;
    /**
     * **入力待ちに入った Read のコマンドバイト**（`0x52` / `0x82` / `0x42`）。
     *
     * **応答の形式がこれで変わる。** `0x52`/`0x82` は `SBA + MDT の立った欄`、
     * `0x42` は **SBA 無し・全欄・欄長そのまま**（`buildReadInputFieldsResponse`）。
     * どの Read で待たされているかを憶えておかないと、次の AID で誤った形式を返す。
     */
    readCommand?: number;
    alarm: boolean;
    /** ホストが 5250 QUERY を送ってきた（Query Reply を返す必要がある） */
    queryRequested: boolean;
    /**
     * **否定応答で返すセンス・コード**（`20260921-negative-responses`）。立ったらレコードの残りは読まない（ACS `DS5250.processCommand` は
     * `sense_code` が立つとループを抜け、`tokenizeData` の終わりで否定応答を送る）。ACS と同じ条件でだけ立てる:
     * コマンドの位置に ESC が無い（0x10050121。WSF の長さが 0・1 のときも、長さの 2 バイトが次のコマンドとして読まれてここへ来る）・ROLL の指定が不正（0x1005012C）・CLEAR UNIT ALTERNATE の引数が 0 でない（0x10030101）・
     * WSF D9/72 のフラグに 0x80（0x10050112）。**返さないとホストは入力コマンドを待ち続ける**（社内機で WSF D9/72 の 0x80 を DSM に出させて実測。
     * ACS では `QsnPutInpCmd` が CPFA304 で戻り、当 PJ ではキーボードが施錠されたままになった）
     */
    senseCode?: number;
    /**
     * **WSF への応答（起きた順）**。ACS `DS5250.processWSF` は WSF ごとにその場で応答を送る（`20260921-wsf-d9-72` の節目の点検の指摘。
     * ~~Query と D9/72 のどちらか 1 本~~——同じレコードに WSF が 2 つあると片方の応答が落ち、D9/72 ならホストが待ち続けた）。
     * - `query`: クラス D9・種類 70 で、フラグ（SF の 5 バイト目）が 0（ACS は 0 のときだけ応答する）
     * - `d972`: クラス D9・種類 72・長さ 6（`20260921-wsf-d9-72`。**応答しないとホストは待ち続ける**——社内機で DSM に出させたところ、
     *   応答が無いままキーボードが施錠され続けた）。値は SF の 5 バイト目（フラグ）と 6 バイト目。フラグ 0x80 は応答せず否定応答
     */
    wsfReplies: WsfReply[];
    /**
     * **ホストのエラーのメッセージを出している間に来た WTD の位置**（`data` の中の ESC の添字。`20260927-host-error-hold`）。
     * ACS は WRITE ERROR CODE のメッセージを出している間、WTD の処理の頭で待ち（`DS5250.checkContention`）、エラー状態を抜けてから処理する。
     * 立っていれば、ここから後ろ（WTD とその後ろのコマンド）はまだ処理していない——呼び出し側が溜めて、抜けたときに処理する
     */
    heldFrom?: number;
    /** このレコードに WRITE ERROR CODE（0x21 / 0x22）があった（ACS はここで `initKeyboard`＝エラー状態なら施錠を解く。`20260927-wec-only-unlock`） */
    errorCodeWritten?: true;
    /**
     * **その場で戻る否定応答で終わった**（`abortRecord`）。ACS はこのときレコードの終わりの処理を飛ばし、SAVE PARTIAL の応答を
     * 次のレコードの終わりで送る（`bSavePartial` を先頭で捨てない。`20260927-early-return-rest`。実機のワイヤでも否定応答の後に来た）
     */
    earlyReturn?: boolean;
    /**
     * **このレコードで起きた退避の一覧**（起きた順。SAVE SCREEN / SAVE PARTIAL SCREEN）。
     * 空でなければ、**1 件につき 1 本の応答をホストへ返す必要がある**——返さないとホストは
     * 先へ進まない（SEU の F1 でヘルプが返らなかった／QSH が「待機中」で固まった原因）。
     *
     * **真偽値ではなく一覧なのは、1 レコードに SAVE が 2 回入る形に耐えるため。**
     * 応答を組むのはレコードを流し終えた後なので、真偽値だと「どの段に積荷を添えるか」が
     * 分からなくなる（`20260920-restore-screen-parity` の T4 独立点検で実測: 2 段目の RESTORE で
     * 積荷が適用され、欠陥が無警告で再発した）。`depth` は `ScreenBuffer.saveScreen()` が返した段の番号。
     *
     * `params` は SAVE PARTIAL の 5 バイト。**応答には写さない**（ホストは使っていない。
     * `save-screen.ts` の注記）——記録として持つだけ。
     */
    saveRequests: {
        kind: "full" | "partial";
        depth: number;
        params?: Uint8Array;
    }[];
    /** ホストが READ SCREEN を送ってきた（現在の画面イメージを送り返す必要がある） */
    readScreenRequested: boolean;
    /**
     * **応答の要る命令の出てきた順**（`20260928-response-order`）。ACS `DS5250.processCommand` は命令を順に処理し、SAVE・WSF・READ SCREEN 系の応答を
     * その場で送る——同じレコードの `[WSF Query][SAVE SCREEN]` は Query の応答が先（実機の ACS のワイヤ）。呼び出し側はこの順に応答を組んで送る。
     * `save` / `wsf` は `saveRequests` / `wsfReplies` の添字
     */
    responses: ResponseSlot[];
    /**
     * READ IMMEDIATE（0x72）が来た。**利用者を待たずにその場で欄を送り返す**
     * （`buildReadImmediateResponse`）。`readRequested` と違い**入力待ちに入らない**。
     */
    readImmediateRequested: boolean;
    /**
     * READ MDT IMMEDIATE ALT（0x83）が来た。`0x72` と同じく即送信だが、
     * **MDT の立った欄だけ**を送る（`buildReadMdtImmediateAltResponse`）。
     */
    readMdtImmediateAltRequested: boolean;
    /** ホストが READ SCREEN EXTENDED を送ってきた（0x62 とは応答形式が異なる） */
    readScreenExtendedRequested: boolean;
    /**
     * **このレコードがカーソルを置いた**（WTD の終わりの `placeCursorAfterWtd`・RESTORE・エラーのレコード）。
     * ~~偽なら呼び出し側が既定動作（先頭入力欄へ）を適用する~~——既定位置も WTD の終わりで置く
     * （ACS `preprocessWCC2`。`20260921-cursor-per-wtd-acs`）。READ では触れない。
     */
    cursorSet: boolean;
    /**
     * CC2 がメッセージ待ち表示（MW）を点けた／消した。**触れなかったら `undefined`**
     * （前の状態を保つ。CC2 のビットが立っていない WTD で消してはいけない）。
     */
    messageWaiting?: boolean;
    /**
     * PC Organizer（`STRPCCMD`）のコマンドを受けた。呼び出し側が実行し、実行キーを返す
     * （`pc-command.ts`。**実行の可否に関わらず実行キーは返す**——返さないとホストが待ち続ける）
     */
    pcCommand?: PcCommandRequest;
    /** PC Organizer 終了の標識を受けた（コマンドは伴わない。実行キーだけ返す） */
    pcCommandEnd?: boolean;
    /**
     * このレコードの書き込み範囲（`ScreenSnapshot.lastWrite` と同じ値）。
     * 窓かどうかの判定材料。詳細は `WriteExtent` を参照。
     */
    lastWrite: WriteExtent;
    /**
     * このレコードで RESTORE SCREEN / RESTORE PARTIAL SCREEN が**成功した回数**。
     * 退避スタックが空で復元できなかった回は数えない。
     *
     * **本番の分岐には使わない**（復元した入力状態は `restoredReadCommand` で渡す）。
     * 残してあるのは、テストと障害切り分けで「復元が本当に成立したか」を外から見るため
     * ——`restoredReadCommand` は積荷を添えた段でしか埋まらないので、これだけでは
     * 「復元が起きなかった」と「積荷が無かった」を区別できない
     * （`20260920-restore-screen-parity` review ラウンド 1）。
     */
    restoredCount: number;
    /**
     * 復元した画面が待っていた READ のコマンドバイト（ACS `Save5250Net.SavePendingRead`）。
     * このレコードで複数回復元したら**最後のもの**。
     * **セッション層は `applyDataStream` の直後にこれを反映すること**——後段には早期 return が
     * 並んでおり、同じレコードに READ SCREEN 等が載っていると届かない
     * （`20260920-restore-screen-parity` の cross 点検で実測）。
     */
    restoredReadCommand?: number;
    /** 復元した画面の退避の時点で READ が出ていたか（`RestoreResult.readOutstanding`） */
    restoredReadOutstanding?: boolean;
}
/** 標識照合＋コマンド本文の読み取りに覗く最大バイト数 */
export type WarnFn = (message: string) => void;
/**
 * 1 レコード分のデータストリーム（ESC+コマンド列）を ScreenBuffer に適用する。
 *
 * ~~未知のコマンド（ESC 直後の 1 バイト）は警告してレコードの残りを打ち切る
 * （レコード境界で再同期。spec「エラー処理」）~~ → 未知のコマンドは 1 バイト読み飛ばして続け、コマンドの位置に ESC が無ければ
 * 否定応答 0x10050121 で打ち切る（ACS `processCommand`。`20260921-negative-responses`）。**未知のオーダー（WTD の中の 1 バイト）は
 * 次の ESC まで読み飛ばして次のコマンドから復帰する**——ここでレコード全部を捨てると、
 * 未知のオーダーより後ろにある WRITE（キーボード解放）や READ ごと失われ、
 * ホストは応答したつもりでもクライアントの鍵盤が開かないまま固まる
 * （実機で正体不明のオーダーに当たったときに観測）。
 */
export declare function applyDataStream(data: Uint8Array, buf: ScreenBuffer, codec: Codec, warn?: WarnFn,
/** `holdWtd`: WTD を処理する前に聞く。true なら WTD から後ろを処理せず `heldFrom` を返す（ホストのエラーの保留。`ApplyResult.heldFrom`） */
opts?: {
    holdWtd?: () => boolean;
    /** CLEAR UNIT・CLEAR UNIT ALTERNATE・WRITE ERROR CODE の頭で呼ぶ（ACS はここで `clearSysreqMode`＝SysReq の行を閉じる。`20260927-sysreq-line-hold`） */
    onClearSysReq?: () => void;
    /** READ SCREEN（0x62・0x66・0x6a）の命令に達した時点の画面で応答のレコードを組む（`ResponseSlot` の `record`）。無ければ呼び出し側が適用し終えてから組む */
    buildReadScreen?: () => Uint8Array;
}): ApplyResult;
/** 否定応答のセンス・コード（ACS `DS5250` の `setSenseCode` / `sense_code` の値） */
export declare const SENSE: {
    readonly COMMAND_EXPECTED: 268763425;
    /** WTD のオーダーの行・桁が画面の外（SBA・IC・MC・RA・EA） */
    readonly ORDER_ADDRESS: 268763426;
    /** RA・EA の行き先が今の位置より前 */
    readonly ORDER_BACKWARD: 268763427;
    /** SOH の長さが 0 か 8 以上 */
    readonly SOH_LENGTH: 268763435;
    /** EA の長さが 2〜5 でない */
    readonly EA_LENGTH: 268763437;
    /** 属性タイプが扱えない（ACS `SC_Invalid_AttributeType`。EA のタイプ・WEA のタイプ。`EA_LENGTH` と同じ値——ACS は EA の長さの誤りにも同じセンスを使う） */
    readonly ATTRIBUTE_TYPE: 268763437;
    /** 属性の値が扱えない（ACS `SC_Invalid_Attribute`。WEA タイプ 5 の値） */
    readonly ATTRIBUTE_VALUE: 268763439;
    /** 書く位置が画面の外（ACS `SC_WritePastDisplayEnd`。WEA） */
    readonly WRITE_PAST_END: 268763434;
    readonly ROLL_PARAM: 268763436;
    readonly CLEAR_UNIT_ALTERNATE_PARAM: 268632321;
    /** 知らないオペコード（ACS `processPassthru` の `default`。値は CLEAR UNIT ALTERNATE の引数の誤りと同じ） */
    readonly UNKNOWN_OPCODE: 268632321;
    readonly WSF_D972_FLAG: 268763410;
    /** WDSF の長さ（LL）が 4 未満（ACS `ENPTUI5250.processWSFOrder`） */
    readonly WDSF_LENGTH: 268763408;
    /** WDSF のクラスが 0xD9 でない・知らない型（同上） */
    readonly WDSF_CLASS: 268763409;
    /** WDSF の構造体が短すぎる（選択欄・窓・スクロール・バー。ACS `checkMajorLength`） */
    readonly WDSF_MINOR: 268763411;
    /** 罫線（0x60・0x61）の矩形が画面の外（ACS `processClearGrid`・`processDefineGridMinor`） */
    readonly WDSF_GRID_POSITION: 268763473;
    /** 罫線（0x60）のマイナー構造体の型が 0〜7 の外（ACS `processDefineGridMinor` の switch の default） */
    readonly WDSF_GRID_MINOR_TYPE: 268763472;
    /** 罫線（0x60）のマイナー構造体の反復・間隔が 0（ACS `processDefineGridMinor`） */
    readonly WDSF_GRID_REPEAT_SPACING: 268763474;
    /** 欄を表に入れられない（ACS `addFieldToFFT` が null。`fieldAddFailure`） */
    readonly FIELD_ADD: 268763429;
    /** SF の属性が 0x20〜0x3F でない（製品の ACS の `isValidStartOfFieldAttribute`） */
    readonly FIELD_ATTRIBUTE: 268763440;
    /** WRITE DATA（WDSF 0x54）の形が分からない・欄の先頭でない（ACS `processWriteData`） */
    readonly WRITE_DATA: 268763456;
    /** WRITE DATA のデータが欄より長い（同上） */
    readonly WRITE_DATA_LENGTH: 268763457;
};
//# sourceMappingURL=wtd-applier.d.ts.map