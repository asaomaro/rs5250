/** SHA 経路を使う最小パスワードレベル。これ未満は DES 経路 */
export declare const MIN_SHA_PASSWORD_LEVEL = 2;
/** SHA-512 経路（PBKDF2）を使う最小パスワードレベル */
export declare const MIN_SHA512_PASSWORD_LEVEL = 4;
/**
 * 要求のテンプレートに載せる暗号化種別。**置換値の長さで決まる**（jt400 `SignonInfoReq` / `AS400StrSvrDS`:
 * 8 バイトは 1、20 バイトは 3、それ以外（64 バイト）は 7）
 */
export declare function encryptionTypeOf(substitute: Uint8Array): number;
/** seed の長さ */
export declare const SEED_LEN = 8;
/**
 * クライアント seed を作る。
 *
 * 本実装は暗号論的乱数を使う。参照実装は現在時刻ミリ秒を用いるが、チャレンジの seed が
 * 予測可能である必要はない（プロトコル上は任意の 8 バイト）。
 *
 * Node API ではなく Web Crypto の標準グローバルを使う（この層は Node 非依存に保つ）。
 */
export declare function generateClientSeed(): Uint8Array;
/**
 * SHA 経路のパスワード置換値を作る（20 バイト）。
 *
 * ```
 * token  = SHA1( userId ‖ password )
 * result = SHA1( token ‖ serverSeed ‖ clientSeed ‖ userId ‖ 0x0000000000000001 )
 * ```
 *
 * @param userIdUnicode UTF-16BE 20 バイト・空白詰め・大文字化（credentials.userIdUnicode）
 * @param passwordUtf16be UTF-16BE・詰めなし・大文字化しない（credentials.passwordUnicode）
 */
export declare function passwordSubstituteSha(userIdUnicode: Uint8Array, passwordUtf16be: Uint8Array, clientSeed: Uint8Array, serverSeed: Uint8Array): Promise<Uint8Array>;
/**
 * **SHA-512 経路（パスワードレベル 4）の置換値**（64 バイト）。ホストサーバーのサインオン（jt400 `AS400ImplRemote` の
 * `generatePwdTokenForPasswordLevel4` / `generateSha512Substitute`）と telnet の自動サインオン（ACS `PasswordSubstitute`）で同じ手順:
 * 鍵の塩は「利用者名 10 文字（空白詰め）＋パスワードの末尾 4 文字（足りなければ空白詰め）」の UTF-16BE の SHA-256、
 * 鍵は PBKDF2-HMAC-SHA512（10022 回・512 ビット。パスワードは UTF-8）、置換値は SHA-512(鍵・サーバー seed・クライアント seed・
 * 利用者名 10 文字の UTF-16BE・シーケンス)。**パスワードは落とさない**（レベル 2 / 3 と違い末尾の空白もそのまま）
 *
 * @param user 大文字の利用者名（10 文字まで）
 */
export declare function passwordSubstituteSha512(user: string, password: string, clientSeed: Uint8Array, serverSeed: Uint8Array): Promise<Uint8Array>;
/**
 * DES 経路（パスワードレベル 0/1）の置換値を作る（8 バイト）。
 *
 * レベル 0/1 のシステムは SHA ではなく DES ベースのチャレンジ・レスポンスを要求する。
 * アルゴリズムは jtopenlite `EncryptPassword.encryptPasswordDES`（generateToken →
 * generatePasswordSubstitute）に基づく（コードの移植ではなく、手順に基づく実装）。
 * 正しさは参照実装との差分テストで固定する（`password.test.ts`）。
 *
 * @param userIdEbcdic ユーザー ID（CCSID 37・10 バイト・0x40 詰め・大文字化）
 * @param passwordEbcdic パスワード（CCSID 37・10 バイト・0x40 詰め・大文字化。レベル 0/1 は大小無視）
 */
export declare function passwordSubstituteDes(userIdEbcdic: Uint8Array, passwordEbcdic: Uint8Array, clientSeed: Uint8Array, serverSeed: Uint8Array): Uint8Array;
//# sourceMappingURL=password.d.ts.map