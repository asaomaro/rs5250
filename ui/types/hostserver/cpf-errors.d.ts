import type { ErrorCode } from "@ts5250/base";
/**
 * 分かる CPF なら対応するコードを返す。知らない ID には `undefined`——
 * **呼び出し側が文脈に応じた既定を選ぶ**（推測で丸めない）。
 */
export declare function errorCodeForCpf(cpf: string): ErrorCode | undefined;
//# sourceMappingURL=cpf-errors.d.ts.map