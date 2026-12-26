import { reactive } from "vue";
import { NativeApi } from "../native/api.js";

const api = new NativeApi();
let generation = 0;
let signingIn: Promise<void> | undefined;
let signingOut: Promise<void> | undefined;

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
  /** 直近のログイン失敗理由（サーバーの日本語エラー等を保持） */
  lastError: "",

  /** 保存設定・タブは、この認証境界が替わる前の内容を次の利用者へ持ち越さない */
  get identity(): string {
    return !this.loaded ? "unverified" : !this.enabled ? "local" : this.user ? JSON.stringify([this.user.username, this.user.role]) : "guest";
  },

  /** サーバーに認証要否と現在ユーザーを問い合わせる */
  async refresh(): Promise<void> {
    if (signingIn || signingOut) return;
    await readAccess(++generation);
  },

  /** ログインの完了は同じ認証世代に限って適用する */
  async login(username: string, password: string): Promise<boolean> {
    if (signingIn || signingOut) return false;
    const current = ++generation;
    this.lastError = "";
    const request = api.signIn(username, password);
    signingIn = request;
    try {
      await request;
      if (current !== generation) return false;
      await readAccess(current);
      return current === generation && this.user !== undefined;
    } catch (err) {
      if (current === generation) {
        this.user = undefined;
        this.lastError = err instanceof Error && err.message ? err.message : "ログインに失敗しました";
      }
      return false;
    } finally { if (signingIn === request) signingIn = undefined; }
  },

  async logout(): Promise<void> {
    if (signingOut) return signingOut;
    const current = ++generation;
    const previous = signingIn;
    // 入力・本文・popoverはHTTPの終了を待たずに退役する。
    this.user = undefined; this.hasToken = false; this.lastError = "";
    const request = (async () => {
      // 進行中のsigninが発行したCookieも閉じる。新しいsigninはlogout中に開始しない。
      await previous?.catch(() => {});
      await api.signOut();
    })();
    signingOut = request;
    try { await request; }
    finally {
      if (current === generation) { this.user = undefined; this.hasToken = false; }
      if (signingOut === request) signingOut = undefined;
    }
  },

  /** ログイン画面を出すべきか（認証有効かつ未ログイン） */
  get needsLogin(): boolean {
    return this.enabled && !this.user;
  },

  get isAdmin(): boolean {
    return this.user?.role === "admin";
  }
});

/** 取得開始時の世代だけが認証状態を公開できる。古い成功だけでなく古い失敗も捨てる。 */
async function readAccess(current: number): Promise<void> {
  try {
    const access = await api.access();
    if (current !== generation) return;
    authStore.enabled = access.mode === "accounts";
    authStore.user = access.user?.id ? {
      username: access.user.id,
      role: access.user.role === "administrator" ? "admin" : "user"
    } : undefined;
    authStore.hasToken = Boolean(access.has_bearer);
  } catch {
    if (current !== generation) return;
    // 取得失敗を無認証モードとみなさず、確認できるまで閉じる。
    authStore.enabled = true; authStore.user = undefined; authStore.hasToken = false;
  }
  authStore.loaded = true;
}
