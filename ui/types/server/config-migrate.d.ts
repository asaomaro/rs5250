/**
 * 旧形式（フラットな接続設定）→ 新形式（システム / セッション設定）への分解。
 *
 * **純関数**（ファイル I/O を持たない）。移行規則は実データという動かない基準があるので、
 * ここを単体テストで固定してから後段を積む。
 *
 * 束ね規則（spec B2）:
 *   1. 資格情報を持つ設定を `(host, port, tls, user)` で束ねてシステムを作る
 *   2. 資格情報を持たない設定は、同じ `(host, port, tls)` のシステムが**ちょうど 1 つ**ならそこに属させる
 *   3. 0 個または 2 個以上なら、資格情報なしのシステムを別に作る（**誤って他人の資格情報に結び付けない**）
 *
 * 規則 3 が保守側に倒れているのは、同一 host に別ユーザーの設定がある環境で、
 * 意図しない権限で接続してしまうのを避けるため。
 */
import type { PersonalConfig, PrinterConfig, ServerConfig } from "./config-types.js";
/** 旧 profiles.json のレコード（読み取り専用。スキーマは旧実装に合わせる） */
export interface LegacyProfile {
    name: string;
    host: string;
    port?: number;
    tls?: boolean;
    ccsid?: number;
    screenSize?: "24x80" | "27x132";
    deviceName?: string;
    enhanced?: boolean;
    sessionType?: "display" | "printer";
    signon?: {
        user: string;
        passwordEnv?: string;
        passwordEnc?: string;
    };
    printer?: PrinterConfig;
}
/** 旧 connections.json のレコード */
export interface LegacyConnection {
    id: string;
    owner?: string;
    name: string;
    host: string;
    port?: number;
    ccsid?: number;
    screenSize?: "24x80" | "27x132";
    deviceName?: string;
    tls?: boolean;
    sessionType: "display" | "printer";
    autoSignon?: boolean;
    signonUser?: string;
    secretEnc?: string;
    /** 呼び出し元が存在しないデッドフィールド。移行で落とす */
    lastConnectedAt?: number;
}
export type Warn = (msg: string) => void;
/** 旧プロファイルの実効種別（明示 sessionType 優先、無ければ printer ブロック有無から導出） */
export declare function legacyEffectiveType(p: {
    sessionType?: "display" | "printer" | undefined;
    printer?: unknown;
}): "display" | "printer";
/** サーバー設定（profiles.json）の移行 */
export declare function migrateProfiles(profiles: LegacyProfile[], warn?: Warn): ServerConfig;
/** 個人設定（connections.json）の移行 */
export declare function migrateConnections(connections: LegacyConnection[], warn?: Warn): PersonalConfig;
/** 読み込んだ JSON が旧形式か（トップレベルのキーで判定する） */
export declare function isLegacyProfiles(raw: unknown): raw is {
    profiles: LegacyProfile[];
};
export declare function isLegacyConnections(raw: unknown): raw is {
    connections: LegacyConnection[];
};
//# sourceMappingURL=config-migrate.d.ts.map