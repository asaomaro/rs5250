/**
 * **同梱する単バイト文字コードの表**——CCSID **850**（多言語ラテン 1）・**437**（US）・
 * **1252 / 5348**（Windows Latin-1）。
 *
 * `TextDecoder` は 850 / 437 を持たない（WHATWG の一覧に無い）。IFS のファイルには
 * これらのタグが付くので、**タグどおりに読みたい場合のために**表を持つ。
 *
 * **1252 を足したのは `TextDecoder` が信用できないから。** Node は full ICU 無しで
 * 起動すると `windows-1252` を **ISO-8859-1 として扱う**——0x80〜0x9F が
 * `€` `™` `–` などではなく C1 制御になり、**黙って化ける**（保存では `€` が SUB に落ちる）。
 * CI（小 ICU のランナー）で実際に踏んで往復のテストが落ちた。表を同梱すれば、
 * どの環境でも同じ結果になる。
 *
 * ⚠ **タグは中身を説明しているとは限らない。** 我々が書いた UTF-8 のファイルにも
 * サーバー既定の 850 が付く（`research-ifs-dataccsid.mjs` F4）。だから復号の
 * 決定表では**中身の推定を先に置く**。この表は「本当に CP850 / CP437 の内容だった」
 * ときの受け皿。
 *
 * ## 出どころ
 *
 * **2 つの独立した実装から起こして全 256 バイトが一致することを確かめた**
 * （CPython の `codecs`（Unicode Consortium の対応表由来）と `iconv-lite`）。
 * 片方だけだと、写し間違いに気づけない。
 *
 * 0x00–0x7f は ASCII と同一なので**上位 128 だけ**持つ。
 */
/** 0x80–0xff の Unicode 対応（下位 128 は ASCII と同じ） */
export declare const CP850_HIGH: readonly number[];
/** 0x80–0xff の Unicode 対応（下位 128 は ASCII と同じ） */
export declare const CP437_HIGH: readonly number[];
/**
 * 0x80–0xff の Unicode 対応（下位 128 は ASCII と同じ）。
 *
 * **0xa0 以降は ISO-8859-1 と同じ**で、違うのは 0x80–0x9f だけ（WHATWG の
 * windows-1252 と同じ内容。未定義の 5 か所は対応する C1 制御に落とす）。
 * full ICU の `TextDecoder("windows-1252")` と全 256 バイトが一致することを確かめてある。
 */
export declare const CP1252_HIGH: readonly number[];
/**
 * CCSID → 上位 128 の表。ここに無い CCSID はこの経路では扱わない。
 *
 * **ここに載せた CCSID は `TextDecoder` を通らない**（`ccsid-text.ts` が先に引く）。
 * 5348 は「ユーロ付き Windows Latin-1」で、1252 と同じ内容として扱う。
 */
export declare const OEM_TABLES: ReadonlyMap<number, readonly number[]>;
/**
 * 上位 128 の表からバイト列を復号する。
 *
 * **どのバイトも必ず何かに対応する**（未定義位置が無い）ので、EBCDIC と同じく
 * 「読めない」を検出できない。選択が違えば化けた文字列がそのまま返る——
 * だから採用した CCSID を UI に見せて選び直せるようにしている。
 */
export declare function decodeOem(high: readonly number[], bytes: Uint8Array): string;
export declare function reverseOem(high: readonly number[]): Map<number, number>;
//# sourceMappingURL=oem-tables.d.ts.map