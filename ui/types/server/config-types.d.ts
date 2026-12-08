import type { TcpKeepAliveOptions } from "@ts5250/base";
/**
 * 接続設定の型（システム / セッション設定の 2 階層）。
 *
 * 2 軸で整理する:
 *   - **保管場所**: サーバー設定（profiles.json・admin 専用）/ 個人設定（connections.json・所有者のみ）
 *   - **階層**: システム（どこへ・誰として）/ セッション設定（どう使うか）
 *
 * **セッションスキーマを 2 本立てにしているのは信頼境界のため**（design の判断）。
 * printer 出力（`autoPdfDir` 等）はサーバー上の任意パスへのファイル書き込みに直結する
 * （printer-output.ts が設定値をそのまま `join` に渡す）。共通スキーマ 1 本にして
 * `printer` を optional にすると個人設定でも通ってしまうため、**個人側の型にそもそも持たせない**。
 */
import { z } from "zod";
export declare const screenSizeSchema: z.ZodEnum<{
    "24x80": "24x80";
    "27x132": "27x132";
}>;
/**
 * セッション種別。
 *
 * `dtaqwatch` は**サービス型**——人が画面を触るのではなく、設定が仕事をする
 * （データ待ち行列を常駐監視する）。装置名も画面サイズも使わない
 * （`20260723-dtaq-watch-notify` spec 方針1・research F5）。
 */
export declare const sessionTypeSchema: z.ZodEnum<{
    display: "display";
    printer: "printer";
    dtaqwatch: "dtaqwatch";
    msgwatch: "msgwatch";
}>;
/**
 * **開いた直後／サーバー起動直後に待ち受けを開始するか**（既定 true）。
 *
 * 「自動起動」ではなく「**自動で待ち受けを開始する**」。セッションの場合、
 * セッション自体は開かれている（起動している）——自動なのは待ち受けの開始の方。
 *
 * 1 つの設定が 2 つの文脈で同じ意味になる:
 * - サービス: **サーバー起動時**に待ち受けを開始する
 * - セッション: **開いた直後**に待ち受けを開始する
 *
 * **既定を true にするのは、いまある定義の挙動を変えないため**——
 * false を既定にすると、アップグレードで「開いても何も起きない」に変わる（design D3）。
 */
export declare const autoStartSchema: z.ZodOptional<z.ZodBoolean>;
/**
 * 常駐監視するデータ待ち行列の指定。
 *
 * **信頼設定ではない**——サーバー上のパス書き込み・コマンド実行・秘密のいずれにも触れないので、
 * サーバー設定・個人設定の両方が持てる（`watermark` と同じ理屈）。
 *
 * **監視はエントリを取り出して消す**（本番のコンシューマの取り分を奪う）。
 * その注意は UI 側で常時出す（`opMessages.ts` の `MSG_WATCH_CONSUMES`）。
 */
export declare const dtaqWatchSchema: z.ZodObject<{
    library: z.ZodString;
    name: z.ZodString;
    encoding: z.ZodOptional<z.ZodEnum<{
        utf8: "utf8";
        base64: "base64";
        ebcdic: "ebcdic";
    }>>;
    key: z.ZodOptional<z.ZodString>;
    search: z.ZodOptional<z.ZodEnum<{
        EQ: "EQ";
        NE: "NE";
        LT: "LT";
        LE: "LE";
        GT: "GT";
        GE: "GE";
    }>>;
}, z.core.$strict>;
/**
 * 常駐で待ち受けるメッセージ待ち行列の指定。
 *
 * **消費しない**——`QMHRCVM` を `*SAME` で呼ぶので、読んでもメッセージは残る。
 * データ待ち行列の監視と違い「本番のコンシューマの取り分を奪う」問題が無いので、
 * `MSG_WATCH_CONSUMES` の注意は出さない（出すと嘘になる）。
 *
 * **信頼設定ではない**（`dtaqWatch` と同じ理屈）。
 */
export declare const msgWatchSchema: z.ZodObject<{
    library: z.ZodString;
    name: z.ZodString;
    onlyInquiry: z.ZodOptional<z.ZodBoolean>;
    includeExisting: z.ZodOptional<z.ZodBoolean>;
}, z.core.$strict>;
export type SessionType = z.infer<typeof sessionTypeSchema>;
export type DtaqWatchSpec = z.infer<typeof dtaqWatchSchema>;
export type MsgWatchSpec = z.infer<typeof msgWatchSchema>;
/**
 * 待ち受け 1 本の指定。**種類で分かれる**。
 *
 * データ待ち行列側に `kind` を持たせていないのは、既存の設定ファイルに
 * 後から必須項目を足さないため（省略＝`dtaq`）。
 */
export type WatchSpec = (DtaqWatchSpec & {
    kind?: "dtaq" | undefined;
}) | (MsgWatchSpec & {
    kind: "msgq";
});
/** プリンターセッションのサーバー側出力設定（PDF 自動蓄積・自動印刷）。**信頼設定** */
export declare const printerSchema: z.ZodObject<{
    service: z.ZodOptional<z.ZodBoolean>;
    autoPdfDir: z.ZodOptional<z.ZodString>;
    autoPrint: z.ZodOptional<z.ZodString>;
    pdfFontPath: z.ZodOptional<z.ZodString>;
    pdfFontName: z.ZodOptional<z.ZodString>;
    pageSize: z.ZodOptional<z.ZodString>;
    fontSize: z.ZodOptional<z.ZodNumber>;
}, z.core.$strip>;
export type PrinterConfig = z.infer<typeof printerSchema>;
/**
 * PC Organizer（`STRPCCMD`）でホストから届いたコマンドの実行設定。**信頼設定**。
 *
 * `printer` と同じ理由でサーバー設定のセッションにしか持たせない——
 * こちらはサーバー機での**任意コマンド実行**そのもので、`autoPdfDir` より強い権限にあたる。
 * 既定は無効（`enabled` 省略＝false）で、明示的に入れたときだけ動く。
 */
export declare const pcCommandSchema: z.ZodObject<{
    enabled: z.ZodOptional<z.ZodBoolean>;
    timeoutMs: z.ZodOptional<z.ZodNumber>;
    cwd: z.ZodOptional<z.ZodString>;
    allow: z.ZodOptional<z.ZodArray<z.ZodString>>;
}, z.core.$strict>;
export type PcCommandSettings = z.infer<typeof pcCommandSchema>;
/**
 * ウォーターマーク（画面に重ねる透かし）。ACS の透かしと同じ用途——
 * **本番機と検証機を一目で見分ける**ために、画面全体へ薄く文字を敷く。
 *
 * **信頼設定ではない**（サーバー上のパス書き込み・コマンド実行・秘密のいずれにも触れず、
 * 描くのは要求元のブラウザだけ）。したがって個人設定にも持たせる＝`sessionBase` に置く。
 * ホストへは一切送らない（`ConnectOptions` に写さない）表示だけの設定である。
 */
