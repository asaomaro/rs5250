#!/usr/bin/env node
interface Args {
    mode: "stdio" | "http";
    port: number;
    /** 待ち受けアドレス（未指定なら認証オフ=127.0.0.1 / 認証オン=0.0.0.0） */
    host: string | undefined;
    profilesPath: string | undefined;
    connectionsPath: string;
    /** マクロ（画面操作の記録）の保存ファイル。秘密は master key で暗号化して入る */
    macrosPath: string;
    webRoot: string | undefined;
    usersPath: string | undefined;
    hashPassword: string | undefined;
    cookieSecure: boolean;
    /** 単一利用者向け: master key が無ければ自動生成して保存する */
    autoSecretKey: boolean;
    /** 自動生成した master key の保存先（既定 .env） */
    secretKeyFile: string;
    /** IFS の zip 一括ダウンロードの上限（未指定なら app.ts の既定） */
    ifsZipMaxBytes: number | undefined;
    ifsZipMaxFiles: number | undefined;
    ifsZipMaxDirectories: number | undefined;
    ifsReadMaxBytes: number | undefined;
    /** IFS の再帰削除の上限（未指定なら host-ifs の既定） */
    ifsDeleteMaxEntries: number | undefined;
    ifsDeleteMaxDirectories: number | undefined;
    /** IFS のフォルダ一括アップロードの上限（未指定なら host-ifs の既定） */
    ifsUploadMaxBytes: number | undefined;
    ifsUploadMaxFiles: number | undefined;
    ifsUploadMaxDirectories: number | undefined;
    /** データ待ち行列の受信待機秒の上限（未指定なら app.ts の既定 60 秒） */
    dtaqReceiveMaxWaitSec: number | undefined;
    /** 同時監視数の上限（データ待ち行列の常駐監視。未指定なら WatchRegistry の既定 4） */
    maxWatches: number | undefined;
    /**
     * セッションのアイドルタイムアウトの**サーバー全体の既定**（ms or `"never"`）。
     * 未指定なら `SessionManager` の既定（＝永続）。共有サーバーで有限に戻すための口。
     */
    idleTimeoutMs: number | "never" | undefined;
    /** `--reconnect-grace`（ms または `"never"`）。未指定は `DEFAULT_RECONNECT_GRACE_MS`（90 秒） */
    reconnectGraceMs: number | "never" | undefined;
    /** `--stalled-grace`（ms または `"never"`）。未指定は `DEFAULT_STALLED_GRACE_MS`（`"never"`） */
    stalledGraceMs: number | "never" | undefined;
    connectionHoldMs?: number | "never";
}
/**
 * `--idle-timeout` の値を内部表現（ms or `"never"`）へ。
 *
 * 単位は**分**。`never` は「切らない」（＝既定と同じだが、明示できるようにしてある）。
 * `0` を「切らない」に使わないのは、未設定・転記漏れと見分けが付かなくなるため（spec 方針2）。
 */
export declare function parseIdleTimeout(raw: string | undefined): number | "never";
/**
 * `--reconnect-grace` の値を ms へ。
 *
 * 単位は**分**、または `never`（＝時間では切らない）。**WebSocket が閉じたとき**（タブを閉じた・回線の瞬断）、
 * **ホストへの接続を保ったまま待つ時間**（既定 90 秒）。心拍が途絶えて切れたときは `--stalled-grace`（既定 `never`）。
 * 猶予が切れるとサーバーがホストへの TCP をサインオフなしで閉じ、ホストにはジョブが切断された形で残る。
 * 長くするほど、タブが戻ったとき同じセッションに繋ぎ直せる——代わりに、戻らないタブの装置とジョブをその間ホストで掴んだままにする。
 * `0` は受け付けない（`--idle-timeout` と同じく、未設定・転記漏れと見分けが付かないため）。
 */
/** ブラウザ切断理由によらない共通の保持時間。0 は即時切断。 */
export declare function parseConnectionHold(raw: string | undefined): number | "never";
export declare function parseReconnectGrace(raw: string | undefined): number | "never";
/**
 * `--stalled-grace` の値を ms へ（単位・範囲は `--reconnect-grace` と同じ）。
 *
 * **心拍が途絶えて切れたとき**（放置したタブが止まった見込み）の猶予。**既定は `never`**（時間では切らない。ACS と同じく、
 * 利用者が閉じるかホストが切るまで残す。以前は 10 分）。閉じたタブ・回線の瞬断の猶予（`--reconnect-grace`）より短くはならない。
 * タブを閉じた場合の保持は延ばさないので、閉じたタブがホストのジョブ・装置・枠を長く掴む副作用は増えない。
 */
export declare function parseStalledGrace(raw: string | undefined): number | "never";
/** `SessionManager` へ渡す寿命の設定（起動オプションから。指定が無いものは渡さず、マネージャの既定に任せる） */
export declare function sessionManagerOptions(args: Pick<Args, "idleTimeoutMs" | "reconnectGraceMs" | "stalledGraceMs" | "connectionHoldMs">): {
    idleTimeoutMs?: number | "never";
    reconnectGraceMs?: number | "never";
    stalledGraceMs?: number | "never";
    connectionHoldMs?: number | "never";
};
export declare function main(argv?: string[]): Promise<void>;
export {};
//# sourceMappingURL=main.d.ts.map