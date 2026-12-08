import type { CommandResult } from "./command-connection.js";
import type { ProgramParameter } from "./command-datastream.js";
/**
 * 引数の渡し方。**既定は参照渡し**（IBM i の慣習）。
 *
 * ## 値渡しは 4 バイトまで（実機で確かめた）
 *
 * `int(20)`（8 バイト）を値渡しにすると**呼べてしまうが結果が 0 になる**——
 * `float(8)` も同様に壊れた値が返る。**どちらも失敗しない**ので気づきにくい。
 *
 * **4 バイトを超える型は参照渡しにすること。** 実機で `int(20)` と `float(8)` を
 * 参照渡しで往復させ、正しい値（42 / 3）が返ることを確認してある。
 */
export type PassBy = "reference" | "value";
/** 値渡しで通せる最大バイト数（これを超えると壊れた値が返る） */
export declare const MAX_PASS_BY_VALUE_BYTES = 4;
/**
 * 戻り値の形式。
 *
 * **`int`（4 バイト整数）までしか扱えない。** 実機で試したところ:
 *
 * - 8 バイト整数・浮動小数の戻り値 → **壊れた値**（形式番号を変えても直らない）
 * - **ポインタの戻り値 → 扱えない**。受け取り域を 16 バイトにしても
 *   **書かれるのは先頭 4 バイトだけ**で、呼ぶたびに違う値になる。
 *   IBM i のポインタは 16 バイトのタグ付きなので、そもそも運べない
 *
 * 大きな戻り値が要るなら、**出力引数を参照渡しで受ける**こと——
 * `int(20)` と `float(8)` はそれで正しく往復する。
 */
export type ReturnKind = "none" | "int";
/** `QZRUCLSP` を呼ぶための引数（`ProgramParameter` へ変換済みの実引数を受け取る） */
export interface ServiceProgramCallSpec {
    serviceProgram: string;
    library: string;
    procedure: string;
    /** 戻り値の形式。既定は `none` */
    returns?: ReturnKind;
    /** 実引数。`pass` の既定は `reference` */
    args: readonly {
        param: ProgramParameter;
        pass?: PassBy;
    }[];
    /** 手続き名と修飾名の符号化に使う CCSID */
    ccsid: number;
}
/** `QZRUCLSP` へ渡すパラメータ列を組む */
export declare function buildServiceProgramParams(spec: ServiceProgramCallSpec): ProgramParameter[];
/** `QZRUCLSP` の応答から、実引数の出力と戻り値を切り出す */
export declare function splitServiceProgramOutputs(outputs: readonly (Uint8Array | undefined)[], argCount: number): {
    returnValue: number | undefined;
    args: (Uint8Array | undefined)[];
};
/** 呼び出しの結果 */
export interface ServiceProgramResult {
    result: CommandResult;
    /** `returns: "int"` のときの戻り値 */
    returnValue: number | undefined;
    /** 実引数の出力（要求順。出力でない位置は `undefined`） */
    args: (Uint8Array | undefined)[];
}
//# sourceMappingURL=service-program.d.ts.map