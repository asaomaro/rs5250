/**
 * 監査ログ（spec D14）。全 MCP/WS 操作を stderr に構造化記録する。
 * **フィールド値は記録しない**（座標・種別・結果のみ）。認証情報が証跡に漏れないようにする。
 */
export interface AuditEvent {
    op: string;
    sessionId?: string;
    /** 操作対象フィールドの座標（値は含めない） */
    fields?: {
        row: number;
        col: number;
    }[];
    key?: string;
    result: "ok" | "error";
    code?: string;
    durationMs?: number;
}
type AuditSink = (event: AuditEvent) => void;
/** 監査 sink を差し替える（テスト用。既定は pino/stderr） */
export declare function setAuditSink(fn: AuditSink): void;
export declare function audit(event: AuditEvent): void;
/** 直近の監査イベントを保持するリングバッファ（管理者画面のログ取得用） */
export declare class AuditBuffer {
    private readonly capacity;
    private readonly now;
    private readonly events;
    constructor(capacity?: number, now?: () => number);
    push(event: AuditEvent): void;
    /** 新しい順に最大 n 件 */
    recent(n?: number): (AuditEvent & {
        ts: number;
    })[];
}
/**
 * 監査バッファを既存 sink に連結する（stderr ログは継続しつつバッファにも積む）。
 * 管理者画面のログ取得を有効化する。
 */
export declare function installAuditBuffer(buffer: AuditBuffer): void;
/**
 * 操作を計測してラップする（now 注入でテスト可能）。
 * fn が例外を投げた場合に加え、**MCP エラー応答（`isError: true`）を返した場合も result:"error"** を記録する
 * （ツールは例外を投げず isError 応答を返すため。監査証跡の正確性 = spec D14）。
 */
export declare function withAudit<T>(base: Omit<AuditEvent, "result" | "durationMs" | "code">, fn: () => Promise<T>, now?: () => number): Promise<T>;
export {};
//# sourceMappingURL=audit.d.ts.map