<script setup lang="ts">
import { onMounted, ref } from "vue";
import { authStore } from "../stores/auth.js";
import { NativeApi } from "../native/api.js";

/**
 * アカウント（ヘッダーのユーザー名から開く）。API トークンの発行とログアウト。
 *
 * トークンは**ユーザーの資格情報**であり接続設定に紐づかない（1 本でそのユーザーができること全部に
 * アクセスできる）。だから接続の編集画面ではなくここに置く——編集画面に置くと「この接続用のトークン」
 * と誤解され、接続を編集しに来ただけの人が既存トークンを失効させる事故も起きる。
 */
defineEmits<{ (e: "close"): void }>();

/** 発行直後だけ保持する平文。閉じると二度と表示できない（サーバーもハッシュしか持たない） */
const issued = ref("");
const busy = ref(false);
const error = ref("");
const copied = ref(false);
const serverVersion = ref("");

const newPassword = ref("");
const pwBusy = ref(false);
const pwError = ref("");
const pwSuccess = ref("");

onMounted(() => {
  void authStore.refresh();
  void new NativeApi()
    .version()
    .then((v) => {
      serverVersion.value = `${v.name} v${v.version}`;
    })
    .catch(() => {});
});

async function issue(): Promise<void> {
  const identity = authStore.identity;
  busy.value = true;
  error.value = "";
  try {
    const res = await fetch("/api/me/token", { method: "POST", credentials: "same-origin" });
    const body = (await res.json().catch(() => ({}))) as { bearer?: string; token?: string; error?: string };
    if (authStore.identity !== identity) return;
    const token = body.bearer ?? body.token;
    if (!res.ok || !token) throw new Error(body.error ?? `HTTP ${res.status}`);
    issued.value = token;
    authStore.hasToken = true;
  } catch (e) {
    if (authStore.identity !== identity) return;
    error.value = e instanceof Error ? e.message : String(e);
  } finally {
    busy.value = false;
  }
}

async function revoke(): Promise<void> {
  const identity = authStore.identity;
  busy.value = true;
  error.value = "";
  try {
    const res = await fetch("/api/me/token", { method: "DELETE", credentials: "same-origin" });
    if (!res.ok && res.status !== 204) {
      const body = (await res.json().catch(() => ({}))) as { error?: string };
      if (authStore.identity !== identity) return;
      throw new Error(body.error ?? `HTTP ${res.status}`);
    }
    if (authStore.identity !== identity) return;
    issued.value = "";
    authStore.hasToken = false;
  } catch (e) {
    if (authStore.identity !== identity) return;
    error.value = e instanceof Error ? e.message : String(e);
  } finally {
    busy.value = false;
  }
}

async function copy(): Promise<void> {
  try {
    await navigator.clipboard.writeText(issued.value);
    copied.value = true;
  } catch {
    /* クリップボード不可環境では無視 */
  }
}

async function changePassword(): Promise<void> {
  pwError.value = "";
  pwSuccess.value = "";
  if (newPassword.value.length < 15) {
    pwError.value = "パスワードは 15 文字以上で入力してください";
    return;
  }
  const identity = authStore.identity;
  pwBusy.value = true;
  try {
    const res = await fetch("/api/me/password", {
      method: "PUT",
      credentials: "same-origin",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ password: newPassword.value })
    });
    if (!res.ok && res.status !== 204) {
      const body = (await res.json().catch(() => ({}))) as { error?: string; code?: string };
      if (authStore.identity !== identity) return;
      throw new Error(body.error ?? body.code ?? `HTTP ${res.status}`);
    }
    if (authStore.identity !== identity) return;
    newPassword.value = "";
    issued.value = "";
    pwSuccess.value = "パスワードを変更しました";
    await authStore.refresh();
  } catch (e) {
    if (authStore.identity !== identity) return;
    pwError.value = e instanceof Error ? e.message : String(e);
  } finally {
    pwBusy.value = false;
  }
}

async function logout(): Promise<void> {
  error.value = "";
  try {
    await authStore.logout();
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e);
  }
}
</script>

