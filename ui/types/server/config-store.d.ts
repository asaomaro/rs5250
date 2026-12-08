import { z } from "zod";
import { type AuthUser } from "./auth.js";
import type { SecretCrypto } from "./secret-crypto.js";
import { type AnySession, type ConfigSource, type PublicSession, type PublicSystem, type ServiceDef, type System } from "./config-types.js";
import { type Warn } from "./config-migrate.js";
export interface StoreData {
    systems: System[];
    sessions: AnySession[];
}
export declare abstract class ConfigStore {
    protected readonly crypto?: SecretCrypto | undefined;
    protected readonly systems: Map<string, {
        id: string;
        name: string;
        host: string;
        port?: number | undefined;
        tls?: boolean | undefined;
        ccsid?: number | undefined;
        katakanaVariant?: "katakana" | "katakana-ex" | undefined;
        spoolCcsid?: number | undefined;
        ifsPath?: string | undefined;
        sqlInitial?: string | undefined;
        color?: number | undefined;
        owner?: string | undefined;
        signon?: {
            user: string;
            passwordEnv?: string | undefined;
            passwordEnc?: string | undefined;
        } | undefined;
    }>;
    protected readonly sessions: Map<string, AnySession>;
    private path;
    abstract readonly source: ConfigSource;
    /** この保管場所のセッションスキーマ（信頼境界の 1 層目を型で表す） */
    protected abstract get sessionSchema(): z.ZodType<AnySession>;
    constructor(data?: StoreData, crypto?: SecretCrypto | undefined);
    /** 保存できるか（ファイル由来のときのみ編集を永続化できる） */
    get persistable(): boolean;
    protected setPath(p: string): void;
    /**
     * 参照の整合性を確認する。セッションが**ファイル外**のシステムを指していたら起動を止める。
     * 移行後の不整合を黙認すると、接続時になって初めて分かることになる。
     */
    protected assertIntegrity(): void;
    /**
     * **関連付けるプリンターセッションの参照の検査**（`20260921-associated-printer-session`）。`system` と同じく**同じファイルの中だけ**を指し、
     * 指した先はプリンターで、個人設定なら**同じ持ち主**のもの（他人のプリンターを起こさせない）
     */
    private assertAssociatedPrinter;
    getSystem(id: string): System;
    getSession(id: string): AnySession;
    /** 認可（保管場所ごとに異なる）。派生で実装する */
    abstract assertAccess(owner: string | undefined, user: AuthUser | undefined): void;
    /**
     * @param opts.includeSignon 自動サインオンの**ユーザー名**を含める（編集フォームのプレフィル用）。
     *   パスワードは決して返さない。既定 false——MCP など機械向けの一覧に内部の値を渡さないため。
     */
    listSystems(user: AuthUser | undefined, opts?: {
        includeSignon?: boolean;
    }): PublicSystem[];
    listSessions(user: AuthUser | undefined, opts?: {
        includeTrusted?: boolean;
    }): PublicSession[];
    /**
     * **サービス定義の名札だけ**を返す（`20260801-services-pane`）。
     *
     * `listSessions` とは**別の口**にしてある——あちらの認可規則は緩めない。
     * ここが返すのは名前・種別・意図のフラグだけで、ホストもパスも装置名も入らない。
     */
    listServiceDefs(user: AuthUser | undefined): ServiceDef[];
    /** サービスの名札を見せてよいか。既定は通常の可視性と同じ（個人設定は所有者だけ） */
    protected canSeeService(owner: string | undefined, user: AuthUser | undefined): boolean;
    protected canSee(owner: string | undefined, user: AuthUser | undefined): boolean;
    protected ownerOf(s: AnySession): string | undefined;
    /**
     * API 露出用のシステム。**資格情報を返さない**（user 名も暗号文も出さない）。
     * システムは資格情報の集約点なので、ここが緩むと一発で漏れる。
     */
    protected publicSystem(s: System, opts?: {
        includeSignon?: boolean;
    }): PublicSystem;
    /** API 露出用のセッション。**printer 出力を返さない**（信頼設定） */
    protected publicSession(s: AnySession, opts?: {
        includeTrusted?: boolean;
    }): PublicSession;
    addSystem(raw: unknown, user: AuthUser | undefined): PublicSystem;
    updateSystem(id: string, raw: unknown, user: AuthUser | undefined): PublicSystem;
    removeSystem(id: string, user: AuthUser | undefined): void;
    addSession(raw: unknown, user: AuthUser | undefined): PublicSession;
    updateSession(id: string, raw: unknown, user: AuthUser | undefined): PublicSession;
    removeSession(id: string, user: AuthUser | undefined): void;
    /**
     * **関連付けられているプリンターの設定を消さない・プリンターでなくさない**（`removeSystem` の「子が残っていると参照が壊れる」と同じ考え方。
     * `20260921-associated-printer-session` の節目 10 の独立点検 C-M2）。消すと、次の起動の `assertIntegrity` が `CONFIG_ERROR` で起動を止める——
     * サーバー設定のファイルなら全員の、個人設定なら全利用者の起動を、画面の 1 操作で止められた。先に表示側の関連付けを外させる
     */
    private assertNotAssociated;
    /**
     * 入力の検証。**このストアのセッションスキーマを使う**——個人設定に printer を送ると
     * ここで落ちる（`.strict()`）。信頼境界の 1 層目。
     */
    private parseSessionInput;
    protected newSystemId(name: string): string;
    protected newSessionId(name: string): string;
    /** パスワードを暗号化する（平文は保存しない） */
    encryptPassword(plain: string): string;
    get secretCrypto(): SecretCrypto | undefined;
    /** 原子的に保存（tmp→rename）。**CRUD からの明示呼び出しのみ** */
    save(): Promise<void>;
}
/** サーバー設定（profiles.json）。admin 専用。printer 出力を持てる */
export declare class ServerConfigStore extends ConfigStore {
    readonly source: "server";
    protected get sessionSchema(): z.ZodType<AnySession>;
    assertAccess(_owner: string | undefined, user: AuthUser | undefined): void;
    /**
     * **サービスの名札は admin でなくても読める**（利用者の判断: 見るだけは許す）。
     *
     * 設定そのもの（`assertAccess`）は admin だけのままである——ここで見えるのは
     * 名前・種別・意図のフラグだけで、ホストもパスも装置名も含まない（`ServiceDef`）。
     * 動いているかどうかは、帳票が来ない理由を知るのに要る。
     */
    protected canSeeService(): boolean;
    /**
     * **既定パス用。ファイルが無ければ空で始める**（`20260801-server-config-bootstrap`）。
     *
     * 個人設定（`PersonalConfigStore.fromFile`）が元からこう振る舞う。サーバー設定だけが
     * 取り残されていて、**ファイルが無いと `persistable` が false**——その結果
     * `canEditServer` も false になり、**画面から「サーバー設定」を選べなかった**。
     * ファイルを作らないと作れず、画面から作らないとファイルができない、という鶏と卵。
     *
     * **`--profiles` で明示指定されたときは使わない。** あちらは無ければエラーにする
     * ——打ち間違えたパスで黙って空の設定が立ち上がると、既存の設定が消えたように見える。
     */
    static fromFileOrEmpty(path: string, crypto?: SecretCrypto, warn?: Warn): ServerConfigStore;
    static fromFile(path: string, crypto?: SecretCrypto, warn?: Warn): ServerConfigStore;
}
/** 個人設定（connections.json）。所有者のみ。**printer 出力を持てない** */
export declare class PersonalConfigStore extends ConfigStore {
    readonly source: "personal";
    protected get sessionSchema(): z.ZodType<AnySession>;
    assertAccess(owner: string | undefined, user: AuthUser | undefined): void;
    static fromFile(path: string, crypto?: SecretCrypto, warn?: Warn): PersonalConfigStore;
}
//# sourceMappingURL=config-store.d.ts.map