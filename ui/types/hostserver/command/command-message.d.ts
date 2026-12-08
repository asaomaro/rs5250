/** 重大度の分類。文言ではなく値で分岐できるようにする */
export type MessageKind = "info" | "warning" | "error" | "severe";
/** IBM i が返したメッセージ */
export interface HostMessage {
    /** 例 "CPF2110" */
    id: string;
    text: string;
    severity: number;
    kind: MessageKind;
    file?: string;
    library?: string;
    help?: string;
}
/**
 * 重大度を分類する。実機では 0（情報）/ 30（エラー）/ 40（重大）を観測した。
 *
 * **成功したコマンドでも重大度 0 のメッセージが返る**（例 CPC2101 "Library list changed."）。
 * メッセージの有無で成否を判断しないこと。
 */
export declare function classifySeverity(severity: number): MessageKind;
/**
 * 応答フレームからメッセージ列を取り出す。
 *
 * 未知のコードポイントは**読み飛ばす**（解析全体を落とさない）。
 */
export declare function parseMessages(frame: Uint8Array): HostMessage[];
/** 表示・ログ用の要約 */
export declare function describeMessage(m: HostMessage): string;
//# sourceMappingURL=command-message.d.ts.map