export declare const watermarkSchema: z.ZodObject<{
    text: z.ZodString;
    enabled: z.ZodOptional<z.ZodBoolean>;
    opacity: z.ZodOptional<z.ZodNumber>;
    size: z.ZodOptional<z.ZodNumber>;
    layout: z.ZodOptional<z.ZodEnum<{
        tile: "tile";
        center: "center";
    }>>;
    angle: z.ZodOptional<z.ZodNumber>;
    color: z.ZodOptional<z.ZodString>;
}, z.core.$strict>;
export type Watermark = z.infer<typeof watermarkSchema>;
/** 自動サインオンの資格情報。**システムだけが持つ**（セッション設定は持たない） */
export declare const signonSchema: z.ZodObject<{
    user: z.ZodString;
    passwordEnv: z.ZodOptional<z.ZodString>;
    passwordEnc: z.ZodOptional<z.ZodString>;
}, z.core.$strict>;
export type Signon = z.infer<typeof signonSchema>;
/** システム = 接続先 + 資格情報 + 既定 CCSID。セッション設定の親 */
export declare const systemSchema: z.ZodObject<{
    id: z.ZodString;
    name: z.ZodString;
    host: z.ZodString;
    port: z.ZodOptional<z.ZodNumber>;
    tls: z.ZodOptional<z.ZodBoolean>;
    ccsid: z.ZodOptional<z.ZodNumber>;
    katakanaVariant: z.ZodOptional<z.ZodEnum<{
        katakana: "katakana";
        "katakana-ex": "katakana-ex";
    }>>;
    spoolCcsid: z.ZodOptional<z.ZodNumber>;
    ifsPath: z.ZodOptional<z.ZodString>;
    sqlInitial: z.ZodOptional<z.ZodString>;
    color: z.ZodOptional<z.ZodNumber>;
    owner: z.ZodOptional<z.ZodString>;
    signon: z.ZodOptional<z.ZodObject<{
        user: z.ZodString;
        passwordEnv: z.ZodOptional<z.ZodString>;
        passwordEnc: z.ZodOptional<z.ZodString>;
    }, z.core.$strict>>;
}, z.core.$strict>;
export type System = z.infer<typeof systemSchema>;
/**
 * 操作・生存の合図が途絶えてから切るまでの時間。`"never"`＝切らない（永続）/ 数値＝**分**（1〜1440）。
 * 未設定はサーバー既定（`--idle-timeout`。既定は永続）に従う。
 *
 * **`0` も `null` も「切らない」の印にしない。** 未設定・転記漏れと見分けが付かなくなる。
 * 三者（未設定 / 永続 / 有限）を型で分けておくのが要点（spec 方針2）。
 */
export declare const idleTimeoutSchema: z.ZodUnion<readonly [z.ZodLiteral<"never">, z.ZodNumber]>;
export type IdleTimeout = z.infer<typeof idleTimeoutSchema>;
/**
 * 設定値（分 or `"never"`）を `SessionManager` の内部表現（ms or `"never"`）へ変換する。
 * 未設定は `undefined` のまま返す——**マネージャ既定に従う**という意味を潰さないため。
 */
export declare function idleTimeoutToMs(v: IdleTimeout | undefined): number | "never" | undefined;
/**
 * **素のオブジェクト版**（`superRefine` を付ける前）。
 *
 * `.superRefine()` を付けると `ZodEffects` になり **`.omit()` が使えなくなる**。
 * `ConfigStore.parseSessionInput` は `id` を除いて検証するため `.omit()` が必要なので、
 * 素の版も公開して、整合チェックは呼び出し側で重ねてかける（`sessionInputSchema`）。
 */
/**
 * **待ち行列サービスの転送先**（`20260801-dtaq-webhook`）。**信頼設定**。
 *
 * ## なぜサーバー設定にしか置けないか
 *
 * これは**サーバーから外へ出ていくデータ経路**である。個人設定に置けると、一般利用者が
 * 「サーバーが読めるキューの中身を自分の URL へ送る」設定を作れてしまう——
 * `printer.autoPdfDir`（サーバー上の任意パスへの書き込み）と同格の力を持つ。
 *
 * ## 失敗はデータの喪失である
 *
 * **監視は消費する**（読んだ時点でホストからエントリが消える）。プリンターの自動出力とは
 * 性格が違い、失敗しても取り直せない。だから「諦め方」を設定として持つ
 * （`maxAttempts`）——黙って永久に再試行するのも、1 回で捨てるのも危ない。
 */
