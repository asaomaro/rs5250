/**
 * SQL 実行の API（ホストサーバーの database サーバー経由）。
 *
 * **ブラウザから任意の SQL 文字列を受け取り、読み取りも更新も実行する。**
 * 一覧 API（`host-lists.ts`）が任意の CL を拒んでいるのと方針が違うので、根拠を明記する（spec D1）
 * ——SQL は**利用者が結果を見るために書く言語**で、権限の範囲を超えられない。
 * 一方あちらの CL は一覧を組み立てる内部手段で、任意の文を通す動機が無い。
 *
 * ## この経路は 2026-07-30 に読み取り専用ではなくなった
 *
 * それまでは「`query` の実装が結果セットを持たない文を実行できない」ことが事実上の
 * 歯止めになっていた（手順が `prepare + describe` → `open + describe` → `fetch` で、
 * 結果セットの無い文は describe で落ちる。実機 PUB400 で `CREATE TABLE` が作られないこと、
 * `CALL QSYS2.QCMDEXC('CRTDTAARA …')` が通らないこと、複文が `-104` で拒否されることを確認した）。
 *
 * `20260730-sql-non-query-statements` で **`executeStatement` を足し、
 * 非クエリ文（DML / DDL）をこの経路で実行できるようにした**。当時の docstring は
 * 「更新系を通す改造を入れるときは方針を再検討せよ」と書いていたので、その検討結果を残す:
 *
 *   - **書ける範囲は IBM i 側のオブジェクト権限が決める。** アプリ側で追加の制限を掛けると、
 *     ホストが許した操作を UI が勝手に禁じることになり、既存の設計思想と食い違う
 *     （`/api/host/upload` を足したときと同じ結論。`host-upload.ts`）
 *   - よって認可は他のホスト API と同じ「接続を持つユーザーなら誰でも」を踏襲する
 *   - **歯止めは「取り消せない操作を静かに成功させない」こと**に置く
 *     ——SQLCA が読めない応答は失敗として扱い、失敗した書き込みは再試行しない（`runNonQuery`）
 *
 * この経緯を残しているのは、**「なぜ以前は読み取り専用だったか」を消すと
 * 次の変更で同じ検討をやり直すことになる**ためである。
 *
 * なお読み取り範囲も IBM i の権限が決める（`host-lists.ts` と同じ原則。アプリ側で制限しない）。
 */
import { Hono } from "hono";
import type { AuthVars } from "./auth.js";
import type { ConfigResolver } from "./config-resolver.js";
import type { ResultSetStore } from "./result-set-store.js";
import { type DbPool } from "./db-pool.js";
export interface HostSqlDeps {
    /** 接続設定の唯一の解決点 */
    resolver: ConfigResolver;
    /** 画面のページング用。**ここだけが接続を掴み続ける** */
    resultSets: ResultSetStore;
    /** 画面の SQL 用の接続の使い回し（MCP の単発完結は変えない） */
    pool: DbPool;
}
export declare function registerHostSqlRoutes(app: Hono<{
    Variables: AuthVars;
}>, deps: HostSqlDeps): void;
//# sourceMappingURL=host-sql.d.ts.map