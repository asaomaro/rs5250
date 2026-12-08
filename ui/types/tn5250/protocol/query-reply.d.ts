/**
 * 5250 QUERY（WSF class 0xD9 / type 0x70）への Query Reply を構築する（SC30-3533 表89）。
 * terminalType で device type/model を広告する（IBM-3179-2 / IBM-3477-FC / IBM-5555-C01 等）。
 * これにより host は 27x132・DBCS 対応端末には対応データストリームを送る。
 * バイト列は GNU tn5250 の query_reply に準拠。
 *
 * enhanced=true で拡張 5250（GUI 構造体: Create Window / Define Selection Field / Scroll Bar 等）を広告する。
 * このとき Query Reply 長を 0x40（64）に伸ばし、controller/display capability の
 * t[53]=0x02（拡張 5250 FCW & WDSF）・t[54]=0x80（拡張 UI レベル 2）を立てる（tn5250 query_reply と一致）。
 */
/**
 * 5250 QUERY（WSF class 0xD9 / type 0x70）への Query Reply を構築する（SC30-3533 表89）。
 * terminalType で device type/model を広告する（IBM-3179-2 / IBM-3477-FC / IBM-5555-C01 等）。
 *
 * **バイト列は ACS 実機（IBM i 日本語機）の Query Reply を実測して一致させてある。**
 * 能力申告が違うと、ホストはヘルプやウィンドウの描き方を別経路に切り替える。実測では
 * 当方の旧申告だと PDM の F1 ヘルプが CLEAR UNIT ALTERNATE（27x132）経路に落ち、
 * 24x80 用に組まれた背景が 132 桁に流し込まれてレイアウトが崩れた。
 */
export declare function buildQueryReply(terminalType?: string, enhanced?: boolean, screenSize?: "24x80" | "27x132"): Uint8Array;
/**
 * **WSF クラス D9・種類 72 への応答**（ACS `DS5250.processWSF` の case 114。`20260921-wsf-d9-72`）。
 * ヘッダは Query Reply と同じ（PUT_GET・AID 0x88）。中身は ACS と同じ 2 通り:
 * - フラグに 0x40 が立ち、次のバイトが 0 → `D9 72 C0 00` と CCSID 13488・17584・1200（Unicode の申告）
 * - それ以外 → `D9 72 80 00 03 01 04`
 * フラグに 0x80 が立っていれば ACS は応答せず否定応答（センス・コード 0x10050112）を返す——`wtd-applier.ts` が否定応答にする
 * （`20260921-negative-responses`。~~当 PJ は否定応答を持たないので応答しない~~）。ここでは `undefined`。
 * 社内機で DSM に出させた ACS のコアの応答と、**ホストが読んだデータ部が**バイト単位で同じ（`scripts/host-src/dscmd.c` の `WSF72` / `WSF72N`）。
 * ~~バイト単位で同じ~~——レコードの長さは違う: ACS は末尾の `FF EF` まで長さに数える（`DS5250.processWSF` の case 114。22 バイトのレコードで
 * LL=0x0018）。当 PJ は正しい長さを送り、ホストはどちらも受け付けた（節目の点検の指摘）
 */
export declare function buildWsfD972Reply(flags: number, next: number): Uint8Array | undefined;
//# sourceMappingURL=query-reply.d.ts.map