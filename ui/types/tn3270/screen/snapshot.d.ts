import type { Screen3270 } from "./buffer.js";
import type { ScreenSnapshot } from "./types.js";
/**
 * バッファから表示用のスナップショットを導出する。
 *
 * **フィールドは保持していない**（design D8）——ここで属性桁を走査して組み立てる。
 * DBCS も**生バイトから導出**する: `SO` を見たら `SI` まで 2 バイトずつ 1 文字に畳む
 * （research F5 の実測どおり、DBCS 1 文字はバッファ 2 桁・SO/SI は各 1 桁）。
 *
 * `@ts5250/ebcdic` は**狭い入口（`/codec`）から取る**。バレル経由だと変換表 18,900 行が
 * 丸ごと付いてくる（AGENTS.md）。
 */
export interface SnapshotOptions {
    /** 画面文字の CCSID。既定 37。930 / 939 で DBCS */
    ccsid?: number;
}
export declare function snapshot(screen: Screen3270, opts?: SnapshotOptions): ScreenSnapshot;
//# sourceMappingURL=snapshot.d.ts.map