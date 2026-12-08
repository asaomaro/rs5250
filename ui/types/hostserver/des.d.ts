/**
 * DES（Data Encryption Standard）の 1 ブロック暗号化。
 *
 * **なぜ自前実装か**: この層は Node 非依存（Web Crypto の標準グローバルのみ）に保つが、
 * Web Crypto に DES は無い（危殆化したため）。IBM i のパスワードレベル 0/1 の認証は
 * DES ベースの置換値を要求するので（`password.ts` の `passwordSubstituteDes`）、
 * ここに教科書どおりの DES を置く。**用途は認証の置換値生成のみ**で、データ暗号化には使わない。
 *
 * 実装は FIPS 46-3 の標準テーブル（IP/FP/E/P/PC1/PC2/S-box/シフト）に基づく。
 * 正しさは (1) FIPS の既知解テスト (2) 参照実装（jtopenlite EncryptPassword）との
 * 差分テストで固定する（`des.test.ts` / `password.test.ts`）。
 */
/**
 * DES で 8 バイトの平文を 1 ブロック暗号化する。
 * 鍵のパリティビット（各バイトの最下位ビット）は PC1 が落とすので無視される（標準どおり）。
 */
export declare function desEncryptBlock(key: Uint8Array, data: Uint8Array): Uint8Array;
//# sourceMappingURL=des.d.ts.map