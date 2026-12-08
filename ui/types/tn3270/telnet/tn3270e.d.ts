/**
 * TN3270E（RFC 2355）の交渉とメッセージヘッダ。
 *
 * **基本 TN3270E（§9）だけを実装する**——任意機能（RESPONSES / BIND-IMAGE /
 * SCS-CTL-CODES / DATA-STREAM-CTL / SYSREQ）は一切合意しない。RFC はこれを
 * 「function-list が空で合意した状態」と定義しており、端末セッション専用と明記している。
 *
 * **ソケットに触らない**（純粋）。バイト列を受けて返すべきバイト列を返すだけなので、
 * 単体テストで交渉の全経路を固定できる。`protocol/inbound.ts` を無状態にしたのと同じ思想。
 */
/** §3 コマンド名とコード */
export declare const TN3270E_CMD: {
    readonly ASSOCIATE: 0;
    readonly CONNECT: 1;
    readonly DEVICE_TYPE: 2;
    readonly FUNCTIONS: 3;
    readonly IS: 4;
    readonly REASON: 5;
    readonly REJECT: 6;
    readonly REQUEST: 7;
    readonly SEND: 8;
};
/** §7.2.2 機能コード。**基本 TN3270E ではどれも合意しない** */
export declare const TN3270E_FUNC: {
    readonly BIND_IMAGE: 0;
    readonly DATA_STREAM_CTL: 1;
    readonly RESPONSES: 2;
    readonly SCS_CTL_CODES: 3;
    readonly SYSREQ: 4;
};
/** §3 / §7.1.5 REJECT の理由コード */
export declare const TN3270E_REASON: {
    readonly CONN_PARTNER: 0;
    readonly DEVICE_IN_USE: 1;
    readonly INV_ASSOCIATE: 2;
    readonly INV_NAME: 3;
    readonly INV_DEVICE_TYPE: 4;
    readonly TYPE_NAME_ERROR: 5;
    readonly UNKNOWN_ERROR: 6;
    readonly UNSUPPORTED_REQ: 7;
};
export declare function reasonName(code: number): string;
/**
 * §8.1.1 DATA-TYPE。
 *
 * **基本 TN3270E が要求するのは `DATA_3270` と `NVT_DATA` だけ**（§9）。
 * 他の種別は受け取っても読み飛ばす。
 */
export declare const DATA_TYPE: {
    readonly DATA_3270: 0;
    readonly SCS_DATA: 1;
    readonly RESPONSE: 2;
    readonly BIND_IMAGE: 3;
    readonly UNBIND: 4;
    readonly NVT_DATA: 5;
    readonly REQUEST: 6;
    readonly SSCP_LU_DATA: 7;
    readonly PRINT_EOJ: 8;
};
/** §8.1 メッセージヘッダ（5 バイト） */
export interface Tn3270eHeader {
    dataType: number;
    requestFlag: number;
    responseFlag: number;
    seq: number;
}
/** ヘッダの長さ（§8.1） */
export declare const HEADER_LEN = 5;
/**
 * レコードからヘッダを剥がす。**5 バイト未満なら `null`**（壊れた入力）。
 * 呼び出し側は `null` を「記録して読み飛ばす」に使う——例外にしない。
 */
export declare function splitHeader(record: Uint8Array): {
    header: Tn3270eHeader;
    body: Uint8Array;
} | null;
/**
 * ヘッダを付ける。
 *
 * **基本 TN3270E では REQUEST-FLAG / RESPONSE-FLAG / SEQ-NUMBER を使わない**（§9 に明記）
 * ので常に 0 を置く。
 */
export declare function withHeader(payload: Uint8Array, dataType?: number): Uint8Array;
export type Tn3270eState = "idle" | "device-type" | "functions" | "ready" | "rejected" | "failed";
export interface Tn3270eOptions {
    /** `IBM-3278-<model>[-E]`（RFC §7.1 の一覧。基本 TN3270 の `IBM-3279-*` とは別物） */
    deviceType: string;
    /** LU 名。省略時は `CONNECT` を送らずホストの採番に任せる */
    deviceName?: string | undefined;
    /**
     * `FUNCTIONS` の往復上限（既定 5）。
     *
     * §7.2.1 は対案の往復を許すが、双方が譲らないと**無限に続きうる**。
     * RFC の impasse 条項に相当する打ち切りを実装で持つ。
     */
    maxFunctionRounds?: number | undefined;
}
/**
 * DEVICE-TYPE / FUNCTIONS の交渉（§7.1 / §7.2）。
 *
 * `handle()` に **サブネゴシエーションの本文**（オプション番号の次から `IAC SE` の手前まで）を
 * 渡すと、**返すべき本文**を返す。`IAC SB TN3270E` … `IAC SE` で包むのは呼び出し側の仕事。
 */
export declare class Tn3270eNegotiator {
    private readonly opts;
    private st;
    private assignedName;
    private rejectReason;
    private rounds;
    private failure;
    constructor(opts: Tn3270eOptions);
    get state(): Tn3270eState;
    /** サーバが割り当てた device-name（`IS … CONNECT <名前>`） */
    get deviceName(): string | undefined;
    get reason(): {
        code: number;
        name: string;
    } | undefined;
    /** 失敗した理由（`rejected` / `failed` のとき） */
    get error(): string | undefined;
    handle(body: readonly number[]): number[] | null;
    /** `DEVICE-TYPE REQUEST <型名> [CONNECT <名前>]` */
    private sendDeviceTypeRequest;
    private onDeviceType;
    private onFunctions;
}
//# sourceMappingURL=tn3270e.d.ts.map