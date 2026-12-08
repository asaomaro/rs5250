/**
 * DB2 for i の型コードと、その解釈。
 *
 * **型コードは偶数が NOT NULL、+1 した奇数が NULL 可**を表す。
 * 判定は最下位ビットで行う（原典も `case DB2Type.CHAR+1:` の形で書かれている）。
 *
 * 参照: JTOpen(jtopenlite) の DB2Type / Column に対応する。
 */
/** NULL 可を除いた基底の型コード */
export declare const DB2: {
    readonly DATE: 384;
    readonly TIME: 388;
    readonly TIMESTAMP: 392;
    readonly DATALINK: 396;
    readonly BLOB: 404;
    readonly CLOB: 408;
    readonly DBCLOB: 412;
    readonly VARCHAR: 448;
    readonly CHAR: 452;
    readonly LONGVARCHAR: 456;
    readonly VARGRAPHIC: 464;
    readonly GRAPHIC: 468;
    readonly LONGVARGRAPHIC: 472;
    readonly FLOAT: 480;
    /** パック 10 進数 */
    readonly DECIMAL: 484;
    /** ゾーン 10 進数 */
    readonly NUMERIC: 488;
    readonly BIGINT: 492;
    readonly INTEGER: 496;
    readonly SMALLINT: 500;
    readonly ROWID: 904;
    readonly VARBINARY: 908;
    readonly BINARY: 912;
    readonly BLOB_LOCATOR: 960;
    readonly CLOB_LOCATOR: 964;
    readonly DBCLOB_LOCATOR: 968;
    readonly XML: 988;
    readonly DECFLOAT: 996;
    readonly XML_LOCATOR: 2452;
};
/** 生の型コードから NULL 可を判定する（奇数＝NULL 可） */
export declare function isNullableType(rawType: number): boolean;
/** 生の型コードから基底の型コードを得る（奇数なら 1 を引く） */
export declare function baseType(rawType: number): number;
/** 型名。未知のコードは "UNKNOWN(<code>)" */
export declare function typeName(rawType: number): string;
/** この作業で値を返せる型か（LOB・XML 等は対象外） */
export declare function isSupportedType(rawType: number): boolean;
/** 値として返す JavaScript の型。利用側が事前に判断できるよう列メタデータに載せる */
export type JsType = "string" | "number" | "bigint";
/**
 * 型コードに対応する JavaScript の型。
 *
 * **10 進数は `string`**——`number` は 2^53 を超えると精度を失い、
 * 金額のような列で静かに誤った値を返すため（spec D2）。
 * **BIGINT は `bigint`**——整数なので正確に持てる。
 * **日付時刻は `string`**——IBM i の値はタイムゾーンを持たず、`Date` にすると解釈がずれる。
 */
export declare function jsTypeOf(rawType: number): JsType;
//# sourceMappingURL=db-types.d.ts.map