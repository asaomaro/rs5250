<script setup lang="ts">
import { ref, computed, watch } from "vue";
import LoadingBar from "./LoadingBar.vue";
import { useDelayedLoading } from "../composables/useDelayedLoading.js";
import { paneFeatureOf } from "../paneLabels.js";
import { authStore } from "../stores/auth.js";
import { sessionsStore } from "../stores/sessions.js";
import { workspaceStore } from "../stores/workspace.js";

/**
 * `tabId`: このペインのタブ ID。
 * `active`: **いま見えているか**（`20260802-keep-pane-state`）。開いたタブは切り替えても
 * アンマウントせず `v-show` で隠すので、「マウント中＝見えている」ではなくなった。
 * 裏で働き続けてよいかの判断はこれで行う。
 */
const props = defineProps<{ tabId: string; active?: boolean }>();
/**
 * users | sessions | logs
 *
 * 管理タブは今のところ `scoped: false` で開くのでシステムは付かない（`LauncherPane`）。
 * それでも `paneFeatureOf` を通すのは、**付いた瞬間に黙って壊れる**形を残さないため
 * ——一覧ペインが同じ書き方でそうなった（`unknown list kind: jobs@own:s-…`）。
 */
const view = computed(() => paneFeatureOf(props.tabId).replace(/^admin:/, ""));

interface PublicUser {
  username: string;
  role: "admin" | "user";
  tokenCount: number;
}
interface SessionRow {
  id: string;
  kind: string;
  owner?: string;
  host: string;
  origin: string;
  connectedAt: string;
  reservedBy?: string;
}
/**
 * **自分が開けるセッション**（`/api/sessions`。admin でも自分の分だけ）。
 *
 * 一覧そのものは admin API（全利用者）だが、**「開く」は自分のものにしか出さない**
 * ——admin が既定で他人の画面を開く導線は作らない
 * （`20260803-hllapi-bridge` で `Connect("A")` の既定を自分に限定したのと同じ判断）。
 */
interface OwnSession {
  sessionId: string;
  host?: string;
  origin?: string;
  connectedAt?: string;
  name?: string;
  viewers: number;
  reservedBy?: string;
}
interface LogRow {
  ts: number;
  actor: string;
  event: string;
  target?: string;
  result: string;
}

const users = ref<PublicUser[]>([]);
const sessions = ref<SessionRow[]>([]);
const own = ref<OwnSession[]>([]);
const ownOf = (id: string): OwnSession | undefined => own.value.find((o) => o.sessionId === id);
/**
 * 表に出す行。**自分のセッションは必ず出す**（admin の一覧が使えない環境でも）。
 * admin の一覧が取れていれば、そちらの情報（所有者・種別）で補う。
 */
const rows = computed<SessionRow[]>(() => {
  const byId = new Map(sessions.value.map((r) => [r.id, r]));
  for (const o of own.value) {
    if (!byId.has(o.sessionId)) {
      byId.set(o.sessionId, {
        id: o.sessionId,
        kind: "display",
        host: o.host ?? "-",
        origin: o.origin ?? "-",
        connectedAt: o.connectedAt ?? "",
        ...(o.reservedBy ? { reservedBy: o.reservedBy } : {})
      });
    }
  }
  return [...byId.values()];
});
const logs = ref<LogRow[]>([]);
const error = ref("");
const notice = ref("");
const issued = ref<{ username: string; token: string } | undefined>();
const resetTarget = ref<string | null>(null);
const resetPassword = ref("");

// 新規ユーザー
const nu = ref({ username: "", password: "", role: "user" as "admin" | "user" });

async function api(path: string, init?: RequestInit): Promise<Response> {
  const res = await fetch(path, { credentials: "same-origin", ...init });
  if (!res.ok) {
    const body = (await res.json().catch(() => ({}))) as { error?: string; code?: string };
    throw new Error(body.error ?? body.code ?? `HTTP ${res.status}`);
  }
  return res;
}

