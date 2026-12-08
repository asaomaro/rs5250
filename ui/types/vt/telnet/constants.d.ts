/** telnet のコマンド（RFC 854） */
export declare const IAC = 255;
export declare const CMD: {
    readonly SE: 240;
    readonly NOP: 241;
    readonly DM: 242;
    readonly BRK: 243;
    readonly IP: 244;
    readonly AO: 245;
    readonly AYT: 246;
    readonly EC: 247;
    readonly EL: 248;
    readonly GA: 249;
    readonly SB: 250;
    readonly WILL: 251;
    readonly WONT: 252;
    readonly DO: 253;
    readonly DONT: 254;
};
/** telnet のオプション */
export declare const OPT: {
    readonly BINARY: 0;
    readonly ECHO: 1;
    readonly SGA: 3;
    readonly STATUS: 5;
    readonly TERMINAL_TYPE: 24;
    readonly EOR: 25;
    readonly NAWS: 31;
    readonly TERMINAL_SPEED: 32;
    readonly LINEMODE: 34;
    readonly XDISPLOC: 35;
    readonly NEW_ENVIRON: 39;
};
export declare const TTYPE_IS = 0;
export declare const TTYPE_SEND = 1;
export declare const ENV_IS = 0;
export declare const ENV_SEND = 1;
export declare const ENV_VAR = 0;
export declare const ENV_VALUE = 1;
export declare const ENV_USERVAR = 3;
export declare const OPTION_NAMES: Readonly<Record<number, string>>;
export declare const optionName: (n: number) => string;
//# sourceMappingURL=constants.d.ts.map