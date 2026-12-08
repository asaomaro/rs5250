/**
 * 削除する対象を再帰的に列挙する（**消す順に並べるだけ。ここでは消さない**）。
 *
 * zip の `ifs-collect.ts` とは**別に書いている**。あちらは
 * - ファイルしか返さない（ディレクトリはキューに積むだけ）
 * - シンボリックリンクを飛ばす
 * - 上限がバイト数基準
 * で、削除には噛み合わない（研究 F6）。削除では**リンクも消さないと親が空にならず rmdir が rc=9 で止まる**し、
 * ディレクトリ自身も深い順に消す必要がある。
 *
 * 共有しているのは「ページングの罠」の扱いだけ——`entries` が空でも続きがあることがあり、
 * `canContinue` を見ずに続けると `/QSYS.LIB` で無限ループする（core の decisions D1・D6）。
 */
import type { IfsListResult } from "@ts5250/hostserver";
/** 列挙に必要な操作だけを表す口（偽のリーダーでテストするため） */
export interface IfsDeleteReader {
    listFiles(path: string, opts?: {
        maxCount?: number;
        restartId?: number;
    }): Promise<IfsListResult>;
}
export interface DeleteLimits {
    /** 消す対象（ファイル・リンク・ディレクトリ）の総数の上限 */
    maxEntries: number;
    /** 辿るディレクトリ数の上限 */
    maxDirectories: number;
    /** 1 回の一覧要求で取る件数 */
    pageSize?: number;
}
export interface DeleteTarget {
    path: string;
    /** シンボリックリンクは `file`——**削除はファイル削除要求（0x000C）で行う**（リンク先は消えない） */
    kind: "file" | "directory";
}
export type DeletePlan = {
    ok: true;
    targets: DeleteTarget[];
    files: number;
    directories: number;
}
/** 対象が多すぎる。**1 件も消さない** */
 | {
    ok: false;
    reason: "too-many";
    entries: number;
} | {
    ok: false;
    reason: "too-many-directories";
    directories: number;
}
/**
 * 一覧を最後まで辿れないディレクトリがあった（`/QSYS.LIB` のように Restart ID が振られない場所）。
 * **部分削除は部分 zip より危険**なので、1 件も消さずに断る。
 */
 | {
    ok: false;
    reason: "incomplete";
    path: string;
};
/**
 * 削除対象を**消す順（深い順・親は最後）**に並べて返す。
 *
 * 呼び出し側はこの順に「ファイルなら 0x000C・ディレクトリなら 0x000E」を出せばよい。
 * 順序が逆だと、中身の残ったディレクトリに rmdir を投げて rc=9 で止まる。
 */
export declare function planDelete(reader: IfsDeleteReader, root: string, limits: DeleteLimits): Promise<DeletePlan>;
//# sourceMappingURL=ifs-delete.d.ts.map