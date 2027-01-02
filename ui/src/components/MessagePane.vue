<script setup lang="ts">
/**
 * **メッセージ待ち行列。**
 *
 * 主目的は**照会メッセージへの応答**——応答しないとジョブが止まったままになる。
 * いままで `DSPMSG` の画面を操作するしか手が無かった。
 *
 * **消す操作は戻せない**ので、一覧を読んだだけでは消えない（明示的な操作にする）。
 */
import { ref, computed, onUnmounted } from "vue";
import LoadingBar from "./LoadingBar.vue";
import HostCredentialBar from "./HostCredentialBar.vue";
import { useDelayedLoading } from "../composables/useDelayedLoading.js";
import { MSG_SYSTEM_GONE } from "../composables/opMessages.js";
import { hostCredentialsStore } from "../stores/hostCredentials.js";
import {
  isHostApiCancelled,
  nativeHostApi,
  type HostActionResponse,
  type HostCredentialsInput
} from "../native/host-api.js";

const props = defineProps<{ tabId: string; active?: boolean; system?: string }>();

interface Msg {
  key: string;
  id: string | null;
  type: string | null;
  severity: number | null;
  text: string | null;
  secondLevel: string | null;
  replyStatus: string | null;
  timestamp: string | null;
  fromUser: string | null;
  fromJob: string | null;
}

const queue = ref("QSYSOPR");
const library = ref("QSYS");
const onlyInquiry = ref(false);
const messages = ref<Msg[]>([]);
const error = ref("");
const notice = ref("");
const { visible: loading, busy, run: withBusy } = useDelayedLoading();
/** 応答の入力欄（キーごと） */
const replies = ref<Record<string, string>>({});
const expanded = ref<Record<string, boolean>>({});

const canRun = computed(() => !!props.system && queue.value.trim() !== "");
let activeController: AbortController | undefined;

function cancelAll(): void {
  activeController?.abort();
  activeController = undefined;
}

onUnmounted(() => {
  cancelAll();
});

function beginRequest(): AbortController {
  cancelAll();
  const controller = new AbortController();
  activeController = controller;
  hostCredentialsStore.trackAbort(controller);
  return controller;
}

function endRequest(controller: AbortController): void {
  hostCredentialsStore.untrackAbort(controller);
  if (activeController === controller) activeController = undefined;
}

function requireCredentials(): HostCredentialsInput {
  if (!props.system) throw new Error(MSG_SYSTEM_GONE);
  return hostCredentialsStore.requireFor(props.system);
}

const resolvedLibrary = (): string => library.value.trim().toUpperCase() || "QSYS";
const resolvedQueue = (): string => queue.value.trim().toUpperCase() || "QSYSOPR";

/** ホストが返した応答を 1 行にする（失敗の理由をそのまま見せる） */
function hostMessage(r: HostActionResponse): string {
  return `${r.command} が失敗しました（戻りコード ${r.return_code}）`;
}

/**
 * 取得の中身だけ（`busy`ガード無し）。**`refresh()`と`reply()`/`remove()`/`doSend()`の
 * 全部から呼ぶ**——後者3つは自分の`withBusy`の中で読み直すため、ここでさらに
 * `busy.value`を見ると（`refresh()`が持つガード）外側の`withBusy`がまだ`busy`を
 * 立てたままで**常にfalseへ短絡し、読み直しが起きない**。
 */
async function fetchMessages(credentials: HostCredentialsInput, signal?: AbortSignal): Promise<void> {
  const res = await nativeHostApi.listMessages(
    props.system!,
    credentials,
    {
      library: resolvedLibrary(),
      queue: resolvedQueue(),
      only_inquiry: onlyInquiry.value,
      max_entries: 200
    },
    signal
  );
  const mapped: Msg[] = res.items.map((item) => {
    const ext = item as typeof item & { second_level_text?: string; reply_status?: string };
    return {
      key: item.message_key,
      id: item.message_id || null,
      type: item.message_type || null,
      severity: item.severity,
      text: item.text || null,
      secondLevel: ext.second_level_text || null,
      replyStatus: ext.reply_status || null,
      timestamp: item.timestamp || null,
      fromUser: item.from_user || null,
      fromJob: item.from_job || null
    };
  });
  messages.value = onlyInquiry.value ? mapped.filter((m) => isInquiry(m)) : mapped;
}

async function refresh(): Promise<void> {
  if (!canRun.value || busy.value) return;
  let credentials: HostCredentialsInput;
  try {
    credentials = requireCredentials();
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e);
    return;
  }
  error.value = "";
  const controller = beginRequest();
  await withBusy(async () => {
    try {
      await fetchMessages(credentials, controller.signal);
    } catch (e) {
      if (isHostApiCancelled(e)) return;
      error.value = e instanceof Error ? e.message : String(e);
    } finally {
      endRequest(controller);
    }
  });
}

