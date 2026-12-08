export declare class SecretCrypto {
    private readonly key;
    private constructor();
    /**
     * 環境変数から master key を読む。未設定なら undefined（＝暗号化機能オフ）。
     * 設定はあるが長さ不正なら throw（黙って弱い鍵にしない）。
     */
    static fromEnv(envName?: string, env?: NodeJS.ProcessEnv): SecretCrypto | undefined;
    /**
     * 単一利用者（Electron 等・非マルチユーザー）向け: master key が無ければ生成して keyFile（既定 .env）に
     * 保存し、その場でも使えるよう process.env にも載せる。既に env / keyFile にあればそれを使う。
     * generated=true のとき新規生成した（呼び出し側でログ・注意喚起に使う）。
     */
    static fromEnvOrCreate(envName?: string, keyFile?: string, env?: NodeJS.ProcessEnv): {
        crypto: SecretCrypto;
        generated: boolean;
    };
    /** 平文 → `v1:iv:tag:ct`（base64 連結） */
    encrypt(plain: string): string;
    /** `v1:iv:tag:ct` → 平文。バージョン不一致・改ざん・鍵不一致は throw */
    decrypt(blob: string): string;
}
//# sourceMappingURL=secret-crypto.d.ts.map