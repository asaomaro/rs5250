/** SQL から得られる 1 列の情報（必要な分だけ） */
export interface ColumnLayoutInput {
    name: string;
    /** `QSYS2.SYSCOLUMNS.DATA_TYPE`（例 "CHAR" / "DECIMAL"） */
    dataType: string;
    /**
     * `CHAR` は**バイト数**、数値は精度（桁数）。
     *
     * 混在 CCSID（5035 等）でも `CHAR(n)` の `n` はバイト数である——実機の
     * `QSYS2.SYSCOLUMNS` で `LENGTH` = `CHARACTER_MAXIMUM_LENGTH` = `CHARACTER_OCTET_LENGTH`
     * が一致することを確認済み（research F8）。SO/SI もこの n バイトを消費する。
     */
    length: number;
    scale: number;
    nullable: boolean;
    /**
     * 文字列列の CCSID（`QSYS2.SYSCOLUMNS.CCSID`）。数値列では未設定。
     *
     * **列ごとに持つ**のが要点（design D1）。原典も `DDMField.getCCSID()`（`WHCCSID`）で
     * フィールド単位に持っており、同じ表に CCSID 273 の列と 5035 の列が同居しうる。
     */
    ccsid?: number;
}
export type FieldKind = "char" | "packed" | "zoned" | "int";
export interface FieldLayout {
    name: string;
    kind: FieldKind;
    /** レコードバッファ内の開始位置 */
    offset: number;
    /** 占めるバイト数 */
    size: number;
    /** 数値の精度（char では未使用） */
    precision: number;
    scale: number;
    nullable: boolean;
    /** `char` のときのみ。符号化に使う CCSID */
    ccsid?: number;
}
export interface RecordLayout {
    fields: FieldLayout[];
    /** 固定部の合計バイト数。S38OPNFB の recordLength と一致するはず */
    recordLength: number;
}
/**
 * 列の並びからレコード配置を作る。**列は宣言順（ORDINAL_POSITION 順）で渡すこと**。
 *
 * 対応外の型が 1 つでもあれば、**レコード全体を拒否する**（部分的に書けても意味が無いため）。
 */
export declare function buildRecordLayout(columns: readonly ColumnLayoutInput[]): RecordLayout;
//# sourceMappingURL=record-layout.d.ts.map