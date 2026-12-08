/** ユーザー ID の最大長（IBM i のプロファイル名） */
export declare const MAX_USER_LEN = 10;
/** 資格情報の EBCDIC は CCSID 37 固定（システム CCSID と混同しない） */
export declare const CREDENTIAL_CCSID = 37;
/**
 * ユーザー ID を CCSID 37 の 10 バイトにする（0x40 詰め・大文字化）。
 * 要求の CP 0x1104 に載せる形式。パスワードレベルに関わらずこれを使う。
 */
export declare function userIdEbcdic37(user: string): Uint8Array;
/** パスワードの最大長（レベル 0/1 の DES 経路。10 文字上限） */
export declare const MAX_DES_PASSWORD_LEN = 10;
/**
 * パスワードを CCSID 37 の 10 バイトにする（0x40 詰め・**大文字化**）。
 * パスワードレベル 0/1（DES 経路）のハッシュ入力に使う形式。
 *
 * **大文字化する**——レベル 0/1 のパスワードは大小文字を区別しない
 * （レベル >= 2 の `passwordUnicode` が大文字化しないのと対照的）。
 */
export declare function passwordEbcdic37(password: string): Uint8Array;
/**
 * ユーザー ID を UTF-16BE 20 バイトにする（空白詰め・大文字化）。
 * パスワードレベル >= 2 のハッシュ入力に使う形式。
 */
export declare function userIdUnicode(user: string): Uint8Array;
/**
 * パスワードを UTF-16BE にする（詰めなし）。
 * パスワードレベル >= 2 のハッシュ入力に使う形式。
 *
 * **大文字化しない**——レベル >= 2 のパスワードは大小文字を区別する。
 */
export declare function passwordUnicode(password: string): Uint8Array;
/**
 * ジョブ名パラメータ（CP 0x111f）を読む。`832122/QUSER/QZDASOINIT` の形。
 *
 * 先頭 4 バイトは長さ等の前置きで、そのあとが CCSID 37 の文字列。
 * signon サーバーと汎用サーバー（database 等）で**同じ形**なので共有する。
 */
export declare function decodeJobName(value: Uint8Array | undefined): string | undefined;
/**
 * **ホストサーバーの認証（サインオン・各サーバーの開始）の置換値**。ACS に同梱の jt400 `AS400ImplRemote` と同じ分岐
 * （`20260921-hostserver-password-levels`。~~レベル 2 以上は一律 SHA-1・数字始まりもそのまま~~）:
 * - 0 / 1: **数字で始まるパスワードは頭に `Q`**（`Character.isDigit`）。10 文字まで。大文字の CCSID 37 で DES
 * - 2 / 3: 空と `*` で始まるものは不可。末尾の U+0000・U+0020・U+3000 を落として SHA-1
 * - 4: 空と `*` で始まるものは不可。**落とさずに** PBKDF2＋SHA-512（64 バイト。要求の暗号化種別は 7）
 */
export declare function hostServerPasswordSubstitute(passwordLevel: number, user: string, password: string, clientSeed: Uint8Array, serverSeed: Uint8Array): Promise<Uint8Array>;
//# sourceMappingURL=credentials.d.ts.map