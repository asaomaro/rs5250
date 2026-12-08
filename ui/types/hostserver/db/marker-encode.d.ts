/**
 * パラメータマーカーの値を、サーバーが教えた形式どおりにバイト列へ詰める。
 *
 * **型ごとのバイト数を推測しない**のが要点。何バイト占めるかは `MarkerFormat` が持っており
 * （サーバーの申告）、ここは「その枠に値をどう置くか」だけを決める。
 * DDM 経路が自前でレコード配置を計算していたのとは対照的で、
 * ずれが起きうる箇所が構造的に無い。
 *
 * 参照: jtopenlite `JDBCPreparedStatement.getExtendedParameterMarkerData` と
 * `Column.convertToBytes` に対応する。逐語移植ではなく、
 * バイト配置という事実に基づく書き起こし（IPL 1.0。AGENTS.md）。
 */
import { As400Error } from "@ts5250/base";
import type { MarkerFormat } from "./marker-format.js";
/** 1 行ぶんの詰め終わったバイト列と、列ごとの NULL 可否 */
export interface MarkerRow {
    data: Uint8Array;
    nulls: boolean[];
}
/** 値を詰められなかったときの理由。呼び出し側が行番号を添えて返せるようにする */
export declare class MarkerEncodeError extends As400Error {
    readonly columnIndex: number;
    readonly reason: string;
    constructor(columnIndex: number, reason: string, code?: "UNSUPPORTED_TYPE" | "CONFIG_ERROR");
}
/**
 * 1 行を形式どおりに詰める。
 *
 * 値は**すべて文字列か null**で受ける（CSV から来るため）。
 * 数値への解釈はここで行い、失敗したら詰めずに拒否する。
 */
export declare function encodeMarkerRow(format: MarkerFormat, values: readonly (string | null)[]): MarkerRow;
/**
 * N 行ぶんのマーカーデータを組み立てる。
 *
 * ```
 * [0..3]   一貫性トークン = 1
 * [4..7]   行数 N          ← ここを増やすだけで複数行になる
 * [8..9]   列数
 * [10..11] 指標サイズ = 2
 * [16..19] 行サイズ
 * [20..]   指標: 2 バイト × 列数 × N（NULL は 0xFFFF）
 * [..]     行データ: 行サイズ × N
 * ```
 */
export declare function buildMarkerData(format: MarkerFormat, rows: readonly MarkerRow[]): Uint8Array;
/** N 行を詰めたときのマーカーデータの総バイト数（バッチ分割の判断に使う） */
export declare function markerDataSize(format: MarkerFormat, rowCount: number): number;
//# sourceMappingURL=marker-encode.d.ts.map