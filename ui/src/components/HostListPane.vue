<script setup lang="ts">
import { ref, computed, onMounted, onUnmounted } from "vue";
import { systemsStore } from "../stores/systems.js";
import { hostCredentialsStore } from "../stores/hostCredentials.js";
import { MSG_NATIVE_UNAVAILABLE, MSG_SYSTEM_GONE } from "../composables/opMessages.js";
import {
  isHostApiCancelled,
  nativeHostApi,
  type HostActionKind,
  type HostMemberEntry
} from "../native/host-api.js";
import HostCredentialBar from "./HostCredentialBar.vue";
import LoadingBar from "./LoadingBar.vue";
import { useDelayedLoading } from "../composables/useDelayedLoading.js";
import { paneFeatureOf } from "../paneLabels.js";

/**
 * ジョブ・オブジェクト・ユーザーの一覧。
 *
 * 管理画面と同じ「特殊なタブ ID」方式で開く（`list:jobs` 等）。
 * 見える範囲は IBM i の権限が決めるため、アプリ側で追加の制限は掛けない。
 */
/**
 * `tabId`: このペインのタブ ID。
 * `active`: **いま見えているか**（`20260802-keep-pane-state`）。開いたタブは切り替えても
 * アンマウントせず `v-show` で隠すので、「マウント中＝見えている」ではなくなった。
 * 裏で働き続けてよいかの判断はこれで行う。
 * `system`: **このタブのシステム参照**（`20260802-tabs-own-system`）。要求の宛先はこれ。
 * **自分で `systemsStore` から引かない**——引き方が散ると、画面に出ているシステムと
 * 宛先が食い違う経路ができる。`PanePool` が配る値だけを使う。
 * 設定から消えたときは `undefined`（銘板はプールが出す。ここは操作させないだけでよい）。
 */
const props = defineProps<{ tabId: string; active?: boolean; system?: string }>();
/**
 * jobs | objects | users
 *
 * **必ず `paneFeatureOf` を通す**（`20260802-tabs-own-system`）。タブ ID にはシステムが付くので
 * （`list:jobs@own:s-…`）、接頭辞を剥がすだけでは `jobs@own:s-…` になり、
 * そのまま `/api/host/list/:kind` へ行って **`unknown list kind`（404）**になる。
 * 同じ理由で `PANE_LABELS` の完全一致も外れる（`paneLabels.ts` の注記）。
 */
const kind = computed(() => paneFeatureOf(props.tabId).replace(/^list:/, ""));

interface JobRow {
  name: string;
  user: string;
  number: string;
  status: string;
  type: string;
  subtype: string;
}
interface ObjectRow {
  name: string;
  library: string;
  type: string;
}
interface UserRow {
  name: string;
  isGroup: boolean;
  groupProfile: string;
  text: string;
}
type Row = JobRow | ObjectRow | UserRow;



const rows = ref<Row[]>([]);
const { visible: slowLoading, busy: loading, run } = useDelayedLoading();
const error = ref("");
/** 操作の結果。成功でもメッセージが出るため配列で持つ */
const actionResult = ref<{ ok: boolean; text: string } | undefined>();
const membersTarget = ref<{ library: string; file: string } | undefined>();
const memberRows = ref<HostMemberEntry[]>([]);

// 絞り込み
const jobUser = ref("");
const jobType = ref("*");
const objLibrary = ref("*LIBL");
const objType = ref("*ALL");
const userSelection = ref<"*ALL" | "*USER" | "*GROUP" | "*MEMBER">("*USER");
const memberGroup = ref("");
let activeController: AbortController | undefined;
let loadSeq = 0;

function cancelLoad(): void {
  activeController?.abort();
  activeController = undefined;
}

onUnmounted(() => {
  cancelLoad();
});

const title = computed(
  () => ({ jobs: "ジョブ", objects: "オブジェクト", users: "ユーザー" })[kind.value] ?? kind.value
);

