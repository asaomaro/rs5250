/**
 * signon ホストサーバー（QZSOSIGN）への接続と認証。
 *
 * 手順は 2 往復。
 *   1. 交換属性 (0x7003) — サーバー版数・パスワードレベル・サーバー seed を得る
 *   2. signon 情報 (0x7004) — パスワード置換値を送って認証する
 *
 * 認証部分（パスワード置換値・資格情報のバイト化）は signon 固有ではなく、database 等
 * 他のホストサーバーでもそのまま使える。将来の再利用のため password.ts / credentials.ts に
 * 分けてある（それらのサーバーは 0x7001/0x7002 という別の枠を使うだけ）。
 *
 * 参照: JTOpen(jtopenlite) の SignonConnection に対応する
 *       （コードの移植ではなく、シーケンスに基づく実装）。
 */
import { type HostTlsOptions } from "./transport/host-connection.js";
import { As400Error } from "@ts5250/base";
import { type SignonFailure, type SignonFailureKind } from "./return-codes.js";
export type HostServerTlsOptions = HostTlsOptions;
export interface SignonOptions {
    host: string;
    user: string;
    password: string;
    /** 明示ポート。未指定なら resolvePort か既定ポート */
    port?: number;
    /** TLS。既定 false。true で証明書検証あり */
    tls?: boolean | HostServerTlsOptions;
    /** true でポートマッパー(449)に問い合わせる。既定 false */
    resolvePort?: boolean;
    timeoutMs?: number;
}
/** 交換属性応答から得られるサーバー情報 */
export interface HostServerInfo {
    /** VRM 表記。例 "V7R5M0" */
    version: string;
    rawVersion: number;
    datastreamLevel: number;
    /** QPWDLVL 相当。2 以上で SHA 経路 */
    passwordLevel: number;
    /** 例 "657007/QUSER/QZSOSIGN" */
    jobName?: string;
}
/**
 * 認証失敗。原因を**型として**公開し、呼び出し側が文言ではなく値で分岐できるようにする。
 */
export declare class SignonError extends As400Error {
    readonly failure: SignonFailure;
    constructor(failure: SignonFailure);
    /** IBM i が返した戻りコード（例 0x0003000b） */
    get rc(): number;
    /** 原因の分類 */
    get kind(): SignonFailureKind;
    /** 資格情報を直せば通る見込みがあるか */
    get retryable(): boolean;
}
export interface SignonResult {
    info: HostServerInfo;
    /** 応答 CP 0x1114。PUB400 では 273 */
    serverCcsid?: number;
}
/**
 * signon サーバーへ接続して認証する。**成功した場合のみ解決する**。
 *
 * 接続はこの関数の中で完結して閉じる（認証が通ることの確認が目的で、
 * セッションを保持しない）。
 */
export declare function signon(opts: SignonOptions): Promise<SignonResult>;
/**
 * **認証せずにサーバーの情報（パスワード・レベル ほか）だけを聞く**（ACS `SignonServer.connect` → `getPasswordLevel` に当たる）。
 * telnet の自動サインオンの代替パスワードの計算に QPWDLVL が要る（`bypass-signon.ts`）。交換属性だけで閉じるので、
 * 誤ったパスワードでもサインオンの失敗回数を使わない。
 */
export declare function querySignonInfo(opts: Omit<SignonOptions, "user" | "password">): Promise<HostServerInfo>;
/** ジョブ名は先頭 4 バイトが CCSID(常に 0)、以降が EBCDIC（資格情報と同じ CCSID 37） */
//# sourceMappingURL=signon.d.ts.map