export declare const webhookSchema: z.ZodObject<{
    url: z.ZodString;
    secretEnc: z.ZodOptional<z.ZodString>;
    secretEnv: z.ZodOptional<z.ZodString>;
    secretHeader: z.ZodOptional<z.ZodString>;
    timeoutMs: z.ZodOptional<z.ZodNumber>;
    maxAttempts: z.ZodOptional<z.ZodNumber>;
}, z.core.$strict>;
export type WebhookConfig = z.infer<typeof webhookSchema>;
export declare const serverSessionObject: z.ZodObject<{
    printer: z.ZodOptional<z.ZodObject<{
        service: z.ZodOptional<z.ZodBoolean>;
        autoPdfDir: z.ZodOptional<z.ZodString>;
        autoPrint: z.ZodOptional<z.ZodString>;
        pdfFontPath: z.ZodOptional<z.ZodString>;
        pdfFontName: z.ZodOptional<z.ZodString>;
        pageSize: z.ZodOptional<z.ZodString>;
        fontSize: z.ZodOptional<z.ZodNumber>;
    }, z.core.$strip>>;
    pcCommand: z.ZodOptional<z.ZodObject<{
        enabled: z.ZodOptional<z.ZodBoolean>;
        timeoutMs: z.ZodOptional<z.ZodNumber>;
        cwd: z.ZodOptional<z.ZodString>;
        allow: z.ZodOptional<z.ZodArray<z.ZodString>>;
    }, z.core.$strict>>;
    webhook: z.ZodOptional<z.ZodObject<{
        url: z.ZodString;
        secretEnc: z.ZodOptional<z.ZodString>;
        secretEnv: z.ZodOptional<z.ZodString>;
        secretHeader: z.ZodOptional<z.ZodString>;
        timeoutMs: z.ZodOptional<z.ZodNumber>;
        maxAttempts: z.ZodOptional<z.ZodNumber>;
    }, z.core.$strict>>;
    id: z.ZodString;
    name: z.ZodString;
    system: z.ZodString;
    sessionType: z.ZodEnum<{
        display: "display";
        printer: "printer";
        dtaqwatch: "dtaqwatch";
        msgwatch: "msgwatch";
    }>;
    terminal: z.ZodOptional<z.ZodEnum<{
        5250: "5250";
        3270: "3270";
        vt: "vt";
    }>>;
    vtEncoding: z.ZodOptional<z.ZodEnum<{
        "utf-8": "utf-8";
        shift_jis: "shift_jis";
        "euc-jp": "euc-jp";
    }>>;
    model3270: z.ZodOptional<z.ZodUnion<readonly [z.ZodLiteral<2>, z.ZodLiteral<5>]>>;
    autoStart: z.ZodOptional<z.ZodBoolean>;
    deviceName: z.ZodOptional<z.ZodString>;
    deviceNameRetry: z.ZodOptional<z.ZodBoolean>;
    keepAlive: z.ZodOptional<z.ZodBoolean>;
    keepAliveOptions: z.ZodOptional<z.ZodObject<{
        initialDelayMs: z.ZodOptional<z.ZodNumber>;
        intervalMs: z.ZodOptional<z.ZodNumber>;
        count: z.ZodOptional<z.ZodNumber>;
    }, z.core.$strict>>;
    connectionHold: z.ZodOptional<z.ZodUnion<readonly [z.ZodLiteral<"never">, z.ZodNumber]>>;
    associatedPrinter: z.ZodOptional<z.ZodString>;
    associatedPrinterSession: z.ZodOptional<z.ZodString>;
    associatedPrinterTimeout: z.ZodOptional<z.ZodNumber>;
    closeAssociatedPrinterWithLastSession: z.ZodOptional<z.ZodBoolean>;
    rescueAction: z.ZodOptional<z.ZodEnum<{
        hold: "hold";
        delete: "delete";
    }>>;
    transformTo: z.ZodOptional<z.ZodString>;
    screenSize: z.ZodOptional<z.ZodEnum<{
        "24x80": "24x80";
        "27x132": "27x132";
    }>>;
    ccsid: z.ZodOptional<z.ZodNumber>;
    katakanaVariant: z.ZodOptional<z.ZodEnum<{
        katakana: "katakana";
        "katakana-ex": "katakana-ex";
    }>>;
    enhanced: z.ZodOptional<z.ZodBoolean>;
    watermark: z.ZodOptional<z.ZodObject<{
        text: z.ZodString;
        enabled: z.ZodOptional<z.ZodBoolean>;
        opacity: z.ZodOptional<z.ZodNumber>;
        size: z.ZodOptional<z.ZodNumber>;
        layout: z.ZodOptional<z.ZodEnum<{
            tile: "tile";
            center: "center";
        }>>;
        angle: z.ZodOptional<z.ZodNumber>;
        color: z.ZodOptional<z.ZodString>;
    }, z.core.$strict>>;
    dtaqWatch: z.ZodOptional<z.ZodObject<{
        library: z.ZodString;
        name: z.ZodString;
        encoding: z.ZodOptional<z.ZodEnum<{
            utf8: "utf8";
            base64: "base64";
            ebcdic: "ebcdic";
        }>>;
        key: z.ZodOptional<z.ZodString>;
        search: z.ZodOptional<z.ZodEnum<{
            EQ: "EQ";
            NE: "NE";
            LT: "LT";
            LE: "LE";
            GT: "GT";
            GE: "GE";
        }>>;
    }, z.core.$strict>>;
    msgWatch: z.ZodOptional<z.ZodObject<{
        library: z.ZodString;
        name: z.ZodString;
        onlyInquiry: z.ZodOptional<z.ZodBoolean>;
        includeExisting: z.ZodOptional<z.ZodBoolean>;
    }, z.core.$strict>>;
    idleTimeout: z.ZodOptional<z.ZodUnion<readonly [z.ZodLiteral<"never">, z.ZodNumber]>>;
}, z.core.$strict>;
export declare const serverSessionSchema: z.ZodObject<{
    printer: z.ZodOptional<z.ZodObject<{
        service: z.ZodOptional<z.ZodBoolean>;
        autoPdfDir: z.ZodOptional<z.ZodString>;
        autoPrint: z.ZodOptional<z.ZodString>;
        pdfFontPath: z.ZodOptional<z.ZodString>;
        pdfFontName: z.ZodOptional<z.ZodString>;
        pageSize: z.ZodOptional<z.ZodString>;
        fontSize: z.ZodOptional<z.ZodNumber>;
    }, z.core.$strip>>;
    pcCommand: z.ZodOptional<z.ZodObject<{
        enabled: z.ZodOptional<z.ZodBoolean>;
        timeoutMs: z.ZodOptional<z.ZodNumber>;
        cwd: z.ZodOptional<z.ZodString>;
        allow: z.ZodOptional<z.ZodArray<z.ZodString>>;
    }, z.core.$strict>>;
    webhook: z.ZodOptional<z.ZodObject<{
        url: z.ZodString;
        secretEnc: z.ZodOptional<z.ZodString>;
        secretEnv: z.ZodOptional<z.ZodString>;
        secretHeader: z.ZodOptional<z.ZodString>;
        timeoutMs: z.ZodOptional<z.ZodNumber>;
        maxAttempts: z.ZodOptional<z.ZodNumber>;
    }, z.core.$strict>>;
    id: z.ZodString;
    name: z.ZodString;
    system: z.ZodString;
    sessionType: z.ZodEnum<{
        display: "display";
        printer: "printer";
        dtaqwatch: "dtaqwatch";
        msgwatch: "msgwatch";
    }>;
    terminal: z.ZodOptional<z.ZodEnum<{
        5250: "5250";
        3270: "3270";
        vt: "vt";
    }>>;
    vtEncoding: z.ZodOptional<z.ZodEnum<{
        "utf-8": "utf-8";
        shift_jis: "shift_jis";
        "euc-jp": "euc-jp";
    }>>;
    model3270: z.ZodOptional<z.ZodUnion<readonly [z.ZodLiteral<2>, z.ZodLiteral<5>]>>;
    autoStart: z.ZodOptional<z.ZodBoolean>;
    deviceName: z.ZodOptional<z.ZodString>;
    deviceNameRetry: z.ZodOptional<z.ZodBoolean>;
    keepAlive: z.ZodOptional<z.ZodBoolean>;
    keepAliveOptions: z.ZodOptional<z.ZodObject<{
        initialDelayMs: z.ZodOptional<z.ZodNumber>;
        intervalMs: z.ZodOptional<z.ZodNumber>;
        count: z.ZodOptional<z.ZodNumber>;
    }, z.core.$strict>>;
    connectionHold: z.ZodOptional<z.ZodUnion<readonly [z.ZodLiteral<"never">, z.ZodNumber]>>;
    associatedPrinter: z.ZodOptional<z.ZodString>;
    associatedPrinterSession: z.ZodOptional<z.ZodString>;
    associatedPrinterTimeout: z.ZodOptional<z.ZodNumber>;
    closeAssociatedPrinterWithLastSession: z.ZodOptional<z.ZodBoolean>;
    rescueAction: z.ZodOptional<z.ZodEnum<{
        hold: "hold";
        delete: "delete";
    }>>;
    transformTo: z.ZodOptional<z.ZodString>;
    screenSize: z.ZodOptional<z.ZodEnum<{
        "24x80": "24x80";
        "27x132": "27x132";
    }>>;
    ccsid: z.ZodOptional<z.ZodNumber>;
    katakanaVariant: z.ZodOptional<z.ZodEnum<{
        katakana: "katakana";
        "katakana-ex": "katakana-ex";
    }>>;
    enhanced: z.ZodOptional<z.ZodBoolean>;
    watermark: z.ZodOptional<z.ZodObject<{
        text: z.ZodString;
        enabled: z.ZodOptional<z.ZodBoolean>;
        opacity: z.ZodOptional<z.ZodNumber>;
        size: z.ZodOptional<z.ZodNumber>;
        layout: z.ZodOptional<z.ZodEnum<{
            tile: "tile";
            center: "center";
        }>>;
        angle: z.ZodOptional<z.ZodNumber>;
        color: z.ZodOptional<z.ZodString>;
    }, z.core.$strict>>;
    dtaqWatch: z.ZodOptional<z.ZodObject<{
        library: z.ZodString;
        name: z.ZodString;
        encoding: z.ZodOptional<z.ZodEnum<{
            utf8: "utf8";
            base64: "base64";
            ebcdic: "ebcdic";
        }>>;
        key: z.ZodOptional<z.ZodString>;
        search: z.ZodOptional<z.ZodEnum<{
            EQ: "EQ";
            NE: "NE";
            LT: "LT";
            LE: "LE";
            GT: "GT";
            GE: "GE";
        }>>;
    }, z.core.$strict>>;
    msgWatch: z.ZodOptional<z.ZodObject<{
        library: z.ZodString;
        name: z.ZodString;
        onlyInquiry: z.ZodOptional<z.ZodBoolean>;
        includeExisting: z.ZodOptional<z.ZodBoolean>;
    }, z.core.$strict>>;
    idleTimeout: z.ZodOptional<z.ZodUnion<readonly [z.ZodLiteral<"never">, z.ZodNumber]>>;
}, z.core.$strict>;
export type ServerSession = z.infer<typeof serverSessionSchema>;
/**
 * 個人設定のセッション（connections.json）。
 * **`printer` も `pcCommand` も持たない**——ここが信頼境界の 1 層目。`.strict()` により、
 * 送られてきた時点で parse が失敗する（400）。**optional にして後段で落とす形にしてはならない。**
 */