async function load(preserveActionResult?: unknown): Promise<void> {
  if (!props.system) {
    error.value = MSG_SYSTEM_GONE;
    return;
  }
  let credentials;
  try {
    credentials = hostCredentialsStore.requireFor(props.system);
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e);
    return;
  }
  cancelLoad();
  const controller = new AbortController();
  activeController = controller;
  hostCredentialsStore.trackAbort(controller);
  const seq = ++loadSeq;
  error.value = "";
  if (preserveActionResult !== true) actionResult.value = undefined;
  await run(async () => {
    try {
      if (kind.value === "jobs") {
        const mappedType =
          jobType.value === "B" ? "batch" : jobType.value === "I" ? "interactive" : undefined;
        const data = await nativeHostApi.listJobs(
          props.system!,
          credentials,
          {
            ...(jobUser.value.trim() ? { user: jobUser.value.trim().toUpperCase() } : {}),
            ...(mappedType ? { job_type: mappedType } : {}),
            max_entries: 200
          },
          controller.signal
        );
        if (seq !== loadSeq) return;
        rows.value = data.entries.map((j) => ({
          name: j.name,
          user: j.user,
          number: j.number,
          status: j.status ?? "",
          type: j.job_type ?? "",
          subtype: j.subtype ?? ""
        }));
      } else if (kind.value === "objects") {
        const lib = objLibrary.value.trim().toUpperCase() || "*LIBL";
        const rawType = objType.value.trim().toUpperCase().replace(/^\*/, "");
        const data = await nativeHostApi.listObjects(
          props.system!,
          credentials,
          {
            library: lib,
            ...(rawType && rawType !== "ALL" ? { object_type: rawType } : {}),
            max_entries: 200
          },
          controller.signal
        );
        if (seq !== loadSeq) return;
        rows.value = data.entries.map((o) => ({
          name: o.name,
          library: o.library,
          type: o.object_type
        }));
      } else {
        const group = memberGroup.value.trim().toUpperCase();
        if (userSelection.value === "*MEMBER" && !group) {
          error.value = "グループ名を入力してください";
          return;
        }
        const query =
          userSelection.value === "*MEMBER"
            ? { kind: "members" as const, group, max_entries: 200 }
            : {
                kind:
                  userSelection.value === "*GROUP"
                    ? ("groups" as const)
                    : userSelection.value === "*ALL"
                      ? ("all" as const)
                      : ("users" as const),
                max_entries: 200
              };
        const data = await nativeHostApi.listUsers(
          props.system!,
          credentials,
          query,
          controller.signal
        );
        if (seq !== loadSeq) return;
        rows.value = data.entries.map((u) => ({
          name: u.profile,
          isGroup: u.kind === "group" || u.has_members,
          groupProfile: u.groups.join(", "),
          text: u.description
        }));
      }
    } catch (e) {
      if (seq !== loadSeq || isHostApiCancelled(e)) return;
      error.value = e instanceof Error ? e.message : `取得に失敗しました: ${String(e)}`;
      rows.value = [];
    } finally {
      hostCredentialsStore.untrackAbort(controller);
      if (activeController === controller) activeController = undefined;
    }
  });
}

/** ジョブ操作（Rust `POST /api/host/action`） */
async function act(action: string, target: Record<string, string>, confirmText?: string): Promise<void> {
  if (!props.system) {
    actionResult.value = { ok: false, text: MSG_SYSTEM_GONE };
    return;
  }
  const kindMap: Record<string, HostActionKind> = {
    "job-hold": "hold_job",
    "job-release": "release_job",
    "job-end": "end_job",
    "object-delete": "delete_object"
  };
  const hostAction = kindMap[action];
  if (!hostAction) {
    actionResult.value = { ok: false, text: MSG_NATIVE_UNAVAILABLE };
    return;
  }
  if (confirmText && typeof confirm === "function" && !confirm(confirmText)) return;
  let credentials;
  try {
    credentials = hostCredentialsStore.requireFor(props.system);
  } catch (e) {
    actionResult.value = { ok: false, text: e instanceof Error ? e.message : String(e) };
    return;
  }
  cancelLoad();
  const controller = new AbortController();
  activeController = controller;
  hostCredentialsStore.trackAbort(controller);
  actionResult.value = undefined;
  let succeeded = false;
  await run(async () => {
    try {
      const res =
        hostAction === "delete_object"
          ? await nativeHostApi.hostAction(
              props.system!,
              credentials,
              {
                action: "delete_object",
                object_library: target["objectLibrary"] ?? "",
                object_name: target["objectName"] ?? "",
                object_type: target["objectType"] ?? ""
              },
              controller.signal
            )
          : await nativeHostApi.hostAction(
              props.system!,
              credentials,
              {
                action: hostAction,
                job_name: target["jobName"] ?? "",
                job_user: target["jobUser"] ?? "",
                job_number: target["jobNumber"] ?? "",
                ...(hostAction === "end_job" ? { end_option: "cntrld" } : {})
              },
              controller.signal
            );
      succeeded = res.return_code === 0;
      actionResult.value = {
        ok: succeeded,
        text: succeeded
          ? `${res.command} を実行しました`
          : `${res.command} が失敗しました（戻りコード ${res.return_code}）`
      };
    } catch (e) {
      if (isHostApiCancelled(e)) return;
      actionResult.value = {
        ok: false,
        text: e instanceof Error ? e.message : `操作に失敗しました: ${String(e)}`
      };
    } finally {
      hostCredentialsStore.untrackAbort(controller);
      if (activeController === controller) activeController = undefined;
    }
  });
  if (succeeded) void load(true);
}

