import type { TcpKeepAliveOptions } from "@ts5250/base";
import { type ConnectOptions } from "@ts5250/tn5250";
import type { AuthUser } from "./auth.js";
import type { PcCommandConfig } from "./pc-command.js";
import type { PrinterOutputConfig } from "./printer-output.js";
import { type AnySession, type ConfigSource, type PublicSession, type WebhookConfig, type ServiceDef, type PublicSystem, type System } from "./config-types.js";
import type { ConfigStore, PersonalConfigStore, ServerConfigStore } from "./config-store.js";
export interface TargetRef {
    /** システム参照（`srv:<name>` / `own:<id>`） */
    system?: string | undefined;
    /** セッション設定参照。指定すると親システムまで一意に決まる */
    session?: string | undefined;
}
export interface ResolvedTarget {
    /** deviceNameRetry はサーバー側（SessionManager）で解釈するので ConnectOptions に足して運ぶ */
    connect: ConnectOptions & {
        deviceNameRetry?: boolean;
        keepAlive?: boolean;
        keepAliveOptions?: TcpKeepAliveOptions;
        rescueAction?: "hold" | "delete";
        transformTo?: string;
        /** アイドルタイムアウト（**ms** or `"never"`）。設定の「分」はここで変換済み */
        idleTimeoutMs?: number | "never";
        connectionHoldMs?: number | "never";
    };
    /** **サーバー設定由来のセッションのときのみ**（信頼設定） */
    printerOutput?: PrinterOutputConfig;
    /**
     * **サービスとして常駐する**（WS が切れても待ち受けを止めない）。
     * 出力設定と同じ 5 層目——サーバー設定由来のときだけ true になりうる
     */
    service?: boolean;
    /**
     * 開いた直後に待ち受けを開始するか（**未設定は true**）。
     * 信頼設定ではないので、個人設定でも持てる
     */
    autoStart: boolean;
    /**
     * PC コマンド（STRPCCMD）の実行設定。**サーバー設定由来のセッションのときのみ**（信頼設定）。
     * 個人設定はスキーマに持たないので、ここに来ることはそもそも無い（1 層目）
     */
    pcCommand?: PcCommandConfig;
    /**
     * 待ち行列サービスの転送先。**サーバー設定由来のときのみ**（同じ 5 層目）。
     * `secret` は**復号済み**——ここが唯一の解く場所（`resolvePassword` と同じ扱い）
     */
    webhook?: {
        config: WebhookConfig;
        secret?: string;
    };
    /**
     * **関連付けるプリンターセッション**（表示の 5250 で `associatedPrinterSession` を指したとき。`20260921-associated-printer-session`）。
     * `ref` はプリンターの設定の参照（`srv:` / `own:`。表示と同じファイルの中）、`timeoutMs` は装置名を待つ時間（**無ければ待ち続ける**。
     * 設定の秒を ACS と同じ丸め——1〜4 は 5 秒、600 秒超は 600 秒——でここで ms にする）、`closeWithLast` は最後の表示と一緒にプリンターも閉じるか
     */
    associatedPrinterSession?: {
        ref: string;
        timeoutMs?: number;
        closeWithLast: boolean;
    };
    source: ConfigSource;
    system: System;
    session?: AnySession;
}
export type Warn = (msg: string) => void;
export declare class ConfigResolver {
    private readonly server;
    private readonly personal;
    constructor(server: ServerConfigStore | undefined, personal: PersonalConfigStore | undefined);
    private storeFor;
    /**
     * 参照を接続オプションに解決する。
     *
     * - `session` のみ … 基本形。親システムから資格情報を得る
     * - `system` のみ … 装置名なしで接続（`deviceName` は core で optional。ホスト採番になる）
     * - 両方 … **食い違いはエラー**。従来の「黙って片方が勝つ」は混線の再生産なので採らない
     */
    resolve(ref: TargetRef, user: AuthUser | undefined, warn: Warn): ResolvedTarget;
    private buildConnect;
    /**
     * 資格情報を解決する。復号失敗は**エラーにせず** `warn` して自動サインオンなしで続行する
     * （鍵ローテーション時に全接続が落ちるのを避けるため）。`passwordEnv` の設定漏れだけは明示エラー。
     */
    private resolvePassword;
    /**
     * 全保管場所を横断したシステム一覧（見える範囲のみ）。
     *
     * @param opts.serverSignon サーバー設定のユーザー名をプレフィル用に含めるか（編集者のみ true にする）。
     *   個人設定は所有者にしか見えないため常に含める（旧 `PublicConnection` と同じ扱い）。
     *   **既定は false**——MCP など機械向けの一覧に内部の値を渡さないため。
     */
    listSystems(user: AuthUser | undefined, opts?: {
        serverSignon?: boolean;
    }): PublicSystem[];
    /** 全保管場所を横断したセッション設定一覧（見える範囲のみ） */
    listSessions(user: AuthUser | undefined, opts?: {
        includeTrusted?: boolean;
    }): PublicSession[];
    /**
     * サービス定義の**名札だけ**（`20260801-services-pane`）。
     *
     * **サーバー設定のぶんは admin でなくても返る。** `listSessions` の認可規則は
     * 緩めていない——返す形（`ServiceDef`）にホストもパスも装置名も入っていないため、
     * 「いま何が動いているか」だけが見える。
     */
    listServiceDefs(user: AuthUser | undefined): ServiceDef[];
    storeOf(source: ConfigSource): ConfigStore;
}
//# sourceMappingURL=config-resolver.d.ts.map