import type { ProgramParameter } from "./command-datastream.js";
/**
 * 取り出し方。**位置で選ぶものと種類で選ぶものは同じ欄**なので併用できない
 * （`*NEXT` しながら照会だけ、はホスト側では表現できない）。
 */
export type MessageSelector = "*ANY" | "*FIRST" | "*LAST" | "*NEXT" | "*PRV";
/**
 * 受け取ったあとメッセージをどうするか。
 *
 * **`*SAME` は状態を変えない**——待ち受けは観測であって消費ではない。
 * データ待ち行列の監視が「本番のコンシューマの取り分を奪う」のとは違い、
 * メッセージ待ち行列は読んでも減らせる／減らさないを選べる。
 */
export type MessageAction = "*SAME" | "*OLD" | "*REMOVE";
export interface ReceiveMessageSpec {
    /** 待ち行列名 */
    name: string;
    /** ライブラリー名 */
    library: string;
    selector: MessageSelector;
    /** `*NEXT` / `*PRV` の起点。**4 バイト**。省略時は空白（0 埋めではない） */
    key?: Uint8Array | undefined;
    /** 待ち時間（秒）。**負で無限** */
    wait: number;
    action?: MessageAction;
    /**
     * 受け取り域の大きさ（既定 4096）。
     *
     * **足りなくても失敗しない**——`bytesAvailable` が必要量を返し、本文は途中で切れる。
     * 実機の `QSYSOPR` で一番大きかったのは 2,001 バイト（`CPA3303`。二次レベル 1,645）。
     */
    bufferBytes?: number;
    ccsid: number;
}
/** メッセージ種別（`RCVM0200` の 2 桁コード） */
export declare const MESSAGE_TYPES: Record<string, string>;
/** 照会（応答しないとジョブが止まったままになるもの） */
export declare const INQUIRY_TYPE = "05";
/**
 * 受け取った 1 件。**何も無かったときは `undefined`**（`parseReceivedMessage` が返す）。
 */
export interface ReceivedMessage {
    /** 8 桁 16 進のメッセージキー（`host-message.ts` の表記と揃える） */
    key: string;
    /** `CPA0000` 等。即時メッセージは空 */
    id: string;
    /** 2 桁コード（`MESSAGE_TYPES` の見出し語） */
    typeCode: string;
    /** 読める名前。未知のコードはコードそのもの */
    type: string;
    severity: number;
    /** 本文（読める形。置換データを埋めたもの） */
    text: string;
    /** 二次レベル（原因と回復方法）。無ければ空 */
    help: string;
    /** 器に収まらず切れたか */
    truncated: boolean;
    /** 照会か */
    inquiry: boolean;
}
/** `QMHRCVM` へ渡すパラメータ列を組む */
export declare function buildReceiveParams(spec: ReceiveMessageSpec): ProgramParameter[];
/**
 * 受け取り域を読む。**何も無ければ `undefined`**。
 *
 * 本文の位置は**長さ項目から求める**（決め打ちしない）——
 * 置換データの長さは可変で、その分だけ本文が後ろへずれる。
 */
export declare function parseReceivedMessage(raw: Uint8Array | undefined, ccsid: number): ReceivedMessage | undefined;
/** 8 桁 16 進のキーを 4 バイトへ（`host-message.ts` の表記と往復する） */
export declare function messageKeyToBytes(key: string): Uint8Array;
//# sourceMappingURL=message-receive.d.ts.map