/** 素のオブジェクト版（理由は `serverSessionObject` の JSDoc） */
export declare const personalSessionObject: z.ZodObject<{
    owner: z.ZodOptional<z.ZodString>;
    id: z.ZodString;
    name: z.ZodString;
    system: z.ZodString;
    sessionType: z.ZodEnum<{
        display: "display";
        printer: "printer";
        dtaqwatch: "dtaqwatch";
        msgwatch: "msgwatch";
    }>;
    terminal: z.ZodOptional<z.ZodEnum<{
        5250: "5250";
        3270: "3270";
        vt: "vt";
    }>>;
    vtEncoding: z.ZodOptional<z.ZodEnum<{
        "utf-8": "utf-8";
        shift_jis: "shift_jis";
        "euc-jp": "euc-jp";
    }>>;
    model3270: z.ZodOptional<z.ZodUnion<readonly [z.ZodLiteral<2>, z.ZodLiteral<5>]>>;
    autoStart: z.ZodOptional<z.ZodBoolean>;
    deviceName: z.ZodOptional<z.ZodString>;
    deviceNameRetry: z.ZodOptional<z.ZodBoolean>;
    keepAlive: z.ZodOptional<z.ZodBoolean>;
    keepAliveOptions: z.ZodOptional<z.ZodObject<{
        initialDelayMs: z.ZodOptional<z.ZodNumber>;
        intervalMs: z.ZodOptional<z.ZodNumber>;
        count: z.ZodOptional<z.ZodNumber>;
    }, z.core.$strict>>;
    connectionHold: z.ZodOptional<z.ZodUnion<readonly [z.ZodLiteral<"never">, z.ZodNumber]>>;
    associatedPrinter: z.ZodOptional<z.ZodString>;
    associatedPrinterSession: z.ZodOptional<z.ZodString>;
    associatedPrinterTimeout: z.ZodOptional<z.ZodNumber>;
    closeAssociatedPrinterWithLastSession: z.ZodOptional<z.ZodBoolean>;
    rescueAction: z.ZodOptional<z.ZodEnum<{
        hold: "hold";
        delete: "delete";
    }>>;
    transformTo: z.ZodOptional<z.ZodString>;
    screenSize: z.ZodOptional<z.ZodEnum<{
        "24x80": "24x80";
        "27x132": "27x132";
    }>>;
    ccsid: z.ZodOptional<z.ZodNumber>;
    katakanaVariant: z.ZodOptional<z.ZodEnum<{
        katakana: "katakana";
        "katakana-ex": "katakana-ex";
    }>>;
    enhanced: z.ZodOptional<z.ZodBoolean>;
    watermark: z.ZodOptional<z.ZodObject<{
        text: z.ZodString;
        enabled: z.ZodOptional<z.ZodBoolean>;
        opacity: z.ZodOptional<z.ZodNumber>;
        size: z.ZodOptional<z.ZodNumber>;
        layout: z.ZodOptional<z.ZodEnum<{
            tile: "tile";
            center: "center";
        }>>;
        angle: z.ZodOptional<z.ZodNumber>;
        color: z.ZodOptional<z.ZodString>;
    }, z.core.$strict>>;
    dtaqWatch: z.ZodOptional<z.ZodObject<{
        library: z.ZodString;
        name: z.ZodString;
        encoding: z.ZodOptional<z.ZodEnum<{
            utf8: "utf8";
            base64: "base64";
            ebcdic: "ebcdic";
        }>>;
        key: z.ZodOptional<z.ZodString>;
        search: z.ZodOptional<z.ZodEnum<{
            EQ: "EQ";
            NE: "NE";
            LT: "LT";
            LE: "LE";
            GT: "GT";
            GE: "GE";
        }>>;
    }, z.core.$strict>>;
    msgWatch: z.ZodOptional<z.ZodObject<{
        library: z.ZodString;
        name: z.ZodString;
        onlyInquiry: z.ZodOptional<z.ZodBoolean>;
        includeExisting: z.ZodOptional<z.ZodBoolean>;
    }, z.core.$strict>>;
    idleTimeout: z.ZodOptional<z.ZodUnion<readonly [z.ZodLiteral<"never">, z.ZodNumber]>>;
}, z.core.$strict>;
export declare const personalSessionSchema: z.ZodObject<{
    owner: z.ZodOptional<z.ZodString>;
    id: z.ZodString;
    name: z.ZodString;
    system: z.ZodString;
    sessionType: z.ZodEnum<{
        display: "display";
        printer: "printer";
        dtaqwatch: "dtaqwatch";
        msgwatch: "msgwatch";
    }>;
    terminal: z.ZodOptional<z.ZodEnum<{
        5250: "5250";
        3270: "3270";
        vt: "vt";
    }>>;
    vtEncoding: z.ZodOptional<z.ZodEnum<{
        "utf-8": "utf-8";
        shift_jis: "shift_jis";
        "euc-jp": "euc-jp";
    }>>;
    model3270: z.ZodOptional<z.ZodUnion<readonly [z.ZodLiteral<2>, z.ZodLiteral<5>]>>;
    autoStart: z.ZodOptional<z.ZodBoolean>;
    deviceName: z.ZodOptional<z.ZodString>;
    deviceNameRetry: z.ZodOptional<z.ZodBoolean>;
    keepAlive: z.ZodOptional<z.ZodBoolean>;
    keepAliveOptions: z.ZodOptional<z.ZodObject<{
        initialDelayMs: z.ZodOptional<z.ZodNumber>;
        intervalMs: z.ZodOptional<z.ZodNumber>;
        count: z.ZodOptional<z.ZodNumber>;
    }, z.core.$strict>>;
    connectionHold: z.ZodOptional<z.ZodUnion<readonly [z.ZodLiteral<"never">, z.ZodNumber]>>;
    associatedPrinter: z.ZodOptional<z.ZodString>;
    associatedPrinterSession: z.ZodOptional<z.ZodString>;
    associatedPrinterTimeout: z.ZodOptional<z.ZodNumber>;
    closeAssociatedPrinterWithLastSession: z.ZodOptional<z.ZodBoolean>;
    rescueAction: z.ZodOptional<z.ZodEnum<{
        hold: "hold";
        delete: "delete";
    }>>;
    transformTo: z.ZodOptional<z.ZodString>;
    screenSize: z.ZodOptional<z.ZodEnum<{
        "24x80": "24x80";
        "27x132": "27x132";
    }>>;
    ccsid: z.ZodOptional<z.ZodNumber>;
    katakanaVariant: z.ZodOptional<z.ZodEnum<{
        katakana: "katakana";
        "katakana-ex": "katakana-ex";
    }>>;
    enhanced: z.ZodOptional<z.ZodBoolean>;
    watermark: z.ZodOptional<z.ZodObject<{
        text: z.ZodString;
        enabled: z.ZodOptional<z.ZodBoolean>;
        opacity: z.ZodOptional<z.ZodNumber>;
        size: z.ZodOptional<z.ZodNumber>;
        layout: z.ZodOptional<z.ZodEnum<{
            tile: "tile";
            center: "center";
        }>>;
        angle: z.ZodOptional<z.ZodNumber>;
        color: z.ZodOptional<z.ZodString>;
    }, z.core.$strict>>;
    dtaqWatch: z.ZodOptional<z.ZodObject<{
        library: z.ZodString;
        name: z.ZodString;
        encoding: z.ZodOptional<z.ZodEnum<{
            utf8: "utf8";
            base64: "base64";
            ebcdic: "ebcdic";
        }>>;
        key: z.ZodOptional<z.ZodString>;
        search: z.ZodOptional<z.ZodEnum<{
            EQ: "EQ";
            NE: "NE";
            LT: "LT";
            LE: "LE";
            GT: "GT";
            GE: "GE";
        }>>;
    }, z.core.$strict>>;
    msgWatch: z.ZodOptional<z.ZodObject<{
        library: z.ZodString;
        name: z.ZodString;
        onlyInquiry: z.ZodOptional<z.ZodBoolean>;
        includeExisting: z.ZodOptional<z.ZodBoolean>;
    }, z.core.$strict>>;
    idleTimeout: z.ZodOptional<z.ZodUnion<readonly [z.ZodLiteral<"never">, z.ZodNumber]>>;
}, z.core.$strict>;
export type PersonalSession = z.infer<typeof personalSessionSchema>;
/**
 * CRUD の入力用スキーマ（`id` はサーバーが採番するので除く）。
 * **整合チェックはここでも掛ける**——ファイル読み込みだけで守ると、
 * API 経由で `dtaqwatch` なのに対象キューが無い設定を作れてしまう。
 */
