/**
 * 自動サインオンの代替パスワードを作る。`user` は大文字・前後の空白を落とした利用者名（telnet の USER と同じもの）。
 * `clientSeed` は `IBMRSEED` に入れる自分のシード、`serverSeed` はホストの SEND の `IBMRSEED` の後ろの 8 バイト。
 */
export declare function bypassSignonSubstitute(passwordLevel: number, user: string, password: string, clientSeed: Uint8Array, serverSeed: Uint8Array): Promise<Uint8Array>;
//# sourceMappingURL=bypass-signon.d.ts.map