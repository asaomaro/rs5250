/**
 * マクロ（画面操作の記録・再生）の型。
 *
 * **記録の単位は「打鍵」ではなく「画面」**（spec D1）。5250 の送信はもともと
 * 「AID ＋ そのフォーマットで編集したフィールド値」であり（`WsKey`）、新しい画面が届くと
 * ローカル編集差分が消える（`sessions.ts` の `edits.clear()`）。この画面境界がそのまま
 * ステップの区切りになる。ACS が使う HOD マクロも同じく画面単位で
 * `<description>`（照合）/ `<actions>`（操作）を持つ（research F2）。
 *
 * **型を 3 層に分けているのは秘密のため**（spec D5・D11）:
 *   - `MacroRecord` … サーバーのファイルにだけ在る完全形。`secretEnc`（暗号文）を持つ
 *   - `PublicMacro` … API で返す形。**暗号文も平文も落とす**（`hasSecret` の真偽だけ残す）
 *   - `CreateMacroBody` … 保存要求。`plainSecrets` はここにしか現れず、暗号化したら捨てる
 * この分離が崩れると、既存の自動サインオンで守っている
 * 「パスワードは形式を問わず決して返さない」（`config-types.ts` の `PublicSystem`）が破れる。
 */
import { z } from "zod";
import type { AidKey } from "@ts5250/tn5250";
/**
 * AID キー名。`@ts5250/tn5250` の `AidKey` と一致させる（値の検証はここで行う）。
 * 一致は下の `_assertAidKeyParity` がコンパイル時に突き合わせる——zod の enum は
 * 値の羅列なので、core 側にキーが増えても**書き足さない限り黙って通ってしまう**。
 */
export declare const aidKeySchema: z.ZodEnum<{
    Enter: "Enter";
    F1: "F1";
    F20: "F20";
    F2: "F2";
    F8: "F8";
    F4: "F4";
    F3: "F3";
    F5: "F5";
    F10: "F10";
    F6: "F6";
    F16: "F16";
    F24: "F24";
    F12: "F12";
    F7: "F7";
    F9: "F9";
    F11: "F11";
    F13: "F13";
    F14: "F14";
    F15: "F15";
    F17: "F17";
    F18: "F18";
    F19: "F19";
    F21: "F21";
    F22: "F22";
    F23: "F23";
    PageUp: "PageUp";
    PageDown: "PageDown";
    Clear: "Clear";
    Help: "Help";
    Print: "Print";
    RecordBackspace: "RecordBackspace";
    PA1: "PA1";
    PA2: "PA2";
    PA3: "PA3";
    SysReq: "SysReq";
    Attn: "Attn";
    TestRequest: "TestRequest";
}>;
export declare const cursorSchema: z.ZodObject<{
    row: z.ZodNumber;
    col: z.ZodNumber;
}, z.core.$strict>;
/**
 * 再生前の画面照合（spec D4）。**「打ち込む先が同じ形で在るか」だけを見る**。
 *
 * HOD の `<description>` は本文テキスト・フィールド数・OIA まで照合するが、サブファイルの
 * 行数変動で誤検知しやすく v1 には過剰。逆に無照合だと**違う画面に打ち込む**（＝パスワードを
 * 別画面に流す）事故が起きる。折り合いとして「これから書き込む欄が、記録時と同じ座標・同じ長さで
 * 入力可能に存在するか」だけを厳格に見る。
 */
export declare const screenMatchSchema: z.ZodObject<{
    rows: z.ZodNumber;
    cols: z.ZodNumber;
    targets: z.ZodArray<z.ZodObject<{
        field: z.ZodNumber;
        row: z.ZodNumber;
        col: z.ZodNumber;
        len: z.ZodNumber;
    }, z.core.$strict>>;
}, z.core.$strict>;
export type ScreenMatch = z.infer<typeof screenMatchSchema>;
/** 通常のフィールド入力（値をそのまま保存する） */
export declare const macroFieldSchema: z.ZodObject<{
    field: z.ZodNumber;
    value: z.ZodString;
}, z.core.$strict>;
/**
 * 秘密を持つ欄。**平文は保存せず暗号文だけ**を持つ（`SecretCrypto` の `v1:iv:tag:ct`）。
 * 既存の自動サインオン（`signonSchema.passwordEnc`）と同じ形式・同じ鍵。
 */
