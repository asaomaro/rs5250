import type { PcmlProgram } from "./pcml-parse.js";
/** 読み取りに要るもの一式 */
export interface PcmlReadInput {
    spec: PcmlProgram;
    /** 呼ぶときに使った入力値（件数などが入力で決まる形のため） */
    values: Readonly<Record<string, string>>;
    /** 接続の CCSID（項目に指定が無いときに使う） */
    ccsid: number;
}
/**
 * 引数 1 本ぶんのバイト列を、記述に従って読む。
 *
 * `outputs` の並びは `program.fields` と 1 対 1（組み立てが 1 項目 = 1 引数で作る）。
 */
export declare function readProgramOutputs(input: PcmlReadInput, outputs: readonly (Uint8Array | undefined)[]): Record<string, string>;
//# sourceMappingURL=pcml-read.d.ts.map