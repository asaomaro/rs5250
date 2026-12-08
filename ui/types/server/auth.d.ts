import { z } from "zod";
import type { Context, Hono, MiddlewareHandler } from "hono";
/**
 * 認証・per-user 分離（PR 1）。Node 標準 crypto のみで完結（新規依存なし）。
 * - パスワード: scrypt（salt 付き）。トークン: sha256。比較は timingSafeEqual。
 * - ブラウザは Cookie セッション（in-memory・httpOnly）、MCP/自動化は API トークン（Bearer）。
 * - 認証 OFF 時は user=undefined で全通過（後方互換）。
 */
export type Role = "admin" | "user";
export interface AuthUser {
    username: string;
    role: Role;
}
/** パスワード → `saltHex:hashHex`（scrypt） */
export declare function hashPassword(pw: string): string;
/** タイミング安全にパスワードを検証する */
export declare function verifyPasswordHash(pw: string, stored: string): boolean;
/** API トークン → sha256 hex（users.json には tokenHashes として保存） */
export declare function hashToken(token: string): string;
declare const userRecordSchema: z.ZodObject<{
    username: z.ZodString;
    role: z.ZodEnum<{
        user: "user";
        admin: "admin";
    }>;
    passwordHash: z.ZodString;
    tokenHashes: z.ZodOptional<z.ZodArray<z.ZodString>>;
}, z.core.$strip>;
export type UserRecord = z.infer<typeof userRecordSchema>;
/** API 露出用のユーザー（ハッシュを含まない） */
export interface PublicUser {
    username: string;
    role: Role;
    tokenCount: number;
}
export declare class UserStore {
    private readonly byName;
    private path;
    constructor(users: UserRecord[]);
    static fromFile(path: string): UserStore;
    /** API 露出用の一覧（ハッシュなし） */
    listPublic(): PublicUser[];
    has(username: string): boolean;
    /** ユーザーを追加（存在すれば FORBIDDEN）。password は平文（内部で scrypt ハッシュ） */
    add(username: string, password: string, role: Role): void;
    /** role / password を更新 */
    update(username: string, changes: {
        role?: Role;
        password?: string;
    }): void;
    remove(username: string): void;
    /**
     * 新しい API トークンを発行し、ハッシュを保存して**平文を 1 回だけ返す**。
     *
     * 追加ではなく**置き換え**る（1 ユーザー 1 トークン）。追加方式だと有効なトークンが増え続け、
     * 漏洩しても「どれを消すか」を特定できず全消しするしかなくなるため。
     * 再発行＝以前のトークンは即座に失効する。
     *
     * スキーマは配列のまま（既存 users.json に複数入っていても読めるようにする。読み込みは
     * 複数を受け付け、発行時に 1 本へ収束させる）。
     */
    issueToken(username: string): string;
    /** そのユーザーが API トークンを発行済みか（UI の状態表示用。値は返さない） */
    hasToken(username: string): boolean;
    /** users.json へ原子的に保存（tmp→rename）。fromFile 由来のときのみ */
    save(): Promise<void>;
    /** username/password を検証して AuthUser を返す（失敗は undefined） */
    verifyPassword(username: string, password: string): AuthUser | undefined;
    /** API トークンからユーザーを引く（sha256 を timingSafe 比較） */
    findByToken(token: string): AuthUser | undefined;
    get size(): number;
}
/** Cookie セッション（in-memory・失効可能）。sid は 256bit 乱数。 */
export declare class SessionStore {
    private readonly ttlMs;
    private readonly now;
    private readonly sessions;
    constructor(ttlMs?: number, now?: () => number);
    create(user: AuthUser): string;
    get(sid: string): AuthUser | undefined;
    destroy(sid: string): void;
}
/** 認証コンテキスト（app に渡す）。enabled=false なら無認証（後方互換）。 */
export interface AuthContext {
    enabled: boolean;
    users: UserStore;
    sessions: SessionStore;
    /** Cookie に Secure を付けるか（TLS 配信時 true） */
    cookieSecure?: boolean;
}
/**
 * 資源の所有者チェック。認証 OFF（user 未定義）なら許可、admin なら許可、
 * owner 一致なら許可、それ以外は FORBIDDEN。
 */
export declare function assertOwner(owner: string | undefined, user: AuthUser | undefined): void;
/**
 * サーバー設定（profiles）へのアクセス可否。認証オフ=全通過 / admin=許可 / 一般ユーザー=FORBIDDEN。
 * profiles は信頼設定（サーバーのパス書込・lp 実行・資格情報）の置き場なので、一般ユーザーには
 * 参照も利用もさせない。一覧から隠すだけ（obscurity）にせず、名指しの解決もここで塞ぐ。
 */
export declare function assertProfileAccess(user: AuthUser | undefined): void;
/** hono の Variables 型（c.get("user") で認証ユーザーを取れる） */
export type AuthVars = {
    user?: AuthUser;
};
/** リクエストから認証ユーザーを解決する（Bearer トークン優先、次に Cookie セッション） */
export declare function resolveUser(c: Context, auth: AuthContext): AuthUser | undefined;
/**
 * 認証ミドルウェア。enabled=false なら素通り（後方互換）。
 * /api/login・/api/me・/healthz・/api/version と静的配信は公開、それ以外の /api/*・/ws・/mcp を保護する。
 */
export declare function createAuthMiddleware(auth: AuthContext): MiddlewareHandler<{
    Variables: AuthVars;
}>;
/** admin 専用ルート用ミドルウェア（role!=="admin" は 403）。authMiddleware の後に適用する。 */
/**
 * admin 限定ガード。**認証オフは通す**——個人利用は「単一の信頼ユーザー」＝実質管理者として扱う
 * （assertOwner / assertProfileAccess と同じ「認証オフ＝全通過」の規則に揃える）。
 * 認証オフかどうかは AuthContext の有無で判定する（未指定なら常に user が無く区別できないため）。
 */
export declare function requireAdmin(authEnabled?: boolean): MiddlewareHandler<{
    Variables: AuthVars;
}>;
/** /api/login・/api/logout・/api/me を登録する */
export declare function registerAuthRoutes(app: Hono<{
    Variables: AuthVars;
}>, auth: AuthContext): void;
export {};
//# sourceMappingURL=auth.d.ts.map