export declare function sessionInputSchema(source: ConfigSource): z.ZodType<Omit<ServerSession, "id"> | Omit<PersonalSession, "id">>;
/** 保管場所を問わず読める共通部分（解決器が扱う形） */
export type AnySession = ServerSession | PersonalSession;
export declare function sessionPrinter(s: AnySession): PrinterConfig | undefined;
/**
 * 監視の設定を取り出す。**種別が `dtaqwatch` のときだけ**返す——
 * 種別と設定の整合は parse で強制しているが、読み出し側でも種別を見ておく
 * （古いファイルを直接編集された場合に、意図しない監視を始めないため）。
 */
export declare function sessionDtaqWatch(s: AnySession): DtaqWatchSpec | undefined;
/** メッセージ待ち行列の待ち受け設定を取り出す（`sessionDtaqWatch` と同じ理由で種別も見る） */
export declare function sessionMsgWatch(s: AnySession): MsgWatchSpec | undefined;
/**
 * **待ち受けの指定を種類つきで取り出す。** 呼び出し側はこれ 1 つを見ればよい——
 * 種別ごとの分岐がレジストリの外に散らないようにする。
 */
export declare function sessionWatch(s: AnySession): WatchSpec | undefined;
/**
 * 転送設定を取り出す。**種別も見る**（`sessionDtaqWatch` と同じ理由）。
 * 個人設定はスキーマに持たないので、そもそも `"webhook" in s` が偽になる。
 */
