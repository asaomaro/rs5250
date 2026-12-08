/**
 * 書き出しプログラムが処理できないスプールを、プリンターセッションの代わりに拾い上げる。
 *
 * **なぜ要るか。** プリンターセッションは仮想プリンター装置に書き出しプログラムを回して
 * SCS を受け取る（push 型）。ところが装置に能力が無いスプールは書き出せず、ホストは
 * CPA3303（属性が装置でサポートされていない）を出して待ち状態になる。日本語機では
 * IGC（DBCS）付きの帳票がこれに当たり、**帳票が 1 枚も届かないまま後続も止まる**。
 *
 * 一方、スプール機能が使うネットワーク印刷サーバー経由の取得（pull 型）は書き出しプログラムを
 * 通さないので、同じスプールを問題なく読める（日本語実機で確認）。どちらも最後は同じ
 * `LogicalPage[]` になるので、**pull で読んで push と同じ帳票として配れば利用者から見た体験は変わらない**。
 *
 * 拾ったあとはメッセージに「H」（保留して次へ）を応答する。応答しないと書き出しプログラムは
 * 待ち続け、後続の帳票も止まったままになる。
 *
 * 保留したスプールはホスト側に残り続けるので、運用によっては溜まる。取得後に削除するかは
 * `action` で選べるが、**既定は保留**——削除は取り消せないので、利用者が明示的に選んだ
 * ときだけ行う。
 */
import type { SpoolEntry } from "@ts5250/hostserver";
import type { ConnectOptions } from "@ts5250/tn5250";
import { readSpoolPages } from "./host-spools.js";
/** 拾い上げた 1 件 */
export interface RescuedSpool {
    entry: SpoolEntry;
    pages: Awaited<ReturnType<typeof readSpoolPages>>;
    /** ホストが出していたメッセージ ID（CPA3303 等）。何を回避したかを記録に残す */
    messageId: string;
}
/**
 * 書き出しプログラムが処理できず待ちになっているスプールを拾う。
 *
 * @param outputQueue 監視する出力待ち行列（＝プリンターセッションの装置名）
 */
/**
 * 取得後にホスト側のスプールをどうするか。
 * - `hold`（既定）… 保留にして残す。あとから手で扱える
 * - `delete` … 削除する。**取り消せない**ので明示的に選んだときだけ
 */
export type RescueAction = "hold" | "delete";
export declare function rescueStuckSpools(opts: ConnectOptions, outputQueue: string, o?: {
    max?: number;
    ccsid?: number;
    action?: RescueAction;
}): Promise<RescuedSpool[]>;
//# sourceMappingURL=spool-rescue.d.ts.map