/** ソース/物理ファイルのメンバー一覧（Rust `POST /api/host/lists/members`） */
async function loadMembers(library: string, file: string): Promise<void> {
  if (!props.system) {
    error.value = MSG_SYSTEM_GONE;
    return;
  }
  let credentials;
  try {
    credentials = hostCredentialsStore.requireFor(props.system);
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e);
    return;
  }
  cancelLoad();
  const controller = new AbortController();
  activeController = controller;
  hostCredentialsStore.trackAbort(controller);
  error.value = "";
  membersTarget.value = { library, file };
  memberRows.value = [];
  await run(async () => {
    try {
      const res = await nativeHostApi.listMembers(
        props.system!,
        credentials,
        {
          library,
          file,
          max_entries: 500
        },
        controller.signal
      );
      memberRows.value = res.items;
    } catch (e) {
      if (isHostApiCancelled(e)) return;
      error.value = e instanceof Error ? e.message : `メンバー取得に失敗しました: ${String(e)}`;
    } finally {
      hostCredentialsStore.untrackAbort(controller);
      if (activeController === controller) activeController = undefined;
    }
  });
}

const jobRows = computed(() => rows.value as JobRow[]);
const objectRows = computed(() => rows.value as ObjectRow[]);
const userRows = computed(() => rows.value as UserRow[]);

onMounted(() => {
  if (systemsStore.systems.length === 0) void systemsStore.refresh();
});

/**
 * **このタブのシステムは生涯変わらない**（`20260802-tabs-own-system`）。
 * 以前はアプリ全体の選択値を見ていたため「切り替わったら中身を捨てる」監視が要ったが、
 * いまは切り替わりようがない——捨てるのではなく、**そもそも変わらない**。
 */
</script>

