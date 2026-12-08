/**
 * telnet の定数（RFC 854 / RFC 1576 / RFC 1572）。
 *
 * **素の 3270 ホストが使うのは 3 つ**——TERMINAL-TYPE / END-OF-RECORD / BINARY
 * （research F2: Hercules 実測。RFC 1576 の記載とも一致。SGA は出てこない）。
 *
 * **ただし IBM i は NEW-ENVIRON も送ってくる**（5250 と同じ telnet サーバーのため）。
 * これに応じてコードページを申告しないと variant 文字が化ける（`OPT.NEW_ENVIRON` 参照）。
 */
export declare const IAC = 255;
export declare const CMD: {
    readonly SE: 240;
    readonly SB: 250;
    readonly WILL: 251;
    readonly WONT: 252;
    readonly DO: 253;
    readonly DONT: 254;
    /** レコード境界（IAC EOR = FF EF） */
    readonly EOR: 239;
};
export declare const OPT: {
    readonly BINARY: 0;
    readonly TERMINAL_TYPE: 24;
    readonly END_OF_RECORD: 25;
    /**
     * NEW-ENVIRON（RFC 1572）。**素の 3270 ホストは使わないが IBM i は送ってくる。**
     *
     * IBM i に対しては**申告しないと variant 文字が化ける**——ホストはシステム既定の
     * コードページで仮想デバイスを作るため、こちらが CCSID 37 で送った `'@'`(0x7C) を
     * 別の文字として読む。5250 側に実例の記録がある（PUB400 は QCCSID=273 で
     * `'@'` が `'§'` になり、`'@'` 入りパスワードが CPF1120 で落ちる）。
     */
    readonly NEW_ENVIRON: 39;
    /**
     * TN3270E（RFC 2355）。**サーバから `DO` で提示される**（§13.2）。
     *
     * 提示するホストとは TN3270E で、提示しないホストとは基本 TN3270 で繋ぐ。
     * 実測では TK4-（MVS 3.8j）も IBM i も提示しない——**z/OS 向けの経路**。
     */
    readonly TN3270E: 40;
};
/** NEW-ENVIRON サブネゴシエーション（RFC 1572） */
export declare const ENV_IS = 0;
export declare const ENV_SEND = 1;
export declare const ENV_VAR = 0;
export declare const ENV_VALUE = 1;
export declare const ENV_USERVAR = 3;
/** TERMINAL-TYPE サブネゴシエーション（RFC 1091） */
export declare const TT_IS = 0;
export declare const TT_SEND = 1;
//# sourceMappingURL=constants.d.ts.map