<template>
  <div class="backdrop" @click="$emit('close')">
    <div class="account" role="dialog" aria-label="アカウント" @click.stop>
      <div class="head">
        <b>{{ authStore.user?.username }}</b>
        <span class="role">{{ authStore.isAdmin ? "管理者" : "一般ユーザー" }}</span>
      </div>

      <section class="token">
        <div class="title">
          API トークン<small>（MCP / 自動化用）</small>
        </div>
        <p class="state">状態: {{ authStore.hasToken ? "発行済み" : "未発行" }}</p>
        <!-- 失効の警告は発行「前」に出す。押した後では設定済みクライアントが既に止まっている -->
        <p class="warn">⚠ 発行すると、以前のトークンは使えなくなります（1 ユーザー 1 本）。</p>
        <div class="token-actions">
          <button class="ghost" :disabled="busy" @click="issue">
            {{ busy ? "処理中…" : authStore.hasToken ? "再発行する" : "発行する" }}
          </button>
          <button v-if="authStore.hasToken" class="ghost" :disabled="busy" @click="revoke">
            失効する
          </button>
        </div>

        <div v-if="issued" class="issued">
          <p class="once">この画面を閉じると二度と表示できません。今すぐコピーしてください。</p>
          <code class="value">{{ issued }}</code>
          <button class="ghost" @click="copy">{{ copied ? "コピーしました" : "コピー" }}</button>
          <p class="hint">
            MCP クライアントの設定に <code>Authorization: Bearer &lt;token&gt;</code> として設定します。
          </p>
        </div>
        <p v-if="error" class="err" role="alert">{{ error }}</p>
      </section>

      <section class="password">
        <div class="title">パスワード変更</div>
        <form class="pw-form" @submit.prevent="changePassword">
          <input
            v-model="newPassword"
            type="password"
            minlength="15"
            placeholder="新しいパスワード（15文字以上）"
            autocomplete="new-password"
            required
          />
          <button class="ghost" type="submit" :disabled="pwBusy">
            {{ pwBusy ? "変更中…" : "パスワードを変更" }}
          </button>
        </form>
        <p v-if="pwSuccess" class="ok" role="status">{{ pwSuccess }}</p>
        <p v-if="pwError" class="err" role="alert">{{ pwError }}</p>
      </section>

      <div class="foot">
        <span v-if="serverVersion" class="ver">{{ serverVersion }}</span>
        <button class="ghost" @click="logout">ログアウト</button>
      </div>
    </div>
  </div>
</template>

<style scoped>
.backdrop {
  position: fixed;
  inset: 0;
  background: rgba(0, 0, 0, 0.3);
  display: flex;
  align-items: flex-start;
  justify-content: flex-end;
  z-index: 50;
}
.account {
  margin: 40px 12px 0 0;
  width: min(420px, calc(100vw - 24px));
  background: var(--bg);
  color: var(--fg);
  border: 1px solid var(--border);
  border-radius: 8px;
  box-shadow: 0 8px 24px rgba(0, 0, 0, 0.25);
  padding: 12px;
  display: flex;
  flex-direction: column;
  gap: 12px;
}
.head {
  display: flex;
  align-items: baseline;
  gap: 8px;
  border-bottom: 1px solid var(--border);
  padding-bottom: 8px;
}
.role {
  color: var(--muted);
  font-size: 12px;
}
.title {
  font-weight: 600;
}
.title small {
  color: var(--muted);
  font-weight: 400;
}
.state,
.warn,
.hint,
.once {
  margin: 4px 0;
  font-size: 12px;
}
.state {
  color: var(--muted);
}
.warn {
  color: var(--t-amber, #b8860b);
}
.issued {
  margin-top: 8px;
  padding: 8px;
  border: 1px dashed var(--border);
  border-radius: 6px;
}
.once {
  color: var(--t-amber, #b8860b);
}
.value {
  display: block;
  word-break: break-all;
  font-size: 12px;
  margin: 6px 0;
}
.hint {
  color: var(--muted);
}
.err {
  color: var(--t-red, #c00);
  font-size: 12px;
}
.token-actions {
  display: flex;
  gap: 8px;
}
.password {
  border-top: 1px solid var(--border);
  padding-top: 8px;
}
.pw-form {
  display: flex;
  gap: 6px;
  margin-top: 6px;
}
.pw-form input {
  flex: 1 1 auto;
  min-width: 0;
  padding: 4px 8px;
  font-size: 12px;
  border: 1px solid var(--border);
  border-radius: 5px;
  background: var(--bg);
  color: var(--fg);
}
.ok {
  color: var(--t-green, #2e7d32);
  font-size: 12px;
  margin: 4px 0 0;
}
.foot {
  border-top: 1px solid var(--border);
  padding-top: 8px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}
.ver {
  color: var(--muted);
  font-size: 11px;
  font-family: var(--mono);
}
</style>