export declare const macroSecretSchema: z.ZodObject<{
    field: z.ZodNumber;
    secretEnc: z.ZodString;
}, z.core.$strict>;
/** ファイル（`macros.json`）に保存する 1 ステップ */
export declare const macroStepRecordSchema: z.ZodObject<{
    screen: z.ZodObject<{
        rows: z.ZodNumber;
        cols: z.ZodNumber;
        targets: z.ZodArray<z.ZodObject<{
            field: z.ZodNumber;
            row: z.ZodNumber;
            col: z.ZodNumber;
            len: z.ZodNumber;
        }, z.core.$strict>>;
    }, z.core.$strict>;
    fields: z.ZodArray<z.ZodObject<{
        field: z.ZodNumber;
        value: z.ZodString;
    }, z.core.$strict>>;
    secrets: z.ZodOptional<z.ZodArray<z.ZodObject<{
        field: z.ZodNumber;
        secretEnc: z.ZodString;
    }, z.core.$strict>>>;
    promptFields: z.ZodOptional<z.ZodArray<z.ZodNumber>>;
    key: z.ZodEnum<{
        Enter: "Enter";
        F1: "F1";
        F20: "F20";
        F2: "F2";
        F8: "F8";
        F4: "F4";
        F3: "F3";
        F5: "F5";
        F10: "F10";
        F6: "F6";
        F16: "F16";
        F24: "F24";
        F12: "F12";
        F7: "F7";
        F9: "F9";
        F11: "F11";
        F13: "F13";
        F14: "F14";
        F15: "F15";
        F17: "F17";
        F18: "F18";
        F19: "F19";
        F21: "F21";
        F22: "F22";
        F23: "F23";
        PageUp: "PageUp";
        PageDown: "PageDown";
        Clear: "Clear";
        Help: "Help";
        Print: "Print";
        RecordBackspace: "RecordBackspace";
        PA1: "PA1";
        PA2: "PA2";
        PA3: "PA3";
        SysReq: "SysReq";
        Attn: "Attn";
        TestRequest: "TestRequest";
    }>;
    sysReqText: z.ZodOptional<z.ZodString>;
    cursor: z.ZodObject<{
        row: z.ZodNumber;
        col: z.ZodNumber;
    }, z.core.$strict>;
}, z.core.$strict>;
export type MacroStepRecord = z.infer<typeof macroStepRecordSchema>;
/** ファイルに保存するマクロ本体。**この型は API 境界を越えない** */
export declare const macroRecordSchema: z.ZodObject<{
    id: z.ZodString;
    name: z.ZodString;
    owner: z.ZodOptional<z.ZodString>;
    createdAt: z.ZodNumber;
    updatedAt: z.ZodNumber;
    incomplete: z.ZodOptional<z.ZodBoolean>;
    steps: z.ZodArray<z.ZodObject<{
        screen: z.ZodObject<{
            rows: z.ZodNumber;
            cols: z.ZodNumber;
            targets: z.ZodArray<z.ZodObject<{
                field: z.ZodNumber;
                row: z.ZodNumber;
                col: z.ZodNumber;
                len: z.ZodNumber;
            }, z.core.$strict>>;
        }, z.core.$strict>;
        fields: z.ZodArray<z.ZodObject<{
            field: z.ZodNumber;
            value: z.ZodString;
        }, z.core.$strict>>;
        secrets: z.ZodOptional<z.ZodArray<z.ZodObject<{
            field: z.ZodNumber;
            secretEnc: z.ZodString;
        }, z.core.$strict>>>;
        promptFields: z.ZodOptional<z.ZodArray<z.ZodNumber>>;
        key: z.ZodEnum<{
            Enter: "Enter";
            F1: "F1";
            F20: "F20";
            F2: "F2";
            F8: "F8";
            F4: "F4";
            F3: "F3";
            F5: "F5";
            F10: "F10";
            F6: "F6";
            F16: "F16";
            F24: "F24";
            F12: "F12";
            F7: "F7";
            F9: "F9";
            F11: "F11";
            F13: "F13";
            F14: "F14";
            F15: "F15";
            F17: "F17";
            F18: "F18";
            F19: "F19";
            F21: "F21";
            F22: "F22";
            F23: "F23";
            PageUp: "PageUp";
            PageDown: "PageDown";
            Clear: "Clear";
            Help: "Help";
            Print: "Print";
            RecordBackspace: "RecordBackspace";
            PA1: "PA1";
            PA2: "PA2";
            PA3: "PA3";
            SysReq: "SysReq";
            Attn: "Attn";
            TestRequest: "TestRequest";
        }>;
        sysReqText: z.ZodOptional<z.ZodString>;
        cursor: z.ZodObject<{
            row: z.ZodNumber;
            col: z.ZodNumber;
        }, z.core.$strict>;
    }, z.core.$strict>>;
}, z.core.$strict>;
export type MacroRecord = z.infer<typeof macroRecordSchema>;
/** `macros.json` のファイル全体 */
export declare const macroFileSchema: z.ZodObject<{
    macros: z.ZodArray<z.ZodObject<{
        id: z.ZodString;
        name: z.ZodString;
        owner: z.ZodOptional<z.ZodString>;
        createdAt: z.ZodNumber;
        updatedAt: z.ZodNumber;
        incomplete: z.ZodOptional<z.ZodBoolean>;
        steps: z.ZodArray<z.ZodObject<{
            screen: z.ZodObject<{
                rows: z.ZodNumber;
                cols: z.ZodNumber;
                targets: z.ZodArray<z.ZodObject<{
                    field: z.ZodNumber;
                    row: z.ZodNumber;
                    col: z.ZodNumber;
                    len: z.ZodNumber;
                }, z.core.$strict>>;
            }, z.core.$strict>;
            fields: z.ZodArray<z.ZodObject<{
                field: z.ZodNumber;
                value: z.ZodString;
            }, z.core.$strict>>;
            secrets: z.ZodOptional<z.ZodArray<z.ZodObject<{
                field: z.ZodNumber;
                secretEnc: z.ZodString;
            }, z.core.$strict>>>;
            promptFields: z.ZodOptional<z.ZodArray<z.ZodNumber>>;
            key: z.ZodEnum<{
                Enter: "Enter";
                F1: "F1";
                F20: "F20";
                F2: "F2";
                F8: "F8";
                F4: "F4";
                F3: "F3";
                F5: "F5";
                F10: "F10";
                F6: "F6";
                F16: "F16";
                F24: "F24";
                F12: "F12";
                F7: "F7";
                F9: "F9";
                F11: "F11";
                F13: "F13";
                F14: "F14";
                F15: "F15";
                F17: "F17";
                F18: "F18";
                F19: "F19";
                F21: "F21";
                F22: "F22";
                F23: "F23";
                PageUp: "PageUp";
                PageDown: "PageDown";
                Clear: "Clear";
                Help: "Help";
                Print: "Print";
                RecordBackspace: "RecordBackspace";
                PA1: "PA1";
                PA2: "PA2";
                PA3: "PA3";
                SysReq: "SysReq";
                Attn: "Attn";
                TestRequest: "TestRequest";
            }>;
            sysReqText: z.ZodOptional<z.ZodString>;
            cursor: z.ZodObject<{
                row: z.ZodNumber;
                col: z.ZodNumber;
            }, z.core.$strict>;
        }, z.core.$strict>>;
    }, z.core.$strict>>;
}, z.core.$strict>;
/**
 * API で返す 1 ステップ。**`secretEnc` を持たない**——秘密が入る欄の**位置だけ**を
 * `secretFields` で返し、クライアントはそれを見て `secretRef` を組み立てる（spec D11）。
 */
