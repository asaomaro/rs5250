/**
 * AID（Attention IDentifier）コード。
 *
 * **すべて実測で確定した**（`artifacts/aid.trc`）。手法は 02 と逆向きで、
 * `mini3270` を受信側に立てて `s3270` に各キーを押させ、送ってきたバイトを捕まえた。
 * 29 個すべてを総当たりしてある（推測で埋めた値は無い）。
 */
export type AidKey = "enter" | "clear" | "pa1" | "pa2" | "pa3" | `pf${1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12}` | `pf${13 | 14 | 15 | 16 | 17 | 18 | 19 | 20 | 21 | 22 | 23 | 24}`;
/** キー名 → AID コード（実測値） */
export declare const AID: Readonly<Record<AidKey, number>>;
/**
 * ホスト起動の読み取り（`Read Modified` / `Read Buffer` コマンド）への応答に使う AID。
 * 実測: RM コマンドへの応答が `60 …` で始まった（キー押下ではないので「AID 無し」の意）。
 */
export declare const AID_NONE = 96;
export declare function aidCodeOf(key: AidKey): number;
export declare function aidKeyForCode(code: number): AidKey | undefined;
/**
 * **カーソルアドレスもフィールドデータも送らない短形式のキー。**
 *
 * 実測（`aid.trc`）: `PA1`=`6c` / `PA2`=`6e` / `PA3`=`6b` / `Clear`=`6d` は
 * **AID 1 バイトだけ**で送られた。他のキーは必ず `AID + カーソル 2 バイト` を伴う。
 * これは仕様書の記述より狭い——`spec.md` には「AID とカーソルアドレスのみ」と書いたが、
 * **実測ではカーソルアドレスすら無い**。実測を正とする。
 */
export declare function isShortForm(key: AidKey): boolean;
//# sourceMappingURL=aid-keys.d.ts.map