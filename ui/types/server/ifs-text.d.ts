/**
 * IFS のテキストを「どの文字コードとして読むか」を決める決定表。
 *
 * 判断だけを純関数に閉じてある（I/O を持たない）ので、組み合わせを網羅してテストできる。
 * 順序は spec のとおり **①手動指定 → ②BOM → ③UTF-8 → ④タグ**。
 *
 * **①（中身の推定）をタグより先に置くのが肝**——我々や他ツールが書いたファイルは
 * タグが中身を説明していない（UTF-8 の内容に CCSID 850 のタグが付く。research F4）。
 * タグを先に信じると、自分で書いたファイルを自分で化けさせる。
 */
import { type LineEnding } from "@ts5250/ebcdic";
/** 何を根拠にその文字コードを選んだか */
export type DetectedBy = "content" | "tag" | "manual";
export interface DecodedIfsText {
    content: string;
    /** 採用した文字コード */
    ccsid: number;
    detectedBy: DetectedBy;
    /** 元のファイルの行末（保存時にこれで戻す） */
    newline: LineEnding;
    /** BOM が付いていた（保存時に付け直す） */
    bom: boolean;
}
/**
 * 復号できなかった理由。
 *
 * - `unsupported`: 自動判定で読めなかった。**エラーではない**（読み取り自体は成功している）ので、
 *   呼び出し側は 200 ＋ `UNSUPPORTED_ENCODING` に倒して手動選択かダウンロードへ誘導する
 * - `manual-unsupported` / `manual-failed`: 利用者が選んだ文字コードの問題なので 4xx で返す
 */
export type DecodeFailure = "unsupported" | "manual-unsupported" | "manual-failed";
export type DecodeResult = {
    ok: true;
    value: DecodedIfsText;
} | {
    ok: false;
    failure: DecodeFailure;
};
/**
 * 決定表を通してテキストを復号する。
 *
 * @param bytes 読み取ったバイト列（無変換）
 * @param tagCcsid ファイルの CCSID タグ（OA2）。取れなければ undefined
 * @param manualCcsid 利用者が選んだ文字コード
 */
export declare function decodeIfsText(bytes: Uint8Array, tagCcsid: number | undefined, manualCcsid?: number): DecodeResult;
export interface EncodeOptions {
    newline?: LineEnding;
    bom?: boolean;
}
export type EncodeResult = {
    ok: true;
    bytes: Uint8Array;
    substituted: number;
} | {
    ok: false;
    failure: "unsupported";
};
/**
 * 保存するテキストを符号化する。読んだときの `ccsid` / `newline` / `bom` を渡すと元の流儀に戻る。
 *
 * 復号できても符号化できない文字コードがある（Shift_JIS 系。core の decisions D2）ので、
 * 書けない場合は**書き込む前に断る**。
 */
export declare function encodeIfsText(ccsid: number, text: string, opts?: EncodeOptions): EncodeResult;
//# sourceMappingURL=ifs-text.d.ts.map