export interface PublicMacroStep {
    screen: ScreenMatch;
    fields: {
        field: number;
        value: string;
    }[];
    /** 秘密が差し込まれる欄の fieldIndex（値は返さない） */
    secretFields?: number[];
    promptFields?: number[];
    key: AidKey;
    sysReqText?: string;
    cursor: {
        row: number;
        col: number;
    };
}
/** API で返すマクロ。秘密の**有無**だけを `hasSecret` で示す（`PublicSystem.autoSignon` と同じ考え方） */
export interface PublicMacro {
    id: string;
    name: string;
    owner?: string;
    createdAt: number;
    updatedAt: number;
    incomplete?: boolean;
    hasSecret: boolean;
    steps: PublicMacroStep[];
}
/** 保存時の平文の秘密。**この型のフィールドはサーバー内で暗号化され、その場で捨てられる** */
export declare const plainSecretSchema: z.ZodObject<{
    field: z.ZodNumber;
    value: z.ZodString;
}, z.core.$strict>;
export declare const createMacroStepSchema: z.ZodObject<{
    screen: z.ZodObject<{
        rows: z.ZodNumber;
        cols: z.ZodNumber;
        targets: z.ZodArray<z.ZodObject<{
            field: z.ZodNumber;
            row: z.ZodNumber;
            col: z.ZodNumber;
            len: z.ZodNumber;
        }, z.core.$strict>>;
    }, z.core.$strict>;
    fields: z.ZodArray<z.ZodObject<{
        field: z.ZodNumber;
        value: z.ZodString;
    }, z.core.$strict>>;
    plainSecrets: z.ZodOptional<z.ZodArray<z.ZodObject<{
        field: z.ZodNumber;
        value: z.ZodString;
    }, z.core.$strict>>>;
    promptFields: z.ZodOptional<z.ZodArray<z.ZodNumber>>;
    key: z.ZodEnum<{
        Enter: "Enter";
        F1: "F1";
        F20: "F20";
        F2: "F2";
        F8: "F8";
        F4: "F4";
        F3: "F3";
        F5: "F5";
        F10: "F10";
        F6: "F6";
        F16: "F16";
        F24: "F24";
        F12: "F12";
        F7: "F7";
        F9: "F9";
        F11: "F11";
        F13: "F13";
        F14: "F14";
        F15: "F15";
        F17: "F17";
        F18: "F18";
        F19: "F19";
        F21: "F21";
        F22: "F22";
        F23: "F23";
        PageUp: "PageUp";
        PageDown: "PageDown";
        Clear: "Clear";
        Help: "Help";
        Print: "Print";
        RecordBackspace: "RecordBackspace";
        PA1: "PA1";
        PA2: "PA2";
        PA3: "PA3";
        SysReq: "SysReq";
        Attn: "Attn";
        TestRequest: "TestRequest";
    }>;
    sysReqText: z.ZodOptional<z.ZodString>;
    cursor: z.ZodObject<{
        row: z.ZodNumber;
        col: z.ZodNumber;
    }, z.core.$strict>;
}, z.core.$strict>;
export declare const createMacroBodySchema: z.ZodObject<{
    name: z.ZodString;
    incomplete: z.ZodOptional<z.ZodBoolean>;
    steps: z.ZodArray<z.ZodObject<{
        screen: z.ZodObject<{
            rows: z.ZodNumber;
            cols: z.ZodNumber;
            targets: z.ZodArray<z.ZodObject<{
                field: z.ZodNumber;
                row: z.ZodNumber;
                col: z.ZodNumber;
                len: z.ZodNumber;
            }, z.core.$strict>>;
        }, z.core.$strict>;
        fields: z.ZodArray<z.ZodObject<{
            field: z.ZodNumber;
            value: z.ZodString;
        }, z.core.$strict>>;
        plainSecrets: z.ZodOptional<z.ZodArray<z.ZodObject<{
            field: z.ZodNumber;
            value: z.ZodString;
        }, z.core.$strict>>>;
        promptFields: z.ZodOptional<z.ZodArray<z.ZodNumber>>;
        key: z.ZodEnum<{
            Enter: "Enter";
            F1: "F1";
            F20: "F20";
            F2: "F2";
            F8: "F8";
            F4: "F4";
            F3: "F3";
            F5: "F5";
            F10: "F10";
            F6: "F6";
            F16: "F16";
            F24: "F24";
            F12: "F12";
            F7: "F7";
            F9: "F9";
            F11: "F11";
            F13: "F13";
            F14: "F14";
            F15: "F15";
            F17: "F17";
            F18: "F18";
            F19: "F19";
            F21: "F21";
            F22: "F22";
            F23: "F23";
            PageUp: "PageUp";
            PageDown: "PageDown";
            Clear: "Clear";
            Help: "Help";
            Print: "Print";
            RecordBackspace: "RecordBackspace";
            PA1: "PA1";
            PA2: "PA2";
            PA3: "PA3";
            SysReq: "SysReq";
            Attn: "Attn";
            TestRequest: "TestRequest";
        }>;
        sysReqText: z.ZodOptional<z.ZodString>;
        cursor: z.ZodObject<{
            row: z.ZodNumber;
            col: z.ZodNumber;
        }, z.core.$strict>;
    }, z.core.$strict>>;
}, z.core.$strict>;
export type CreateMacroBody = z.infer<typeof createMacroBodySchema>;
/** 改名（ステップの部分更新は行わない。差し替えは記録し直す） */
export declare const renameMacroBodySchema: z.ZodObject<{
    name: z.ZodString;
}, z.core.$strict>;
/**
 * 再生時に「値の代わりに」送る参照（spec D11）。
 * クライアントは平文も暗号文も持たないため、これを送りサーバー側で差し替えてもらう。
 */
export declare const macroSecretRefSchema: z.ZodObject<{
    macroId: z.ZodString;
    step: z.ZodNumber;
    field: z.ZodNumber;
}, z.core.$strict>;
export type MacroSecretRef = z.infer<typeof macroSecretRefSchema>;
//# sourceMappingURL=macro-types.d.ts.map