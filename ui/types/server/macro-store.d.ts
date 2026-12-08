import { type AuthUser } from "./auth.js";
import type { SecretCrypto } from "./secret-crypto.js";
import { type MacroRecord, type MacroSecretRef, type PublicMacro } from "./macro-types.js";
export declare class MacroStore {
    private readonly crypto?;
    private readonly macros;
    private path;
    constructor(macros?: MacroRecord[], crypto?: SecretCrypto | undefined);
    /**
     * ファイルから読む。**未作成は空で開始する**（個人資産は起動時に無くて当然。
     * `PersonalConfigStore.fromFile` と同じ扱い）。壊れた JSON は起動を止める——
     * 黙って空で開くと、既存マクロがあるのに「消えた」ように見えたうえで上書きしてしまう。
     */
    static fromFile(path: string, crypto?: SecretCrypto): MacroStore;
    /** 保存できるか（ファイル由来のときのみ永続化できる） */
    get persistable(): boolean;
    /** 秘密を保存できるか。鍵が無ければ「毎回入力する」しか選べない（spec D5・エッジケース） */
    get canStoreSecrets(): boolean;
    /** 所有者チェック込みで 1 件引く。**ws の秘密解決もこれを通る**（`assertOwner` を迂回させない） */
    get(id: string, user: AuthUser | undefined): MacroRecord;
    list(user: AuthUser | undefined): PublicMacro[];
    private canSee;
    /**
     * 新規作成。`plainSecrets` は**ここで暗号化して捨てる**（平文は保存しない）。
     * 鍵が無いのに秘密を保存しようとしたら拒否する——黙って平文で持つ経路を作らないため
     * （`ConfigStore.encryptPassword` と同じ方針）。
     */
    create(raw: unknown, user: AuthUser | undefined, now: number): PublicMacro;
    /** 改名のみ。ステップの部分更新は行わない（差し替えは記録し直す＝秘密の入れ替え経路を作らない） */
    rename(id: string, raw: unknown, user: AuthUser | undefined, now: number): PublicMacro;
    /** 削除。**秘密も一緒に消える**（孤児を作らないのが本体をサーバーに置いた理由。spec D7） */
    remove(id: string, user: AuthUser | undefined): void;
    /**
     * `secretRef` を平文に解決する（spec D11）。所有者を検証してから復号する。
     *
     * **解決できないときは必ず throw する**——空文字にフォールバックすると、ホストには
     * 「パスワード欄が空のまま」送られ、サインオン失敗や無効ユーザー扱いになって
     * 原因が分からなくなる。呼び出し側（ws-handler）はキー送信自体を拒否する。
     */
    resolveSecret(ref: MacroSecretRef, user: AuthUser | undefined): string;
    /** 原子的に保存（tmp→rename）。**CRUD からの明示呼び出しのみ**（`ConfigStore.save` と同じ方針） */
    save(): Promise<void>;
}
/**
 * API 露出用に落とし込む。**`secretEnc` を持ち出さない**——暗号文であっても外に出すと
 * オフライン解析の的が増えるうえ、既存の
 * 「パスワードは形式を問わず決して返さない」（`config-types.ts` の `PublicSystem`）が破れる。
 * 秘密が入る欄の**位置だけ**を返し、クライアントはそれで `secretRef` を組み立てる。
 */
export declare function toPublic(m: MacroRecord): PublicMacro;
//# sourceMappingURL=macro-store.d.ts.map