interface NativeAccountRow {
  id: string;
  role: "administrator" | "user" | string;
  has_bearer: boolean;
}

interface NativeTerminalRow {
  handle: string;
  id?: string;
  kind?: "terminal" | "printer" | "watch" | string;
  label?: string;
  state?: string;
  protocol?: string;
  owner?: string;
  connected_at?: number;
  reserved_by?: string | null;
}

interface NativeAuditEntry {
  timestamp_ms: number;
  actor: string;
  action: string;
  target?: string | null;
  outcome: string;
}

function mapTerminalRows(raw: unknown): SessionRow[] {
  const list: NativeTerminalRow[] = Array.isArray(raw)
    ? (raw as NativeTerminalRow[])
    : raw && typeof raw === "object" && Array.isArray((raw as { sessions?: unknown }).sessions)
      ? ((raw as { sessions: NativeTerminalRow[] }).sessions)
      : [];
  return list.map((r) => ({
    id: r.handle || r.id || "",
    kind: r.kind ?? r.protocol ?? "display",
    ...(r.owner ? { owner: r.owner } : {}),
    host: r.label ?? "-",
    origin: r.state ?? "-",
    connectedAt: typeof r.connected_at === "number" && r.connected_at > 0
      ? new Date(r.connected_at).toISOString()
      : "",
    ...(r.reserved_by ? { reservedBy: r.reserved_by } : {})
  }));
}

const { visible: loading, busy, run } = useDelayedLoading();

async function refresh(): Promise<void> {
  error.value = "";
  notice.value = "";
  await run(async () => {
  try {
    if (view.value === "users") {
      const list = (await (await api("/api/accounts")).json()) as NativeAccountRow[];
      users.value = list.map((a) => ({
        username: a.id,
        role: a.role === "administrator" ? "admin" : "user",
        tokenCount: a.has_bearer ? 1 : 0
      }));
    } else if (view.value === "sessions") {
      const ownRows = await api("/api/terminals")
        .then(async (r) => mapTerminalRows(await r.json()))
        .catch(() => [] as SessionRow[]);
      own.value = ownRows.map((r) => ({
        sessionId: r.id,
        host: r.host,
        origin: r.origin,
        connectedAt: r.connectedAt,
        ...(r.host && r.host !== "-" ? { name: r.host } : {}),
        ...(r.reservedBy ? { reservedBy: r.reservedBy } : {}),
        viewers: 1
      }));
      const adminList = await api("/api/admin/sessions")
        .then(async (r) => mapTerminalRows(await r.json()))
        .catch(() => ownRows);
      sessions.value = adminList;
    } else if (view.value === "logs") {
      const body = (await (await api("/api/admin/logs")).json()) as {
        logs?: NativeAuditEntry[];
        entries?: NativeAuditEntry[];
      };
      const items = body.logs ?? body.entries ?? [];
      logs.value = items.map((e) => ({
        ts: e.timestamp_ms,
        actor: e.actor,
        event: e.action,
        ...(e.target ? { target: e.target } : {}),
        result: e.outcome
      }));
    }
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e);
  }
  });
}

