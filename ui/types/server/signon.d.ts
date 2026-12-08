import { Session5250, type SendAidResult } from "@ts5250/tn5250";
export interface FieldSignonOptions {
    /** ユーザー欄の明示指定（省略時は最初の非 hidden 入力フィールド） */
    userField?: {
        row: number;
        col: number;
    };
    /** パスワード欄の明示指定（省略時は最初の hidden 入力フィールド） */
    passField?: {
        row: number;
        col: number;
    };
    timeoutMs?: number;
}
/**
 * 画面フィールド検出ベースのサインオン（decisions.md D3 のフォールバック経路）。
 * 接続済みセッションの現在画面で、最初の非 hidden 入力欄=ユーザー、最初の hidden 入力欄=パスワードとして
 * 入力し Enter を送る。認証情報は引数で受け取りサーバー内に留める（D13: MCP 境界を越えさせない）。
 *
 * 注意: PUB400（IBM i 7.5）はこの方式を受け付けない。auto-signon（open_session {profile}）を推奨（D3）。
 */
export declare function fieldSignon(session: Session5250, user: string, password: string, opts?: FieldSignonOptions): Promise<SendAidResult>;
//# sourceMappingURL=signon.d.ts.map