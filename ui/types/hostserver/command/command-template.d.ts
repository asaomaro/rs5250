import type { CommandConnection } from "./command-connection.js";
export interface CommandParam {
    /** キーワード（`LIB` など）。コマンド文字列で `LIB(...)` と書くときの名前 */
    keyword: string;
    /** `NAME` / `CHAR` / `DEC` / `QUAL` / `ELEM` / `*` 系 */
    type: string;
    /** 位置指定の番号（`PosNbr`）。位置で書けるパラメータにだけ付く */
    position?: number;
    /** `Min >= 1`＝必須 */
    required: boolean;
    /** `Max`。2 以上なら `KWD(A B C)` のように繰り返せる */
    maxValues: number;
    /** `Len`。桁数の上限 */
    length?: number;
    /** `Rstd="YES"`＝**`specialValues` の値しか許されない** */
    restricted: boolean;
    /** `Dft`。**こちらでは付けない**——省略すればホストが使う */
    default?: string;
    prompt?: string;
    /** `SpcVal` の `Val`（`*PROD` など） */
    specialValues: string[];
    /** `Type="QUAL"` のときの各段（オブジェクト名・ライブラリー…） */
    qualifiers?: CommandParam[];
}
export interface CommandTemplate {
    name: string;
    library: string;
    prompt?: string;
    /** `MaxPos`。位置指定で書ける個数 */
    maxPositional: number;
    parameters: CommandParam[];
    /**
     * **生の XML。**
     *
     * こちらが解いていない属性（`ELEM` の入れ子・`PmtCtl`・`Choice` の但し書き等）を
     * 利用者が自分で読めるように残す。**取りこぼしを「無かったこと」にしない。**
     */
    xml: string;
}
export interface RetrieveOptions {
    /** コマンドのライブラリー。既定は `*LIBL`（見つからなければホストが `CPF` で言う） */
    library?: string;
}
/**
 * コマンド定義を引く。
 *
 * **2 回呼ぶ**——1 回目は「必要な長さ」を聞くためだけ。コマンドによって XML の量が
 * 桁違いに違う（`CRTLIB` は 3.5KB、`CPYF` は 12KB）ので、当て推量の初期値を送らない。
 * これは JTOpen も同じ作りで、理由も同じ。
 */
export declare function retrieveCommandTemplate(conn: CommandConnection, command: string, opts?: RetrieveOptions): Promise<CommandTemplate>;
/**
 * コマンド定義の XML を解く。**依存を増やさないために自前で読む。**
 *
 * 相手は `QCDRCMDD` が吐く固定の形（属性は必ず `名前="値"`、要素は `Cmd` / `Parm` /
 * `SpcVal` / `Value` / `Qual` / `Elem`）なので、汎用の XML 解析は要らない。
 */
export declare function parseCommandTemplate(xml: string): CommandTemplate;
//# sourceMappingURL=command-template.d.ts.map