export declare function sessionWebhook(s: AnySession): WebhookConfig | undefined;
/** ファイル全体 */
export declare const serverConfigSchema: z.ZodObject<{
    systems: z.ZodArray<z.ZodObject<{
        id: z.ZodString;
        name: z.ZodString;
        host: z.ZodString;
        port: z.ZodOptional<z.ZodNumber>;
        tls: z.ZodOptional<z.ZodBoolean>;
        ccsid: z.ZodOptional<z.ZodNumber>;
        katakanaVariant: z.ZodOptional<z.ZodEnum<{
            katakana: "katakana";
            "katakana-ex": "katakana-ex";
        }>>;
        spoolCcsid: z.ZodOptional<z.ZodNumber>;
        ifsPath: z.ZodOptional<z.ZodString>;
        sqlInitial: z.ZodOptional<z.ZodString>;
        color: z.ZodOptional<z.ZodNumber>;
        owner: z.ZodOptional<z.ZodString>;
        signon: z.ZodOptional<z.ZodObject<{
            user: z.ZodString;
            passwordEnv: z.ZodOptional<z.ZodString>;
            passwordEnc: z.ZodOptional<z.ZodString>;
        }, z.core.$strict>>;
    }, z.core.$strict>>;
    sessions: z.ZodArray<z.ZodObject<{
        printer: z.ZodOptional<z.ZodObject<{
            service: z.ZodOptional<z.ZodBoolean>;
            autoPdfDir: z.ZodOptional<z.ZodString>;
            autoPrint: z.ZodOptional<z.ZodString>;
            pdfFontPath: z.ZodOptional<z.ZodString>;
            pdfFontName: z.ZodOptional<z.ZodString>;
            pageSize: z.ZodOptional<z.ZodString>;
            fontSize: z.ZodOptional<z.ZodNumber>;
        }, z.core.$strip>>;
        pcCommand: z.ZodOptional<z.ZodObject<{
            enabled: z.ZodOptional<z.ZodBoolean>;
            timeoutMs: z.ZodOptional<z.ZodNumber>;
            cwd: z.ZodOptional<z.ZodString>;
            allow: z.ZodOptional<z.ZodArray<z.ZodString>>;
        }, z.core.$strict>>;
        webhook: z.ZodOptional<z.ZodObject<{
            url: z.ZodString;
            secretEnc: z.ZodOptional<z.ZodString>;
            secretEnv: z.ZodOptional<z.ZodString>;
            secretHeader: z.ZodOptional<z.ZodString>;
            timeoutMs: z.ZodOptional<z.ZodNumber>;
            maxAttempts: z.ZodOptional<z.ZodNumber>;
        }, z.core.$strict>>;
        id: z.ZodString;
        name: z.ZodString;
        system: z.ZodString;
        sessionType: z.ZodEnum<{
            display: "display";
            printer: "printer";
            dtaqwatch: "dtaqwatch";
            msgwatch: "msgwatch";
        }>;
        terminal: z.ZodOptional<z.ZodEnum<{
            5250: "5250";
            3270: "3270";
            vt: "vt";
        }>>;
        vtEncoding: z.ZodOptional<z.ZodEnum<{
            "utf-8": "utf-8";
            shift_jis: "shift_jis";
            "euc-jp": "euc-jp";
        }>>;
        model3270: z.ZodOptional<z.ZodUnion<readonly [z.ZodLiteral<2>, z.ZodLiteral<5>]>>;
        autoStart: z.ZodOptional<z.ZodBoolean>;
        deviceName: z.ZodOptional<z.ZodString>;
        deviceNameRetry: z.ZodOptional<z.ZodBoolean>;
        keepAlive: z.ZodOptional<z.ZodBoolean>;
        keepAliveOptions: z.ZodOptional<z.ZodObject<{
            initialDelayMs: z.ZodOptional<z.ZodNumber>;
            intervalMs: z.ZodOptional<z.ZodNumber>;
            count: z.ZodOptional<z.ZodNumber>;
        }, z.core.$strict>>;
        connectionHold: z.ZodOptional<z.ZodUnion<readonly [z.ZodLiteral<"never">, z.ZodNumber]>>;
        associatedPrinter: z.ZodOptional<z.ZodString>;
        associatedPrinterSession: z.ZodOptional<z.ZodString>;
        associatedPrinterTimeout: z.ZodOptional<z.ZodNumber>;
        closeAssociatedPrinterWithLastSession: z.ZodOptional<z.ZodBoolean>;
        rescueAction: z.ZodOptional<z.ZodEnum<{
            hold: "hold";
            delete: "delete";
        }>>;
        transformTo: z.ZodOptional<z.ZodString>;
        screenSize: z.ZodOptional<z.ZodEnum<{
            "24x80": "24x80";
            "27x132": "27x132";
        }>>;
        ccsid: z.ZodOptional<z.ZodNumber>;
        katakanaVariant: z.ZodOptional<z.ZodEnum<{
            katakana: "katakana";
            "katakana-ex": "katakana-ex";
        }>>;
        enhanced: z.ZodOptional<z.ZodBoolean>;
        watermark: z.ZodOptional<z.ZodObject<{
            text: z.ZodString;
            enabled: z.ZodOptional<z.ZodBoolean>;
            opacity: z.ZodOptional<z.ZodNumber>;
            size: z.ZodOptional<z.ZodNumber>;
            layout: z.ZodOptional<z.ZodEnum<{
                tile: "tile";
                center: "center";
            }>>;
            angle: z.ZodOptional<z.ZodNumber>;
            color: z.ZodOptional<z.ZodString>;
        }, z.core.$strict>>;
        dtaqWatch: z.ZodOptional<z.ZodObject<{
            library: z.ZodString;
            name: z.ZodString;
            encoding: z.ZodOptional<z.ZodEnum<{
                utf8: "utf8";
                base64: "base64";
                ebcdic: "ebcdic";
            }>>;
            key: z.ZodOptional<z.ZodString>;
            search: z.ZodOptional<z.ZodEnum<{
                EQ: "EQ";
                NE: "NE";
                LT: "LT";
                LE: "LE";
                GT: "GT";
                GE: "GE";
            }>>;
        }, z.core.$strict>>;
        msgWatch: z.ZodOptional<z.ZodObject<{
            library: z.ZodString;
            name: z.ZodString;
            onlyInquiry: z.ZodOptional<z.ZodBoolean>;
            includeExisting: z.ZodOptional<z.ZodBoolean>;
        }, z.core.$strict>>;
        idleTimeout: z.ZodOptional<z.ZodUnion<readonly [z.ZodLiteral<"never">, z.ZodNumber]>>;
    }, z.core.$strict>>;
}, z.core.$strict>;
export type ServerConfig = z.infer<typeof serverConfigSchema>;
export declare const personalConfigSchema: z.ZodObject<{
    systems: z.ZodArray<z.ZodObject<{
        id: z.ZodString;
        name: z.ZodString;
        host: z.ZodString;
        port: z.ZodOptional<z.ZodNumber>;
        tls: z.ZodOptional<z.ZodBoolean>;
        ccsid: z.ZodOptional<z.ZodNumber>;
        katakanaVariant: z.ZodOptional<z.ZodEnum<{
            katakana: "katakana";
            "katakana-ex": "katakana-ex";
        }>>;
        spoolCcsid: z.ZodOptional<z.ZodNumber>;
        ifsPath: z.ZodOptional<z.ZodString>;
        sqlInitial: z.ZodOptional<z.ZodString>;
        color: z.ZodOptional<z.ZodNumber>;
        owner: z.ZodOptional<z.ZodString>;
        signon: z.ZodOptional<z.ZodObject<{
            user: z.ZodString;
            passwordEnv: z.ZodOptional<z.ZodString>;
            passwordEnc: z.ZodOptional<z.ZodString>;
        }, z.core.$strict>>;
    }, z.core.$strict>>;
    sessions: z.ZodArray<z.ZodObject<{
        owner: z.ZodOptional<z.ZodString>;
        id: z.ZodString;
        name: z.ZodString;
        system: z.ZodString;
        sessionType: z.ZodEnum<{
            display: "display";
            printer: "printer";
            dtaqwatch: "dtaqwatch";
            msgwatch: "msgwatch";
        }>;
        terminal: z.ZodOptional<z.ZodEnum<{
            5250: "5250";
            3270: "3270";
            vt: "vt";
        }>>;
        vtEncoding: z.ZodOptional<z.ZodEnum<{
            "utf-8": "utf-8";
            shift_jis: "shift_jis";
            "euc-jp": "euc-jp";
        }>>;
        model3270: z.ZodOptional<z.ZodUnion<readonly [z.ZodLiteral<2>, z.ZodLiteral<5>]>>;
        autoStart: z.ZodOptional<z.ZodBoolean>;
        deviceName: z.ZodOptional<z.ZodString>;
        deviceNameRetry: z.ZodOptional<z.ZodBoolean>;
        keepAlive: z.ZodOptional<z.ZodBoolean>;
        keepAliveOptions: z.ZodOptional<z.ZodObject<{
            initialDelayMs: z.ZodOptional<z.ZodNumber>;
            intervalMs: z.ZodOptional<z.ZodNumber>;
            count: z.ZodOptional<z.ZodNumber>;
        }, z.core.$strict>>;
        connectionHold: z.ZodOptional<z.ZodUnion<readonly [z.ZodLiteral<"never">, z.ZodNumber]>>;
        associatedPrinter: z.ZodOptional<z.ZodString>;
        associatedPrinterSession: z.ZodOptional<z.ZodString>;
        associatedPrinterTimeout: z.ZodOptional<z.ZodNumber>;
        closeAssociatedPrinterWithLastSession: z.ZodOptional<z.ZodBoolean>;
        rescueAction: z.ZodOptional<z.ZodEnum<{
            hold: "hold";
            delete: "delete";
        }>>;
        transformTo: z.ZodOptional<z.ZodString>;
        screenSize: z.ZodOptional<z.ZodEnum<{
            "24x80": "24x80";
            "27x132": "27x132";
        }>>;
        ccsid: z.ZodOptional<z.ZodNumber>;
        katakanaVariant: z.ZodOptional<z.ZodEnum<{
            katakana: "katakana";
            "katakana-ex": "katakana-ex";
        }>>;
        enhanced: z.ZodOptional<z.ZodBoolean>;
        watermark: z.ZodOptional<z.ZodObject<{
            text: z.ZodString;
            enabled: z.ZodOptional<z.ZodBoolean>;
            opacity: z.ZodOptional<z.ZodNumber>;
            size: z.ZodOptional<z.ZodNumber>;
            layout: z.ZodOptional<z.ZodEnum<{
                tile: "tile";
                center: "center";
            }>>;
            angle: z.ZodOptional<z.ZodNumber>;
            color: z.ZodOptional<z.ZodString>;
        }, z.core.$strict>>;
        dtaqWatch: z.ZodOptional<z.ZodObject<{
            library: z.ZodString;
            name: z.ZodString;
            encoding: z.ZodOptional<z.ZodEnum<{
                utf8: "utf8";
                base64: "base64";
                ebcdic: "ebcdic";
            }>>;
            key: z.ZodOptional<z.ZodString>;
            search: z.ZodOptional<z.ZodEnum<{
                EQ: "EQ";
                NE: "NE";
                LT: "LT";
                LE: "LE";
                GT: "GT";
                GE: "GE";
            }>>;
        }, z.core.$strict>>;
        msgWatch: z.ZodOptional<z.ZodObject<{
            library: z.ZodString;
            name: z.ZodString;
            onlyInquiry: z.ZodOptional<z.ZodBoolean>;
            includeExisting: z.ZodOptional<z.ZodBoolean>;
        }, z.core.$strict>>;
        idleTimeout: z.ZodOptional<z.ZodUnion<readonly [z.ZodLiteral<"never">, z.ZodNumber]>>;
    }, z.core.$strict>>;
}, z.core.$strict>;
export type PersonalConfig = z.infer<typeof personalConfigSchema>;
/** 参照トークンの接頭辞。接頭辞なしは受け付けない（曖昧な解決をしない） */
export declare const REF_PREFIX: {
    readonly server: "srv:";
    readonly personal: "own:";
};
export type ConfigSource = "server" | "personal";
export interface ParsedRef {
    source: ConfigSource;
    id: string;
}
/** `srv:<name>` / `own:<id>` を分解する。接頭辞が無い・未知なら undefined */
export declare function parseRef(ref: string): ParsedRef | undefined;
export declare function makeRef(source: ConfigSource, id: string): string;
/** API 露出用のシステム（**資格情報を返さない**。有無だけ真偽値で示す） */
export interface PublicSystem {
    ref: string;
    name: string;
    host: string;
    /** IFS・SQL の初期表示。SQL は入力欄に置くだけで自動実行しない */
    ifsPath?: string;
    sqlInitial?: string;
    port?: number;
    tls?: boolean;
    ccsid?: number;
    /** 930（Katakana 系）だけが持つキーボード配列の選択（`20260922-katakana-selector-merge`）。`ccsid` が 930 でなければ無視する（5026 は対象外） */
    katakanaVariant?: "katakana" | "katakana-ex";
    /** スプール（SCS）用 CCSID。5250 画面用の `ccsid` とは別（spec 方針2） */
    spoolCcsid?: number;
    /** システムカラー（パレット番号 1〜8）。未設定は画面側が ref から自動で割り当てる */
    color?: number;
    owner?: string;
    /** 資格情報が設定されているか */
    autoSignon: boolean;
    /**
     * 自動サインオンのユーザー名。**編集フォームのプレフィル用にだけ返す**（`includeSignon`）。
     * 機械向けの一覧（MCP）には出さない。パスワードは形式を問わず決して返さない。
     */
    signonUser?: string;
}
/** API 露出用のセッション設定（**printer 出力を返さない**） */
/**
 * サービス定義の**名札だけ**（`20260801-services-pane`）。
 *
 * ## なぜ `PublicSession` と別に要るのか
 *
 * サーバー設定は**読むのも admin だけ**（`assertProfileAccess`）。だが
 * 「いまサーバーで何が動いているか」は一般利用者にも見せたい——帳票が来ない理由が
 * 「止まっているから」なら、それが分からないと問い合わせるしかない（利用者の判断）。
 *
 * そこで `listSessions` の規則は**一切緩めず**、この狭い形だけを別の口で返す。
 * **ホストもパスも装置名も入っていない**——名前・種別・意図のフラグだけ。
 */