async function reply(m: Msg): Promise<void> {
  const text = (replies.value[m.key] ?? "").trim();
  if (text === "" || busy.value) return;
  let credentials: HostCredentialsInput;
  try {
    credentials = requireCredentials();
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e);
    return;
  }
  error.value = "";
  notice.value = "";
  const controller = beginRequest();
  await withBusy(async () => {
    try {
      const r = await nativeHostApi.replyMessage(
        props.system!,
        credentials,
        {
          library: resolvedLibrary(),
          queue: resolvedQueue(),
          message_key_hex: m.key,
          reply: text
        },
        controller.signal
      );
      if (r.return_code === 0) {
        notice.value = "応答しました";
        delete replies.value[m.key];
        await fetchMessages(credentials, controller.signal);
      } else {
        error.value = hostMessage(r);
      }
    } catch (e) {
      if (isHostApiCancelled(e)) return;
      error.value = e instanceof Error ? e.message : String(e);
    } finally {
      endRequest(controller);
    }
  });
}

async function remove(m?: Msg): Promise<void> {
  // **戻せない操作**なので確かめる
  const what = m ? `このメッセージ（${m.id ?? m.type ?? ""}）` : `${queue.value} のメッセージ全部`;
  if (!window.confirm(`${what}を消します。戻せません。`)) return;
  let credentials: HostCredentialsInput;
  try {
    credentials = requireCredentials();
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e);
    return;
  }
  error.value = "";
  notice.value = "";
  const controller = beginRequest();
  await withBusy(async () => {
    try {
      const r = m
        ? await nativeHostApi.removeMessage(
            props.system!,
            credentials,
            { library: resolvedLibrary(), queue: resolvedQueue(), message_key_hex: m.key },
            controller.signal
          )
        : await nativeHostApi.clearMessages(
            props.system!,
            credentials,
            { library: resolvedLibrary(), queue: resolvedQueue() },
            controller.signal
          );
      if (r.return_code === 0) {
        notice.value = "消しました";
        await fetchMessages(credentials, controller.signal);
      } else {
        error.value = hostMessage(r);
      }
    } catch (e) {
      if (isHostApiCancelled(e)) return;
      error.value = e instanceof Error ? e.message : String(e);
    } finally {
      endRequest(controller);
    }
  });
}

// ---- 送信 ----
const send = ref({ text: "", toUser: "", toQueue: "", inquiry: false });
const sendOpen = ref(false);

async function doSend(): Promise<void> {
  if (send.value.text.trim() === "" || busy.value) return;
  let credentials: HostCredentialsInput;
  try {
    credentials = requireCredentials();
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e);
    return;
  }
  error.value = "";
  notice.value = "";
  const controller = beginRequest();
  await withBusy(async () => {
    try {
      const toUser = send.value.toUser.trim();
      const sendPayload = toUser
        ? {
            to_user: toUser.toUpperCase(),
            text: send.value.text,
            ...(send.value.inquiry ? { inquiry: true } : {})
          }
        : {
            library: resolvedLibrary(),
            queue: send.value.toQueue.trim().toUpperCase() || resolvedQueue(),
            text: send.value.text,
            ...(send.value.inquiry ? { inquiry: true } : {})
          };
      const r = await nativeHostApi.sendMessage(
        props.system!,
        credentials,
        sendPayload,
        controller.signal
      );
      if (r.return_code === 0) {
        notice.value = "送りました";
        send.value.text = "";
        await fetchMessages(credentials, controller.signal);
      } else {
        error.value = hostMessage(r);
      }
    } catch (e) {
      if (isHostApiCancelled(e)) return;
      error.value = e instanceof Error ? e.message : String(e);
    } finally {
      endRequest(controller);
    }
  });
}

const isInquiry = (m: Msg): boolean => m.type?.toUpperCase() === "INQUIRY";
const sevClass = (m: Msg): string => (m.severity !== null && m.severity >= 40 ? "sev-hi" : "");
</script>

