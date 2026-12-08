/** telnet プロトコル定数（RFC 854/855/1091/1572/1205/4777） */
export declare const IAC = 255;
export declare const CMD: {
    readonly SE: 240;
    readonly SB: 250;
    readonly WILL: 251;
    readonly WONT: 252;
    readonly DO: 253;
    readonly DONT: 254;
    readonly EOR: 239;
};
export declare const OPT: {
    readonly BINARY: 0;
    readonly SGA: 3;
    readonly TERMINAL_TYPE: 24;
    readonly EOR: 25;
    readonly NEW_ENVIRON: 39;
};
/** TERMINAL-TYPE サブネゴシエーション（RFC 1091） */
export declare const TT_IS = 0;
export declare const TT_SEND = 1;
/** NEW-ENVIRON サブネゴシエーション（RFC 1572） */
export declare const ENV_IS = 0;
export declare const ENV_SEND = 1;
export declare const ENV_VAR = 0;
export declare const ENV_VALUE = 1;
export declare const ENV_ESC = 2;
export declare const ENV_USERVAR = 3;
//# sourceMappingURL=constants.d.ts.map