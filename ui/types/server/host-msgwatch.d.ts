import { type CommandConnection } from "@ts5250/hostserver";
import type { ConnectOptions } from "@ts5250/tn5250";
import type { MsgWatchSpec } from "./config-types.js";
import type { WatchSource } from "./watch-source.js";
/**
 * メッセージ待ち行列版の `WatchSource`。
 *
 * **カーソル（最後に見たキー）はここに持つ**——接続の張り直しをまたいで生き残らせるため。
 *
 * 張り直しのたびに末尾から取り直すと、**切れている間に届いたぶんが消える**（通知の取りこぼし）。
 * 持ち越せば、切れている間のぶんがまとめて流れる——**取りこぼしより二重の方がまし**だが、
 * カーソルは単調なので実際には二重にもならない。
 */
export declare function msgqSource(opts: {
    spec: MsgWatchSpec;
    connect: ConnectOptions;
    open: (opts: ConnectOptions) => Promise<CommandConnection>;
}): WatchSource;
//# sourceMappingURL=host-msgwatch.d.ts.map