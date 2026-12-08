import type { DbConnection } from "./db-connection.js";
import { type ColumnMeta, type DbValue } from "./db-decode.js";
import { type LobOptions } from "./query.js";
/** 結果を返さない文の実行結果 */
export interface ExecuteResult {
    /** 影響した行数。行の概念が無い文（DDL）では 0 */
    updateCount: number;
    /**
     * 影響行数に意味があるか。
     * **DDL の「0 行」と DML の「0 行」を呼び出し側が区別できる**ようにするために添える。
     */
    hasRowCount: boolean;
    /**
     * 警告（SQLCODE が正）。**成功だが伝えるべきこと**。
     * 実ライブラリーへの `CREATE TABLE` は `7905 / 01567` で返る（research F6）——
     * 捨てると「作られたのに何も言われない」になる。
     */
    warning?: {
        sqlCode: number;
        sqlState: string;
    };
    /**
     * `?` に対応する値（`CALL` の出力パラメーター）。マーカーが無い文では付かない。
     * 並びは文中の `?` と同じ順。**入力として送った位置には NULL が返る**。
     */
    outputs?: DbValue[];
    /**
     * 手続きが返した結果セット（`CALL` で `SQLCODE +466` のとき）。
     *
     * **取れるのは 1 個目だけ。** 2 個目を開こうとすると `SQLCODE -517`
     * （選択ステートメントではない）で断られる。実機で 10 通り試して確かめた——
     * カーソル名を変える／取り切る前に開く／閉じてから開き直す／手続き側の名前（`C1`・`C2`）で開く／
     * `describe` を挟む／`openDescribeFetch` を使う／文名を分けて 2 度 `execute` する／
     * 実行し直す／文の種別 0〜6 を総当たり／ORS を全ビット立てる。**どれも 1 個目が返る**。
     *
     * SQL の側には道がある（`ASSOCIATE RESULT SET LOCATORS`）が、読んだ行をクライアントへ
     * 返すには**列の形を知った器**が要るので汎用にできない。雛形を
     * `scripts/build-sqldemo.mjs`（`SQLDEMOPICK`）に置いてある。
     *
     * いくつあったかは `resultSets` で伝え、黙って捨てない。
     */
    resultSet?: {
        columns: ColumnMeta[];
        rows: Record<string, DbValue>[];
        truncated: boolean;
    };
    /** 手続きが返した結果セットの数（ホストの申告）。読めなければ付かない */
    resultSets?: number;
}
/** `executeStatement` の任意設定 */
export interface ExecuteOptions {
    /** 結果セットから読む行数の上限（既定 200） */
    resultLimit?: number;
    /** 結果セットの LOB の取り方（指定しなければロケーターのまま） */
    lob?: LobOptions;
    /**
     * パラメータマーカー（`?`）に埋める値。**文中の `?` と同じ順**。
     *
     * 渡さなければ `?` を含む文は**実行前に断る**（`CALL` を除く）。値を埋めた文を
     * 送れば済む場面が多いので既定は断る側に倒してあるが、**値に引用符や日本語が混ざる
     * 文字列を自分で埋め込むのは危うい**——そこはこの引数で渡す。
     *
     * 値は文字列（または NULL）で渡す。数値・日付も**文字列のまま**でよい
     * ——ホストが列の型に合わせて解釈する（`insert.ts` の一括投入と同じ扱い）。
     */
    parameters?: readonly (string | null)[];
}
/**
 * 結果を返さない文を実行する。
 *
 * @throws `SqlError` SQLCODE が負のとき（構文誤り・存在しない表・経路違い `-518`）
 * @throws `As400Error("CONFIG_ERROR")` `?` を含むのに `parameters` も `CALL` でもないとき、
 *   または `parameters` の数が `?` の数と合わないとき
 */
export declare function executeStatement(conn: DbConnection, sql: string, options?: ExecuteOptions): Promise<ExecuteResult>;
//# sourceMappingURL=execute.d.ts.map