async function createUser(): Promise<void> {
  error.value = "";
  notice.value = "";
  if (nu.value.password.length < 15) {
    error.value = "パスワードは 15 文字以上で入力してください";
    return;
  }
  try {
    await api("/api/accounts", {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({
        id: nu.value.username.trim(),
        password: nu.value.password,
        role: nu.value.role === "admin" ? "administrator" : "user"
      })
    });
    nu.value = { username: "", password: "", role: "user" };
    await refresh();
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e);
  }
}
async function changeRole(username: string, role: "admin" | "user", event?: Event): Promise<void> {
  error.value = "";
  notice.value = "";
  try {
    await api(`/api/accounts/${encodeURIComponent(username)}/role`, {
      method: "PATCH",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ role: role === "admin" ? "administrator" : "user" })
    });
    await refresh();
    if (authStore.user?.username === username) await authStore.refresh();
    notice.value = `ユーザー「${username}」のロールを ${role} に変更しました`;
  } catch (e) {
    const current = users.value.find((u) => u.username === username);
    if (current && event?.target instanceof HTMLSelectElement) {
      event.target.value = current.role;
    }
    error.value = e instanceof Error ? e.message : String(e);
  }
}
function openResetPassword(username: string): void {
  error.value = "";
  notice.value = "";
  if (resetTarget.value === username) {
    resetTarget.value = null;
    resetPassword.value = "";
  } else {
    resetTarget.value = username;
    resetPassword.value = "";
  }
}
async function submitResetPassword(username: string): Promise<void> {
  error.value = "";
  notice.value = "";
  if (resetPassword.value.length < 15) {
    error.value = "パスワードは 15 文字以上で入力してください";
    return;
  }
  try {
    await api(`/api/accounts/${encodeURIComponent(username)}/password`, {
      method: "PATCH",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ password: resetPassword.value })
    });
    resetTarget.value = null;
    resetPassword.value = "";
    await refresh();
    if (authStore.user?.username === username) await authStore.refresh();
    notice.value = `ユーザー「${username}」のパスワードを再設定しました`;
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e);
  }
}
async function deleteUser(username: string): Promise<void> {
  if (typeof confirm === "function" && !confirm(`ユーザー「${username}」を削除しますか？`)) return;
  try {
    await api(`/api/accounts/${encodeURIComponent(username)}`, { method: "DELETE" });
    if (authStore.user?.username === username) {
      await authStore.refresh();
      return;
    }
    await refresh();
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e);
  }
}
async function issueToken(username: string): Promise<void> {
  try {
    const body = (await (await api(`/api/accounts/${encodeURIComponent(username)}/bearer`, { method: "POST" })).json()) as {
      bearer?: string;
      token?: string;
    };
    const token = body.bearer ?? body.token;
    if (!token) throw new Error("トークンを取得できませんでした");
    issued.value = { username, token };
    await refresh();
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e);
  }
}
async function revokeToken(username: string): Promise<void> {
  if (typeof confirm === "function" && !confirm(`ユーザー「${username}」のトークンを失効しますか？`)) return;
  error.value = "";
  notice.value = "";
  try {
    await api(`/api/accounts/${encodeURIComponent(username)}/bearer`, { method: "DELETE" });
    if (issued.value?.username === username) issued.value = undefined;
    await refresh();
    notice.value = `ユーザー「${username}」のトークンを失効しました`;
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e);
  }
}
/**
 * **既にあるセッションのタブへフォーカスする**（ネイティブモードでは WsClient による再アタッチを行わない）。
 */
function attach(id: string): void {
  error.value = "";
  notice.value = "";
  for (const g of workspaceStore.groups()) {
    for (const tab of g.tabs) {
      const s = sessionsStore.get(tab);
      const conn = s && (s.client.kind === "native" || s.client.kind === "native-printer") ? s.client.connection : undefined;
      if (tab === id || conn === id) {
        workspaceStore.setActiveTab(g.id, tab);
        workspaceStore.focus(g.id);
        workspaceStore.showLauncher = false;
        return;
      }
    }
  }
  notice.value = "このセッションは現在のワークスペースに開かれていません（ネイティブモードでは別タブからの再アタッチは非対応です）";
}

async function terminate(id: string): Promise<void> {
  try {
    const path = authStore.isAdmin || !authStore.enabled
      ? `/api/admin/sessions/${encodeURIComponent(id)}`
      : `/api/terminals/${encodeURIComponent(id)}`;
    await api(path, { method: "DELETE" });
    await refresh();
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e);
  }
}

