<script setup lang="ts">
import { ref } from "vue";
import { authStore } from "../stores/auth.js";

const username = ref("");
const password = ref("");
const error = ref("");
const busy = ref(false);

async function submit(): Promise<void> {
  error.value = "";
  busy.value = true;
  try {
    const ok = await authStore.login(username.value, password.value);
    if (!ok) error.value = (authStore as { lastError?: string }).lastError || "ユーザー名またはパスワードが違います";
    else password.value = "";
  } catch (e) {
    error.value = e instanceof Error && e.message ? e.message : "ログインに失敗しました";
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <div class="login">
    <form class="card" @submit.prevent="submit">
      <h2>サインイン</h2>
      <p v-if="error" class="err" role="alert">{{ error }}</p>
      <input v-model="username" placeholder="ユーザー名" autocomplete="username" required />
      <input v-model="password" type="password" placeholder="パスワード" autocomplete="current-password" required />
      <button type="submit" :disabled="busy">{{ busy ? "…" : "ログイン" }}</button>
    </form>
  </div>
</template>

<style scoped>
.login {
  display: grid;
  place-items: center;
  min-height: 75vh;
  padding: 24px;
  background: var(--paper);
}
.card {
  display: flex;
  flex-direction: column;
  gap: 12px;
  width: 100%;
  max-width: 340px;
  padding: 28px 24px;
  border: 1px solid var(--line);
  border-radius: 12px;
  background: var(--card);
  box-shadow: 0 8px 28px rgba(0, 0, 0, 0.12);
}
h2 {
  margin: 0 0 4px;
  font-family: var(--mono);
  font-size: 1.05rem;
}
.card input {
  padding: 8px 10px;
  border: 1px solid var(--line);
  border-radius: var(--radius-sm);
  background: var(--paper);
  color: var(--ink);
  font-size: 0.88rem;
}
.card button {
  padding: 9px 14px;
  border: 1px solid var(--accent);
  border-radius: var(--radius-sm);
  background: var(--accent);
  color: #ffffff;
  font-weight: 600;
  cursor: pointer;
}
.card button:hover:not(:disabled) {
  background: color-mix(in srgb, var(--accent) 88%, #000);
  color: #ffffff;
}
.err {
  margin: 0;
  padding: 7px 10px;
  border-radius: var(--radius-sm);
  background: var(--danger-soft);
  border: 1px solid color-mix(in srgb, var(--danger) 40%, var(--line));
  color: var(--danger);
  font-size: 12.5px;
}
</style>
