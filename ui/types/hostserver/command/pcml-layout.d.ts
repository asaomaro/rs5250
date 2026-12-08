import type { PcmlDocument, PcmlProgram, PcmlUsage } from "./pcml-parse.js";
import { type ArgCodecOptions, type ProgramArg } from "./program-args.js";
/** 葉 1 つ。**どの引数の、どこから何バイトか** */
export interface PcmlSlot {
    /** 完全名。配列は `PCMLTST.ITEMS(2)`（**1 始まり**——PCML の慣習） */
    path: string;
    /** 何番目の引数か */
    arg: number;
    /** その引数の中の位置 */
    offset: number;
    byteLength: number;
    usage: PcmlUsage;
    /** 読み書きに使うひな形（`value` は入っていない） */
    spec: ProgramArg;
    /** この葉の CCSID（項目指定が無ければ接続のもの） */
    ccsid: number;
    /** CCSID が**読むまで決まらない**場合の指し先。入力に使うなら断る */
    dynamicCcsid?: string;
}
export interface PcmlCall {
    program: string;
    library: string;
    /** 記述そのもの。**読むときに件数・長さ・CCSID・飛び先を解く**のに要る */
    spec: PcmlProgram;
    /** 呼ぶときに使った入力値（件数などが入力で決まる形のため） */
    values: Readonly<Record<string, string>>;
    /** 接続の CCSID */
    ccsid: number;
    /** サービスプログラムのときの手続き名 */
    entrypoint?: string;
    args: ProgramArg[];
    slots: PcmlSlot[];
}
/**
 * `path="/QSYS.LIB/TESTLIB.LIB/PCMLTST.PGM"` を分解する。
 * 書かれていなければ `*LIBL` から探す（`<program name>` をそのまま使う）。
 */
export declare function pcmlTarget(program: PcmlProgram): {
    program: string;
    library: string;
};
/**
 * 記述と入力値から**呼び出し 1 回ぶん**を組む。
 *
 * `values` の鍵は**プログラム名から始まる完全名**（`PCMLTST.REC.NM`）。
 */
export declare function buildPcmlCall(doc: PcmlDocument, programName: string, values: Readonly<Record<string, string>>, opts: ArgCodecOptions): PcmlCall;
/**
 * 呼んだ結果を**名前つき**で読む。
 *
 * 中身は `pcml-read.ts` に委ねる——**返ってきたバイトを先頭から順に解く**。
 * 静的な割り付けを当てはめないのは、飛び先・件数・長さ・CCSID が
 * 「そこまでに読めた値」で決まるため（`offset` を含む記述）。
 */
export declare function readPcmlOutputs(call: PcmlCall, outputs: readonly (Uint8Array | undefined)[]): Record<string, string>;
//# sourceMappingURL=pcml-layout.d.ts.map