/**
 * **`onMounted` では足りない**——同じグループ内でタブを切り替えると Vue が
 * このコンポーネントを再利用するため、mount が起きず取得されないまま空表示になる。
 * 見ている対象（view）に追従させる。
 */
watch(view, refresh, { immediate: true });
</script>

<template>
  <!-- tabindex: Alt+矢印でのペイン移動時に実フォーカスを受けられるようにする -->
  <div class="admin" tabindex="0">
    <div class="bar">
      <b>{{ view === "users" ? "ユーザー管理" : view === "sessions" ? "セッション管理" : "ログ" }}</b>
      <button class="ghost" :disabled="busy" @click="refresh">再読み込み</button>
    </div>
    <p v-if="error" class="err" role="alert">{{ error }}</p>
    <p v-if="notice" class="notice" role="status">{{ notice }}</p>
    <LoadingBar v-if="loading" />

    <!-- ユーザー管理 -->
    <div v-if="view === 'users'" class="section">
      <p v-if="issued" class="token">
        トークン発行（{{ issued.username }}）: <code>{{ issued.token }}</code>
        <small>— この画面を閉じると再表示できません</small>
      </p>
      <table>
        <thead><tr><th>ユーザー</th><th>role</th><th>トークン</th><th></th></tr></thead>
        <tbody>
          <template v-for="u in users" :key="u.username">
            <tr>
              <td>{{ u.username }}</td>
              <td>
                <select
                  class="role-select"
                  :aria-label="`${u.username} のロール`"
                  :value="u.role"
                  @change="changeRole(u.username, ($event.target as HTMLSelectElement).value as 'admin' | 'user', $event)"
                >
                  <option value="user">user</option>
                  <option value="admin">admin</option>
                </select>
              </td>
              <td>{{ u.tokenCount }}</td>
              <td class="actions">
                <button @click="openResetPassword(u.username)">パスワード再設定</button>
                <button @click="issueToken(u.username)">トークン発行</button>
                <button v-if="u.tokenCount > 0" @click="revokeToken(u.username)">トークン失効</button>
                <button class="danger" @click="deleteUser(u.username)">削除</button>
              </td>
            </tr>
            <tr v-if="resetTarget === u.username" class="reset-row">
              <td colspan="4">
                <form class="reset-form" @submit.prevent="submitResetPassword(u.username)">
                  <input
                    v-model="resetPassword"
                    type="password"
                    minlength="15"
                    placeholder="パスワード（15文字以上）"
                    autocomplete="new-password"
                    required
                  />
                  <button type="submit">更新</button>
                  <button type="button" class="ghost" @click="openResetPassword(u.username)">キャンセル</button>
                </form>
              </td>
            </tr>
          </template>
        </tbody>
      </table>
      <form class="new" @submit.prevent="createUser">
        <input v-model="nu.username" placeholder="ユーザー名" required />
        <input
          v-model="nu.password"
          type="password"
          minlength="15"
          placeholder="パスワード（15文字以上）"
          autocomplete="new-password"
          required
        />
        <select v-model="nu.role"><option value="user">user</option><option value="admin">admin</option></select>
        <button type="submit">追加</button>
      </form>
    </div>

    <!-- セッション管理 -->
    <div v-else-if="view === 'sessions'" class="section">
      <table>
        <thead>
          <tr>
            <th>種別</th><th>所有者</th><th>ホスト</th><th>由来</th><th>接続</th>
            <th title="このセッションを見ているタブの数">見ている</th><th></th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="s in rows" :key="s.id">
            <td>{{ s.kind }}</td>
            <td>{{ s.owner ?? "-" }}</td>
            <td>{{ s.host }}</td>
            <td>{{ s.origin }}</td>
            <td>{{ s.connectedAt ? new Date(s.connectedAt).toLocaleString() : "-" }}</td>
            <td>
              {{ ownOf(s.id)?.viewers ?? "-" }}
              <span v-if="ownOf(s.id)?.reservedBy || s.reservedBy" class="resv">{{ ownOf(s.id)?.reservedBy ?? s.reservedBy }} が操作中</span>
            </td>
            <td>
              <!-- **開くのは自分のものだけ**。他人の画面を開く導線は作らない -->
              <button v-if="ownOf(s.id)" @click="attach(s.id)">開く</button>
              <button class="danger" @click="terminate(s.id)">切断</button>
            </td>
          </tr>
          <tr v-if="rows.length === 0"><td colspan="7" class="empty">セッションなし</td></tr>
        </tbody>
      </table>
    </div>

    <!-- ログ -->
    <div v-else class="section">
      <table class="logs">
        <thead><tr><th>時刻</th><th>ユーザー</th><th>イベント</th><th>対象</th><th>結果</th></tr></thead>
        <tbody>
          <tr v-for="(l, i) in logs" :key="i" :class="{ err: l.result === 'error' || l.result === 'denied' }">
            <td>{{ new Date(l.ts).toLocaleTimeString() }}</td>
            <td>{{ l.actor }}</td>
            <td>{{ l.event }}</td>
            <td>{{ l.target ?? "" }}</td>
            <td>{{ l.result }}</td>
          </tr>
        </tbody>
      </table>
    </div>
  </div>
