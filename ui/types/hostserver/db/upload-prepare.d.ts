/**
 * 取り込みの**事前検査**。書く前に分かることを、ここで全部やる。
 *
 * ⚠ **巻き戻せない**書き込みなので、「途中で失敗して半分書けた」状態を作らないことが
 * 仕様上の要求である（requirement「1 行も書かずに中止する」）。
 *
 * DDM 経路のときは型・CCSID・バイト長もここで見ていたが、**SQL 経路では見ない**——
 * 挿入先の型と枠は `prepareAndDescribe` の応答（マーカー形式）でサーバーが教えるので、
 * こちらが事前に判定する必要も手段も無い。値が枠に入るかは詰める段（`marker-encode`）で分かり、
 * そこも**全行を詰め終えてから送る**ので「1 行も書かない」保証は保たれる。
 *
 * ここに残すのは**行の中身を見なくても分かること**だけ:
 *
 * - CSV のヘッダーと表の列の突き合わせ
 * - NULL を受け付けない列に NULL が来ていないか
 *
 * この層は純関数で、接続もソケットも触らない。
 */
/**
 * 突き合わせに要るのは**列名と NULL 可否だけ**。
 * 型・長さ・CCSID はサーバーがマーカー形式で教えるのでここでは見ない
 * （DDM 経路の `ColumnLayoutInput` に依存し続けると、退役したモジュールと結びついたままになる）。
 */
export interface UploadColumn {
    name: string;
    nullable: boolean;
}
/**
 * 拒否理由。**判別可能な型で返す**——文字列メッセージだけにすると、
 * UI が行番号や列名を取り出せず「3 行目の TEST1」のような案内を組み立てられない。
 */
export type UploadRejection =
/** 表にあるが CSV に無い（NULL を受け付けない列だけが問題になる） */
{
    kind: "column-missing";
    columns: string[];
}
/** 同じ列が CSV に 2 回以上ある */
 | {
    kind: "column-duplicated";
    columns: string[];
}
/** CSV にあるが表に無い */
 | {
    kind: "column-unknown";
    columns: string[];
} | {
    kind: "value-null";
    row: number;
    column: string;
}
/** 値を枠に詰められなかった（型・長さ・文字コード）。詰める段から届く */
 | {
    kind: "value-invalid";
    row: number;
    column: string;
    reason: string;
};
export interface PreparedUpload {
    /** 表の実列名を **CSV の並び順**で。INSERT の列リストに使う */
    columns: string[];
    /** 列の並びに合わせ直した値 */
    rows: (string | null)[][];
}
export type PrepareResult = {
    ok: true;
    prepared: PreparedUpload;
} | {
    ok: false;
    rejections: UploadRejection[];
    truncated: boolean;
};
export interface PrepareUploadArgs {
    /** 表の列（`QSYS2.SYSCOLUMNS` 由来） */
    columns: readonly UploadColumn[];
    /** CSV のヘッダー */
    header: readonly string[];
    /** CSV のデータ行 */
    rows: readonly (readonly (string | null)[])[];
    /** 空文字を NULL として扱うか（既定 false＝空文字は空文字） */
    emptyAsNull?: boolean;
}
export declare function prepareUpload(args: PrepareUploadArgs): PrepareResult;
//# sourceMappingURL=upload-prepare.d.ts.map