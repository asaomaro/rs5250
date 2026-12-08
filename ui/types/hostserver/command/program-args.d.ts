import type { ProgramParameter } from "./command-datastream.js";
/** 引数の向き。**既定は `in`** */
export type ArgDirection = "in" | "out" | "inout";
/**
 * 呼び出し 1 引数。
 *
 * `out` / `inout` は受け取る長さが要る（ホストは長さを教えてくれない）。
 */
export type ProgramArg =
/** 文字。**足りなければ空白で埋める**（IBM i の作法）。長すぎれば拒否 */
{
    type: "char";
    dir?: ArgDirection;
    value?: string;
    length: number;
}
/** パック 10 進数。`digits` は全体の桁数、`decimals` は小数位 */
 | {
    type: "packed";
    dir?: ArgDirection;
    value?: string;
    digits: number;
    decimals?: number;
}
/** ゾーン 10 進数 */
 | {
    type: "zoned";
    dir?: ArgDirection;
    value?: string;
    digits: number;
    decimals?: number;
}
/**
 * 2 進整数（ビッグエンディアン）。**既定は符号つき**。
 *
 * `signed: false` で符号なしになる——PCML が `precision` で符号を指定するため
 * （16/32/64 が符号なし。`pcml-parse.ts` の注記）。
 */
 | {
    type: "bin";
    dir?: ArgDirection;
    value?: string;
    bytes: 2 | 4 | 8;
    signed?: boolean;
}
/** 浮動小数（IEEE 754・ビッグエンディアン）。RPG の `float(4)` / `float(8)` */
 | {
    type: "float";
    dir?: ArgDirection;
    value?: string;
    bytes: 4 | 8;
}
/**
 * **逃げ道**。base64 でそのまま渡す（型で表せない構造体など）。
 *
 * `outLength` は**受け取る長さ**（省略時は `length`）。IBM の取得系 API は
 * 「受取域」と「受取域の長さ」を組で渡し、**送る量より受け取る量の方が大きい**
 * ——PCML の `outputsize` がこれにあたる。
 */
 | {
    type: "bytes";
    dir?: ArgDirection;
    value?: string;
    length: number;
    outLength?: number;
}
/** ヌルポインタ */
 | {
    type: "null";
};
/** サービスプログラム用に渡し方を添えた引数 */
export type ServiceArg = ProgramArg & {
    pass?: ArgPass;
};
/**
 * 引数の渡し方（サービスプログラムのみ意味を持つ）。**既定は参照渡し**。
 * プログラム（`*PGM`）は常に参照渡しなので、この項目は無視される。
 */
export type ArgPass = "reference" | "value";
export interface ArgCodecOptions {
    /** 文字パラメータの CCSID。**接続のものに従う**（取り違えると静かに化ける） */
    ccsid: number;
}
/** その引数のバイト長 */
export declare function argByteLength(a: ProgramArg): number;
/**
 * 入力の中身をバイト列にする。
 *
 * `label` は失敗したときに出す**呼び名**（`引数 3` / `PCMLTST.REC.NM`）。
 * 位置しか言えないと、構造体の中で桁が合わないときに探せない。
 */
export declare function encodeArgValue(a: ProgramArg, label: string, opts: ArgCodecOptions): Uint8Array;
/** 型付き引数 → 下位層のパラメータ */
export declare function toProgramParameters(args: readonly ProgramArg[], opts: ArgCodecOptions): ProgramParameter[];
/** バイト列 1 つを型に従って読む。`null` は読むものが無いので `undefined` */
export declare function decodeArgValue(a: ProgramArg, raw: Uint8Array, opts: ArgCodecOptions): string | undefined;
/**
 * 下位層の出力 → 型に従った値。**文字列で返す**（数値も。上の注記）。
 *
 * 入力専用の位置は `undefined`。
 */
export declare function fromProgramOutputs(args: readonly ProgramArg[], outputs: readonly (Uint8Array | undefined)[], opts: ArgCodecOptions): (string | undefined)[];
//# sourceMappingURL=program-args.d.ts.map