</template>

<style scoped>
/* ペイン自体はスクロールさせない。スクロールは .section の中だけに閉じ込め、
   見出し（.bar）と列見出し（thead）を常に見えるようにする */
.admin { height: 100%; overflow: hidden; padding: 0; font-size: 13px; display: flex; flex-direction: column; min-height: 0; background: var(--paper); }
.section { flex: 1 1 auto; min-height: 0; overflow: auto; background: var(--card); }
.bar { display: flex; align-items: center; gap: 10px; min-height: 44px; box-sizing: border-box; padding: 8px 12px; background: var(--card); border-bottom: 1px solid var(--line); flex: none; }
.bar b { font-family: var(--mono); }
.err { color: var(--danger); }
.notice { color: var(--accent); margin: 4px 12px; }
.role-select { padding: 2px 6px; border: 1px solid var(--line); border-radius: var(--radius-sm); background: var(--paper); color: var(--ink); font-size: 12px; }
.reset-form { display: flex; gap: 6px; align-items: center; }
.reset-form input { padding: 4px 8px; border: 1px solid var(--line); border-radius: var(--radius-sm); background: var(--paper); color: var(--ink); min-width: 220px; }
table { width: 100%; border-collapse: collapse; }
th, td { text-align: left; padding: 6px 10px; border-bottom: 1px solid var(--line); }
tbody tr:hover { background: var(--surface-hover); }
th {
  color: var(--muted);
  font-weight: 600;
  font-size: 11.5px;
  position: sticky;
  top: 0;
  z-index: 1;
  background: var(--surface-subtle);
  border-bottom: none;
  box-shadow: inset 0 -1px 0 var(--line);
}
.actions { display: flex; gap: 6px; }
button { font-size: 12px; padding: 3px 9px; border: 1px solid var(--line); border-radius: var(--radius-sm); background: var(--card); color: var(--ink); cursor: pointer; }
button.ghost { color: var(--muted); }
button.danger { border-color: color-mix(in srgb, var(--danger) 45%, var(--line)); color: var(--danger); }
.new { display: flex; gap: 6px; margin: 10px 12px; flex-wrap: wrap; }
.new input, .new select { padding: 5px 8px; border: 1px solid var(--line); border-radius: var(--radius-sm); background: var(--paper); color: var(--ink); }
.token { background: var(--accent-soft); padding: 8px 12px; margin: 8px 12px; border-radius: var(--radius-sm); }
.token code { word-break: break-all; }
.empty { color: var(--muted); text-align: center; padding: 20px; }
.logs tr.err td { color: var(--danger); }
</style>