<template>
  <div class="host-list admin">
    <HostCredentialBar :system="props.system" :busy="loading" @cancel="cancelLoad" />
    <header>
      <h2>{{ title }}</h2>

      <template v-if="kind === 'jobs'">
        <label>ユーザー <input v-model="jobUser" placeholder="*ALL" size="10" /></label>
        <label>
          種別
          <select v-model="jobType">
            <option value="*">すべて</option>
            <option value="B">バッチ</option>
            <option value="I">対話</option>
          </select>
        </label>
      </template>
      <template v-else-if="kind === 'objects'">
        <label>ライブラリ <input v-model="objLibrary" size="10" /></label>
        <label>種別 <input v-model="objType" size="8" /></label>
      </template>
      <template v-else>
        <label>
          対象
          <select v-model="userSelection">
            <option value="*ALL">すべて</option>
            <option value="*USER">ユーザー</option>
            <option value="*GROUP">グループ</option>
            <option value="*MEMBER">メンバー</option>
          </select>
        </label>
        <label v-if="userSelection === '*MEMBER'">
          グループ名
          <input v-model="memberGroup" placeholder="例: QPGMR" size="10" @keyup.enter="load" />
        </label>
      </template>

      <button class="btn-primary" :disabled="loading" @click="load">{{ loading ? "取得中…" : "取得" }}</button>
    </header>
    <LoadingBar v-if="slowLoading" label="取得しています…" />

    <p v-if="error" class="error">{{ error }}</p>
    <p v-if="actionResult" :class="actionResult.ok ? 'ok' : 'error'">{{ actionResult.text }}</p>

    <!-- 縦スクロールはこの中だけ。見出し（header）と列見出し（thead）は常に見える -->
    <div class="scroll">
    <table v-if="kind === 'jobs' && jobRows.length">
      <thead>
        <tr><th>番号</th><th>ユーザー</th><th>ジョブ名</th><th>状態</th><th>種別</th><th>操作</th></tr>
      </thead>
      <tbody>
        <tr v-for="j in jobRows" :key="`${j.number}/${j.user}/${j.name}`">
          <td>{{ j.number }}</td><td>{{ j.user }}</td><td>{{ j.name }}</td>
          <td>{{ j.status }}</td><td>{{ j.type }}{{ j.subtype }}</td>
          <td class="actions">
            <button :disabled="loading" @click="act('job-hold', { jobName: j.name, jobUser: j.user, jobNumber: j.number })">保留</button>
            <button :disabled="loading" @click="act('job-release', { jobName: j.name, jobUser: j.user, jobNumber: j.number })">解放</button>
            <button
              class="danger"
              :disabled="loading"
              @click="act('job-end', { jobName: j.name, jobUser: j.user, jobNumber: j.number }, `ジョブ ${j.number}/${j.user}/${j.name} を終了しますか？`)"
            >終了</button>
          </td>
        </tr>
      </tbody>
    </table>

    <table v-else-if="kind === 'objects' && objectRows.length">
      <thead><tr><th>ライブラリ</th><th>名前</th><th>種別</th><th>操作</th></tr></thead>
      <tbody>
        <tr v-for="o in objectRows" :key="`${o.library}/${o.name}/${o.type}`">
          <td>{{ o.library }}</td><td>{{ o.name }}</td><td>{{ o.type }}</td>
          <td class="actions">
            <button
              v-if="o.type === '*FILE' || o.type === 'FILE'"
              :disabled="loading"
              @click="loadMembers(o.library, o.name)"
            >メンバー</button>
            <button
              class="danger"
              :disabled="loading"
              @click="
                act(
                  'object-delete',
                  { objectName: o.name, objectLibrary: o.library, objectType: o.type },
                  `オブジェクト ${o.library}/${o.name} (${o.type}) を削除しますか？`
                )
              "
            >削除</button>
          </td>
        </tr>
      </tbody>
    </table>

    <table v-else-if="kind === 'users' && userRows.length">
      <thead><tr><th>名前</th><th>種類</th><th>グループ</th><th>説明</th></tr></thead>
      <tbody>
        <tr v-for="u in userRows" :key="u.name">
          <td>{{ u.name }}</td>
          <td>{{ u.isGroup ? "グループ" : "ユーザー" }}</td>
          <td>{{ u.groupProfile }}</td>
          <td>{{ u.text }}</td>
        </tr>
      </tbody>
    </table>

    <p v-else-if="!loading && !error" class="empty">
      接続を選んで「取得」を押してください。表示される範囲は IBM i の権限によります。
    </p>

    <section v-if="kind === 'objects' && membersTarget" class="members-sec">
      <div class="members-head">
        <strong>{{ membersTarget.library }}/{{ membersTarget.file }} のメンバー（{{ memberRows.length }} 件）</strong>
        <button @click="membersTarget = undefined">閉じる</button>
      </div>
      <table v-if="memberRows.length">
        <thead><tr><th>メンバー</th><th>ソース種別</th><th>レコード数</th><th>最終更新</th><th>テキスト</th></tr></thead>
        <tbody>
          <tr v-for="m in memberRows" :key="m.name">
            <td>{{ m.name }}</td>
            <td>{{ m.source_type }}</td>
            <td>{{ m.records ?? "" }}</td>
            <td>{{ m.last_change }}</td>
            <td>{{ m.text }}</td>
          </tr>
        </tbody>
      </table>
      <p v-else-if="!loading" class="empty">メンバーはありません。</p>
    </section>
    </div>
  </div>
</template>

<style scoped>

/* ペイン自体はスクロールさせない。スクロールは .scroll の中だけに閉じ込め、
   その外（見出し・絞り込み）と列見出しを常に見えるようにする */
.host-list { padding: 0; height: 100%; display: flex; flex-direction: column; min-height: 0; overflow: hidden; background: var(--paper); }
.scroll { flex: 1 1 auto; min-height: 0; overflow: auto; background: var(--card); }
header { display: flex; gap: 8px 12px; align-items: center; flex-wrap: wrap; min-height: 44px; box-sizing: border-box; padding: 8px 12px; background: var(--card); border-bottom: 1px solid var(--line); flex: none; }
h2 { margin: 0; font-size: 13px; font-family: var(--mono); font-weight: 700; }
label { display: inline-flex; gap: 5px; align-items: center; font-size: 12px; color: var(--muted); }
table { border-collapse: collapse; width: 100%; }
th, td { border-bottom: 1px solid var(--line); padding: 6px 10px; text-align: left; font-size: 12.5px; }
td { font-family: var(--mono); }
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
.actions button { font-size: 11.5px; padding: 2px 8px; }
.danger { border-color: color-mix(in srgb, var(--danger) 45%, var(--line)); color: var(--danger); }
.error { color: var(--danger); padding: 6px 12px; margin: 0; font-size: 12px; }
.ok { color: var(--accent); padding: 6px 12px; margin: 0; font-size: 12px; }
.empty { color: var(--muted); text-align: center; padding: 24px 12px; }
.members-sec { margin: 12px; border: 1px solid var(--line); border-radius: var(--radius-md); padding: 10px 12px; background: var(--surface-subtle); }
.members-head { display: flex; align-items: center; justify-content: space-between; margin-bottom: 8px; font-size: 12px; }
</style>