<template>
  <div class="pane" :data-tab="props.tabId">
    <HostCredentialBar :system="props.system" :busy="busy" @cancel="cancelAll" />
    <LoadingBar v-if="loading" />
    <header class="form">
      <h2>メッセージ</h2>
      <label>ライブラリー <input v-model="library" size="8" placeholder="QSYS / *LIBL" /></label>
      <label>待ち行列 <input v-model="queue" size="10" placeholder="QSYSOPR" /></label>
      <label class="chk">
        <input v-model="onlyInquiry" type="checkbox" />
        <!-- 応答しないとジョブが止まったままになるので、ここだけ見たい場面が多い -->
        応答待ちだけ
      </label>
      <button class="btn-primary" :disabled="!canRun || busy" @click="refresh">読む</button>
      <button class="ghost" @click="sendOpen = !sendOpen">送る…</button>
      <button class="ghost danger" :disabled="!canRun || busy" @click="remove()">全部消す</button>
    </header>

    <div v-if="sendOpen" class="send">
      <input v-model="send.text" placeholder="本文" size="40" />
      <label>利用者 <input v-model="send.toUser" size="8" placeholder="（空なら待ち行列へ）" /></label>
      <label class="chk"><input v-model="send.inquiry" type="checkbox" /> 応答を求める</label>
      <button :disabled="busy || send.text.trim() === ''" @click="doSend">送信</button>
    </div>

    <p v-if="error" class="err">{{ error }}</p>
    <p v-if="notice" class="ok">{{ notice }}</p>

    <table v-if="messages.length" class="msgs">
      <thead>
        <tr><th>種別</th><th>ID</th><th>重大度</th><th>本文</th><th>送信元</th><th></th></tr>
      </thead>
      <tbody>
        <template v-for="m in messages" :key="m.key">
          <tr :class="{ inq: isInquiry(m) }">
            <td>{{ isInquiry(m) ? "応答待ち" : m.type }}</td>
            <td>{{ m.id ?? "-" }}</td>
            <td :class="sevClass(m)">{{ m.severity ?? "-" }}</td>
            <td class="txt" @click="expanded[m.key] = !expanded[m.key]">{{ m.text }}</td>
            <td>{{ m.fromUser ?? "-" }}</td>
            <td>
              <button class="ghost" @click="remove(m)">消す</button>
            </td>
          </tr>
          <!-- **応答は照会にだけ出す。** 出せない行に入力欄があると誤操作を誘う -->
          <tr v-if="isInquiry(m)" class="reply">
            <td></td>
            <td colspan="5">
              <input
                v-model="replies[m.key]"
                placeholder="応答（例: G / C / YES）"
                size="20"
                @keydown.enter="reply(m)"
              />
              <button :disabled="busy || !(replies[m.key] ?? '').trim()" @click="reply(m)">応答する</button>
              <span class="dim">キー {{ m.key }}</span>
            </td>
          </tr>
          <tr v-if="expanded[m.key] && m.secondLevel" class="second">
            <td></td>
            <td colspan="5"><pre>{{ m.secondLevel }}</pre></td>
          </tr>
        </template>
      </tbody>
    </table>
    <p v-else-if="!busy" class="dim">メッセージはありません（「読む」を押してください）</p>
  </div>
</template>

<style scoped>
.pane {
  padding: 0;
  overflow: auto;
  height: 100%;
  background: var(--paper);
  color: var(--ink);
  display: flex;
  flex-direction: column;
}
h2 {
  margin: 0;
  font-size: 13px;
  font-family: var(--mono);
  font-weight: 700;
}
.form {
  display: flex;
  gap: 8px 12px;
  align-items: center;
  flex-wrap: wrap;
  min-height: 44px;
  box-sizing: border-box;
  padding: 8px 12px;
  background: var(--card);
  border-bottom: 1px solid var(--line);
  flex: none;
}
.form label {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  font-size: 12px;
  color: var(--muted);
}
.send {
  display: flex;
  gap: 8px 12px;
  align-items: center;
  flex-wrap: wrap;
  padding: 8px 12px;
  background: var(--surface-subtle);
  border-bottom: 1px solid var(--line);
  flex: none;
}
.chk {
  display: inline-flex;
  gap: 5px;
  align-items: center;
  font-size: 12px;
  color: var(--muted);
}
.msgs {
  border-collapse: collapse;
  width: 100%;
  background: var(--card);
}
.msgs th,
.msgs td {
  padding: 6px 10px;
  text-align: left;
  font-size: 12.5px;
  vertical-align: top;
  border-bottom: 1px solid var(--line);
}
.msgs th {
  font-size: 11.5px;
  color: var(--muted);
  font-weight: 600;
  background: var(--surface-subtle);
  position: sticky;
  top: 0;
  z-index: 1;
}
/* **応答待ちを目立たせる**——ここを見落とすとジョブが止まったままになる */
.inq {
  background: var(--warn-soft);
  font-weight: 600;
}
.sev-hi {
  color: var(--danger);
  font-weight: 600;
}
.txt {
  cursor: pointer;
}
.reply td {
  padding-bottom: 8px;
  background: var(--surface-subtle);
}
.second pre {
  margin: 0;
  white-space: pre-wrap;
  font-size: 12px;
  font-family: var(--mono);
  color: var(--muted);
}
.dim {
  color: var(--muted);
  padding: 20px 12px;
  text-align: center;
  font-size: 12.5px;
}
.err {
  color: var(--danger);
  padding: 6px 12px;
  margin: 0;
  font-size: 12px;
}
.ok {
  color: var(--accent);
  padding: 6px 12px;
  margin: 0;
  font-size: 12px;
}
.danger {
  color: var(--danger);
}
</style>
