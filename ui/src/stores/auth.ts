import { reactive } from "vue";
import { NativeApi } from "../native/api.js";

const api = new NativeApi();

export interface AuthUser {
  username: string;
  role: "admin" | "user";
}

/** 認証状態。enabled=false（ローカル無認証）なら常に許可扱い。 */
export const authStore = reactive({
  loaded: false,
  enabled: false,
  user: undefined as AuthUser | undefined,
  /** API トークンを発行済みか（値は保持しない。UI の状態表示用） */
  hasToken: false,

  /** サーバーに認証要否と現在ユーザーを問い合わせる */
  async refresh(): Promise<void> {
    try {
      const access = await api.access();
      this.enabled = access.mode === "accounts";
      this.user = access.user?.id ? {
        username: access.user.id,
        role: access.user.role === "administrator" ? "admin" : "user"
      } : undefined;
      this.hasToken = false;
    } catch {
      // 接続失敗を無認証モードと扱うと、保存設定や本文へ進む導線が開いてしまう。
      this.enabled = true;
      this.user = undefined;
      this.hasToken = false;
    }
    this.loaded = true;
  },

  /** ログイン。成功で user を設定し true を返す */
  async login(username: string, password: string): Promise<boolean> {
    try {
      await api.signIn(username, password);
      await this.refresh();
      return this.user !== undefined;
    } catch {
      this.user = undefined;
      return false;
    }
  },

  async logout(): Promise<void> {
    try { await api.signOut(); }
    finally { this.user = undefined; this.hasToken = false; }
  },

  /** ログイン画面を出すべきか（認証有効かつ未ログイン） */
  get needsLogin(): boolean {
    return this.enabled && !this.user;
  },

  get isAdmin(): boolean {
    return this.user?.role === "admin";
  }
});