export interface ServiceDef {
    ref: string;
    name: string;
    sessionType: SessionType;
    /** `printer` のみ。サービスとして常駐する意図か */
    service?: boolean;
    /** 開いた直後／サーバー起動直後に待ち受けを始めるか（未設定＝始める） */
    autoStart?: boolean;
    /** `printer` のみ。自動出力の設定を**持つか**（中身は出さない） */
    hasOutput?: boolean;
    /** 個人設定のみ。所有者 */
    owner?: string;
}
/** API 露出用の転送設定。**秘密の値を持たない** */
export interface PublicWebhook {
    url: string;
    secretEnv?: string;
    secretHeader?: string;
    timeoutMs?: number;
    maxAttempts?: number;
    /** 秘密が設定されているか（値は返さない） */
    hasSecret: boolean;
}
export interface PublicSession {
    ref: string;
    name: string;
    system: string;
    sessionType: SessionType;
    /** 端末の種類（既定 5250）。`display` にだけ意味がある */
    terminal?: "5250" | "3270" | "vt";
    /** VT の文字符号化（既定 utf-8）。`terminal: "vt"` にだけ意味がある */
    vtEncoding?: "utf-8" | "shift_jis" | "euc-jp";
    /** 3270 のモデル（既定 2）。2 と 5 のみ */
    model3270?: 2 | 5;
    deviceName?: string;
    deviceNameRetry?: boolean;
    keepAlive?: boolean;
    connectionHold?: number | "never";
    keepAliveOptions?: TcpKeepAliveOptions;
    /** 5250 の display のみ。関連付けプリンターの装置名（IBMASSOCPRT。信頼設定ではない） */
    associatedPrinter?: string;
    /** 5250 の display のみ。関連付けるプリンターセッションの設定（同じファイルのプリンターの**参照**。`srv:` / `own:`） */
    associatedPrinterSession?: string;
    /** 関連付けるプリンターの装置名を待つ秒数（0＝待ち続ける） */
    associatedPrinterTimeout?: number;
    /** 最後の表示と一緒にプリンターも閉じる */
    closeAssociatedPrinterWithLastSession?: boolean;
    /** printer のみ。書き出しできないスプールを取得したあとの扱い（既定 hold） */
    rescueAction?: "hold" | "delete";
    /** printer のみ。ホスト変換の機種（HPT）。指定時は表示・PDF が使えない代わりに本来の印刷になる */
    transformTo?: string;
    screenSize?: "24x80" | "27x132";
    ccsid?: number;
    /** 930（Katakana 系）だけが持つキーボード配列の選択（`20260922-katakana-selector-merge`）。`ccsid` が 930 でなければ無視する（5026 は対象外） */
    katakanaVariant?: "katakana" | "katakana-ex";
    enhanced?: boolean;
    /** display のみ。画面に重ねる透かし（描くのはブラウザ。信頼設定ではない） */
    watermark?: Watermark;
    /** 操作・生存の合図が途絶えてから切るまでの時間。`"never"`＝切らない / 数値＝分。未設定はサーバー既定に従う */
    idleTimeout?: IdleTimeout;
    /** `dtaqwatch` のみ。常駐監視するデータ待ち行列（信頼設定ではないので値ごと返す） */
    dtaqWatch?: DtaqWatchSpec;
    /** `msgwatch` のみ。常駐で待ち受けるメッセージ待ち行列（同上） */
    msgWatch?: MsgWatchSpec;
    /**
     * PC コマンド（STRPCCMD）の実行設定。**編集できる相手にだけ返す**（`includeTrusted`）。
     *
     * 秘密ではないので値ごと返す。返さないと編集フォームが空から始まり、
     * 保存のたびに許可パターンが黙って消える——**設定の消失が安全側に倒れない**
     * （`enabled` だけ残って `allow` が消えると、むしろ緩くなる）。
     */
    pcCommand?: PcCommandSettings;
    /**
     * 開いた直後／サーバー起動直後に待ち受けを開始するか（未設定＝する）。
     * **信頼設定ではない**ので誰にでも返す（`dtaqWatch` と同じ理屈）
     */
    autoStart?: boolean;
    /**
     * `printer` のみ。**サービスとして常駐するか**。
     *
     * **フラグだけを返す**——`autoPdfDir` のパスや `autoPrint` のプリンター名は
     * 信頼設定なので出さない。「サービスか」は定義の一覧に必ず要る情報で、
     * それ自体はパスでもコマンドでも秘密でもない
     */
    service?: boolean;
    /** `printer` のみ。**自動出力の設定を持つか**（中身は出さない） */
    hasOutput?: boolean;
    /**
     * `printer` のみ。出力設定の**中身**。**編集できる相手にだけ返す**（`includeTrusted`）。
     *
     * `pcCommand` と同じ理屈——更新はオブジェクトごと置き換えなので、
     * **返さないと編集フォームが空から始まり、保存のたびに `autoPdfDir` が消える**。
     * 名前を直して保存しただけで PDF 保存先が失われる、という壊れ方をしていた。
     *
     * 受け取れるのは `canEditServer`（認証オフ or admin かつ永続化可）＝
     * **その値を書ける相手と同じ集合**なので、信頼境界は動かない。
     * 誰にでも返るのは従来どおり `service` と `hasOutput` のフラグだけ。
     */
    printer?: PrinterConfig;
    /**
     * `dtaqwatch` のみ。転送設定。**編集できる相手にだけ返す**（`includeTrusted`）。
     *
     * **秘密の値は決して返さない**——`hasSecret` で有無だけ示し、
     * 空で送れば既存を保つ（`system.password` と同じ約束）。
     */
    webhook?: PublicWebhook;
    owner?: string;
}
//# sourceMappingURL=config-types.d.ts.map