/**
 * ホストサーバーの戻りコードの分類。
 *
 * 「認証に失敗した」だけでは切り分けができないので、原因を区別できる形にする。
 * 上位 16 ビットがカテゴリを表すレンジもあるため、個別コード → レンジの順で判定する。
 *
 * 参照: JTOpen(jtopenlite) の HostServerConnection.getReturnCodeMessage に対応する
 *       （コードの移植ではなく、戻りコードの意味に基づく実装）。
 */
/** 成功 */
export declare const RC_OK = 0;
/**
 * 原因の分類。呼び出し側が文言ではなくこの値で分岐できるようにする。
 *
 * - `retryable`: 資格情報を直せば通る見込み
 * - `blocked`: プロファイル側の状態が原因で、資格情報を直しても通らない
 */
export type SignonFailureKind = "user-unknown" | "user-revoked" | "password-incorrect" | "password-last-attempt" | "password-expired" | "password-none" | "request-error" | "security-error" | "token-error" | "unknown";
export interface SignonFailure {
    rc: number;
    kind: SignonFailureKind;
    message: string;
    /** 資格情報を直せば通る見込みがあるか */
    retryable: boolean;
}
/**
 * 戻りコードを分類する。成功（0）の場合は undefined を返す。
 * 個別コードを優先し、該当がなければ上位 16 ビットのレンジで判定する。
 */
export declare function classifySignonReturnCode(rc: number): SignonFailure | undefined;
/** 表示・ログ用の要約（戻りコードを 16 進で併記する） */
export declare function describeSignonFailure(f: SignonFailure): string;
//# sourceMappingURL=return-codes.d.ts.map