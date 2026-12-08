/** 引数の向き。`inherit` は解析の時点で解いてしまう */
export type PcmlUsage = "input" | "output" | "inputoutput";
/** 扱える型。`date` / `time` / `timestamp` / `varchar` は**まだ扱えない**（明示的に拒否する） */
export type PcmlType = "char" | "int" | "packed" | "zoned" | "float" | "byte" | "struct";
/** 記述 1 項目。`struct` 参照と `usage` の継承は**解決済み** */
export interface PcmlField {
    /** 名前なしの予約域は `""`。バイトは占めるが、名前では触れない */
    name: string;
    type: PcmlType;
    usage: PcmlUsage;
    /**
     * `char`/`byte`/`int`/`float` はバイト数、`packed`/`zoned` は桁数。
     *
     * **整数とは限らない**——長さを持つ別の項目の完全名でもよい（原典の `m_LengthId`）。
     * 指す先が出力なら、呼ぶ前には決まらない。
     */
    length?: number | string;
    /** `packed`/`zoned` は小数位、`int` は符号の別 */
    precision?: number;
    /** 整数、または**完全名**（`ccsid="ccsidOfTheReturnedHomeDirectoryName"`） */
    ccsid?: number | string;
    init?: string;
    passby?: "reference" | "value";
    /** 整数、または**完全名**（相対名は解決済み） */
    count?: number | string;
    /**
     * **受け取る長さ**。整数、または長さを持つ入力項目の完全名。
     *
     * IBM の取得系 API は「受取域」と「受取域の長さ」を組で渡す。
     * 送る量より受け取る量の方が大きいので、算出値とは別に持つ。
     */
    outputsize?: number | string;
    /**
     * **飛び先**。整数、または完全名。基点は `offsetfrom`。
     *
     * IBM の書式は「前詰め＋末尾に可変長」で、可変長の位置を頭の整数で知らせる。
     * 長さ 0 の名前なし項目が「しおり」として置かれることが多い。
     */
    offset?: number | string;
    /** 飛び先の基点。整数（`0` は引数の先頭）、完全名、または省略（＝親の開始位置） */
    offsetfrom?: number | string;
    /** `type === "struct"` のときのメンバー */
    fields?: PcmlField[];
    /** 完全名（`PCMLTST.REC.NM`）。名前で引くときの鍵。**予約域は `""`** */
    path: string;
}
export interface PcmlProgram {
    name: string;
    /** `/QSYS.LIB/TESTLIB.LIB/PCMLTST.PGM` の形 */
    path?: string;
    /** サービスプログラムの手続き名 */
    entrypoint?: string;
    threadsafe?: boolean;
    fields: PcmlField[];
}
export interface PcmlDocument {
    version?: string;
    /** 根に置かれた `<struct>`（参照用の定義） */
    structs: Map<string, PcmlField[]>;
    programs: Map<string, PcmlProgram>;
}
export interface PcmlParseOptions {
    /**
     * ホストの版（`(V << 16) + (R << 8) + M`）。`CommandConnection.hostVrm` をそのまま渡す。
     * **`minvrm` / `maxvrm` を持つ記述にはこれが要る**——引数の本数が変わるため。
     */
    vrm?: number;
}
/**
 * **ホストの版が要る記述か**を、解析する前に安く見分ける。
 *
 * `minvrm` / `maxvrm` は引数の本数を変えるので、版が要る。版を得るには接続が要り、
 * 接続は安くない——だから「要るときだけ開く」ための前もっての当たりを付ける。
 *
 * 文字面で見るので**空振り（注釈の中の語）はありうる**。空振りの代償は
 * 「要らない接続を 1 つ開く」だけで、**取りこぼしはしない**（属性は必ずこの綴りで書かれる）。
 */
export declare function pcmlNeedsHostVersion(text: string): boolean;
/** `.pcml` の本文を読んで記述にする */
export declare function parsePcml(text: string, opts?: PcmlParseOptions): PcmlDocument;
//# sourceMappingURL=pcml-parse.d.ts.map