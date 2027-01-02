<script setup lang="ts">
/**
 * **CL コマンドのプロンプト**（実機の F4 に当たるもの）。
 *
 * コマンド名を入れると、そのコマンドの**定義**（`QCDRCMDD`）を引いてパラメータを並べる。
 * 説明・必須・既定値・選べる値が分かるので、**コマンドの書き方を覚えていなくても打てる**。
 *
 * **引用と検証はサーバーがやる**——規則を写すと二重管理になり、片方だけ直る。
 * この画面は値の入れ物で、**組み上がった文字列を見せる**のが仕事。
 */
import { ref, computed, onUnmounted } from "vue";
import { hostCredentialsStore } from "../stores/hostCredentials.js";
import { MSG_SYSTEM_GONE } from "../composables/opMessages.js";
import {
  decodeBase64Utf8,
  isHostApiCancelled,
  nativeHostApi,
  type HostCommandMessage
} from "../native/host-api.js";
import HostCredentialBar from "./HostCredentialBar.vue";
import LoadingBar from "./LoadingBar.vue";
import { useDelayedLoading } from "../composables/useDelayedLoading.js";

const props = defineProps<{ tabId: string; active?: boolean; system?: string }>();

interface Param {
  keyword: string;
  type: string;
  required: boolean;
  maxValues: number;
  length?: number;
  position?: number;
  restricted: boolean;
  default?: string;
  prompt?: string;
  specialValues: string[];
  qualifiers?: Param[];
}
interface Template {
  name: string;
  library: string;
  prompt?: string;
  maxPositional: number;
  parameters: Param[];
}

const command = ref("CRTLIB");
const library = ref("*LIBL");
const directCommand = ref("DSPLIBL");
const tpl = ref<Template | undefined>();
const values = ref<Record<string, string>>({});
const { visible: loading, busy, run: withBusy } = useDelayedLoading();
const error = ref("");
let activeController: AbortController | undefined;
let runSeq = 0;

function cancelRun(): void {
  activeController?.abort();
  activeController = undefined;
}

onUnmounted(() => {
  cancelRun();
});
/** サーバーが組んだ正確な文字列（「確かめる」の結果） */
const built = ref("");
const result = ref<
  | {
      command: string;
      success: boolean;
      returnCode: number;
      messages: { id?: string; text?: string; severity?: number }[];
    }
  | undefined
>();

/**
 * **この画面で扱えないパラメータ。**
 *
 * `ELEM`（`KWD((A B) (C D))` のような入れ子）は欄を出さない——
 * 出すと「入れたのに効かない」になる。**名前は挙げる**（黙って落とさない）。
 */
const isUnsupportedType = (type: string): boolean => type === "ELEM" || type === "elements";
const isIntegerParamType = (type: string): boolean =>
  type === "integer2" || type === "integer4" || /^u?int[24]$/.test(type);

const unsupported = computed(() => (tpl.value?.parameters ?? []).filter((p) => isUnsupportedType(p.type)));
const shown = computed(() => (tpl.value?.parameters ?? []).filter((p) => !isUnsupportedType(p.type)));

/** 選択肢にするか。**決まった値しか受けない**（`Rstd=YES`）ものだけ */
const isChoice = (p: Param): boolean => Boolean(p.restricted) && p.specialValues.length > 0;

/** 値を触ったら、確かめた文字列は**古くなる**ので捨てる（古い文字列を見せない） */
function touched(): void {
  built.value = "";
}

/** 必須なのに空のもの。**押す前に**分かるように */
const missing = computed(() =>
  shown.value.filter((p) => p.required && (values.value[p.keyword] ?? "").trim() === "")
);

const canFetch = computed(() => !!props.system && command.value.trim() !== "" && !busy.value);
const canRun = computed(() => tpl.value !== undefined && missing.value.length === 0 && !busy.value);
const canRunDirect = computed(() => !!props.system && directCommand.value.trim() !== "" && !busy.value);

/**
 * 組み上がりの**下書き**。
 */
const preview = computed(() => {
  if (tpl.value === undefined) return "";
  const lib = tpl.value.library.trim().toUpperCase();
  const cmd = lib && lib !== "*LIBL" && lib !== "*CURLIB" ? `${lib}/${tpl.value.name}` : tpl.value.name;
  const parts = [cmd];
  for (const p of shown.value) {
    const v = (values.value[p.keyword] ?? "").trim();
    if (v === "") continue;
    parts.push(`${p.keyword}(${v})`);
  }
  return parts.join(" ");
});

async function fetchTemplate(): Promise<void> {
  if (!props.system) {
    error.value = MSG_SYSTEM_GONE;
    return;
  }
  const cmdName = command.value.trim().toUpperCase();
  if (!cmdName) return;
  let credentials;
  try {
    credentials = hostCredentialsStore.requireFor(props.system);
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e);
    return;
  }
  cancelRun();
  const controller = new AbortController();
  activeController = controller;
  hostCredentialsStore.trackAbort(controller);
  const seq = ++runSeq;
  error.value = "";
  built.value = "";
  result.value = undefined;
  await withBusy(async () => {
    try {
      const lib = library.value.trim().toUpperCase();
      const res = await nativeHostApi.commandTemplate(
        props.system!,
        credentials,
        { command: cmdName, ...(lib ? { library: lib } : {}) },
        controller.signal
      );
      if (seq !== runSeq) return;
      const extRes = res as typeof res & { prompt?: string; max_positional?: number };
      tpl.value = {
        name: res.command,
        library: res.library,
        ...(extRes.prompt !== undefined ? { prompt: extRes.prompt } : {}),
        maxPositional: extRes.max_positional ?? 0,
        parameters: res.parameters.map((p) => {
          const extP = p as typeof p & {
            prompt?: string;
            length?: number;
            position?: number;
            restricted?: boolean;
          };
          return {
            keyword: p.keyword,
            type: p.value_type,
            required: (p.min ?? 0) > 0,
            maxValues: p.max ?? 1,
            ...(extP.length !== undefined ? { length: extP.length } : {}),
            ...(extP.position !== undefined ? { position: extP.position } : {}),
            ...(extP.prompt !== undefined ? { prompt: extP.prompt } : {}),
            restricted: Boolean(extP.restricted),
            ...(p.default_value !== undefined ? { default: p.default_value } : {}),
            specialValues: p.choices ?? []
          };
        })
      };
      values.value = {};
    } catch (e) {
      if (seq !== runSeq || isHostApiCancelled(e)) return;
      error.value = e instanceof Error ? e.message : String(e);
    } finally {
      hostCredentialsStore.untrackAbort(controller);
      if (activeController === controller) activeController = undefined;
    }
  });
}

function formatCommandMessages(messages: HostCommandMessage[]) {
  return messages.map((m) => {
    const decoded = m.fields_base64
      .map((b64) => decodeBase64Utf8(b64).replace(/[\u0000-\u001f]+/g, " ").trim())
      .filter(Boolean);
    const text = decoded.length > 0 ? decoded.join(" / ") : `fields=${m.field_count}`;
    return {
      id: `0x${m.code_point.toString(16).toUpperCase()}`,
      ...(m.severity !== null ? { severity: m.severity } : {}),
      text
    };
  });
}

async function build(): Promise<void> {
  if (!tpl.value) return;
  built.value = preview.value;
}

async function run(): Promise<void> {
  if (!props.system) {
    error.value = MSG_SYSTEM_GONE;
    return;
  }
  if (!tpl.value) return;
  let credentials;
  try {
    credentials = hostCredentialsStore.requireFor(props.system);
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e);
    return;
  }
  const cmdArgs: { keyword: string; value: unknown }[] = [];
  for (const p of shown.value) {
    const raw = (values.value[p.keyword] ?? "").trim();
    if (raw === "") continue;
    if (p.maxValues > 1) {
      cmdArgs.push({
        keyword: p.keyword,
        value: raw.split(/\s+/).map((item) =>
          isIntegerParamType(p.type) && /^-?\d+$/.test(item) ? Number.parseInt(item, 10) : item
        )
      });
    } else if (isIntegerParamType(p.type) && /^-?\d+$/.test(raw)) {
      cmdArgs.push({ keyword: p.keyword, value: Number.parseInt(raw, 10) });
    } else {
      cmdArgs.push({ keyword: p.keyword, value: raw });
    }
  }
  const cmdPreview = (built.value || preview.value).trim();
  cancelRun();
  const controller = new AbortController();
  activeController = controller;
  hostCredentialsStore.trackAbort(controller);
  const seq = ++runSeq;
  error.value = "";
  result.value = undefined;
  await withBusy(async () => {
    try {
      const lib = tpl.value!.library.trim().toUpperCase();
      const res = await nativeHostApi.commandRun(
        props.system!,
        credentials,
        {
          command: tpl.value!.name,
          ...(lib ? { library: lib } : {}),
          arguments: cmdArgs,
          message_option: "all"
        },
        controller.signal
      );
      if (seq !== runSeq) return;
      result.value = {
        command: cmdPreview,
        success: res.return_code === 0,
        returnCode: res.return_code,
        messages: formatCommandMessages(res.messages)
      };
    } catch (e) {
      if (seq !== runSeq || isHostApiCancelled(e)) return;
      error.value = e instanceof Error ? e.message : String(e);
    } finally {
      hostCredentialsStore.untrackAbort(controller);
      if (activeController === controller) activeController = undefined;
    }
  });
}

/** 現行 Rust `/api/host/command` へ直接 CL コマンド文字列を送って実行する。 */
async function runDirect(): Promise<void> {
  if (!props.system) {
    error.value = MSG_SYSTEM_GONE;
    return;
  }
  const cmdText = directCommand.value.trim();
  if (!cmdText) return;
  let credentials;
  try {
    credentials = hostCredentialsStore.requireFor(props.system);
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e);
    return;
  }
  cancelRun();
  const controller = new AbortController();
  activeController = controller;
  hostCredentialsStore.trackAbort(controller);
  const seq = ++runSeq;
  error.value = "";
  result.value = undefined;
  await withBusy(async () => {
    try {
      const res = await nativeHostApi.runCommand(
        props.system!,
        credentials,
        { command: cmdText, message_option: "all" },
        controller.signal
      );
      if (seq !== runSeq) return;
      result.value = {
        command: cmdText,
        success: res.return_code === 0,
        returnCode: res.return_code,
        messages: formatCommandMessages(res.messages)
      };
    } catch (e) {
      if (seq !== runSeq || isHostApiCancelled(e)) return;
      error.value = e instanceof Error ? e.message : String(e);
    } finally {
      hostCredentialsStore.untrackAbort(controller);
      if (activeController === controller) activeController = undefined;
    }
  });
}
</script>

<template>
  <div class="pane" :data-tab="props.tabId">
    <HostCredentialBar :system="props.system" :busy="busy" @cancel="cancelRun" />
    <LoadingBar v-if="loading" />
    <div class="head">
      <b>CL コマンド実行</b>
      <span class="note">CL コマンドの直接実行、およびコマンド定義（F4）を引いて実行できます</span>
    </div>

    <div class="form">
      <label>
        CL コマンド
        <input
          v-model="directCommand"
          size="40"
          placeholder="DSPLIBL"
          data-cmd-direct
          @keydown.enter.prevent="runDirect"
        />
      </label>
      <button class="btn-primary" :disabled="!canRunDirect" data-cmd-run @click="runDirect">
        {{ busy ? "実行中…" : "実行" }}
      </button>
    </div>

    <div class="form">
      <label>コマンド <input v-model="command" size="10" placeholder="CRTLIB" @keydown.enter.prevent="fetchTemplate" /></label>
      <label>ライブラリー <input v-model="library" size="10" placeholder="*LIBL" @keydown.enter.prevent="fetchTemplate" /></label>
      <button :disabled="!canFetch || busy" @click="fetchTemplate">引く</button>
    </div>

    <p v-if="error" class="err">{{ error }}</p>

    <template v-if="tpl">
      <div class="head">
        <b>{{ tpl.name }}</b>
        <span class="note">{{ tpl.prompt }}（{{ tpl.library }}）</span>
      </div>

      <table class="args">
        <thead>
          <tr><th>キーワード</th><th>説明</th><th>値</th><th>既定 / 制限</th></tr>
        </thead>
        <tbody>
          <tr v-for="p in shown" :key="p.keyword">
            <td>
              <span class="kwd">{{ p.keyword }}</span>
              <span v-if="p.required" class="req" title="必須">*</span>
            </td>
            <td class="note">{{ p.prompt }}</td>
            <td>
              <select v-if="isChoice(p)" v-model="values[p.keyword]" :data-kwd="p.keyword" @change="touched">
                <!-- 空＝ホストの既定に任せる -->
                <option value="">（既定）</option>
                <option v-for="v in p.specialValues" :key="v" :value="v">{{ v }}</option>
              </select>
              <template v-else>
                <input
                  v-model="values[p.keyword]"
                  :data-kwd="p.keyword"
                  :list="p.specialValues.length > 0 ? `cmd-choices-${p.keyword}` : undefined"
                  :maxlength="p.maxValues > 1 ? undefined : p.length"
                  size="24"
                  :placeholder="p.maxValues > 1 ? '空白区切りで複数' : ''"
                  @input="touched"
                />
                <datalist v-if="p.specialValues.length > 0" :id="`cmd-choices-${p.keyword}`">
                  <option v-for="v in p.specialValues" :key="v" :value="v" />
                </datalist>
              </template>
            </td>
            <td class="note">
              <span v-if="p.default">既定 {{ p.default }}</span>
              <span v-if="p.length"> / {{ p.length }} 桁</span>
              <span v-if="p.maxValues > 1"> / 最大 {{ p.maxValues }} 個</span>
              <span v-if="p.qualifiers"> / 修飾 {{ p.qualifiers.length }} 段</span>
            </td>
          </tr>
        </tbody>
      </table>

      <p v-if="unsupported.length" class="note">
        この画面では扱えないパラメータ:
        <b>{{ unsupported.map((p) => p.keyword).join(", ") }}</b>
        （入れ子の要素。コマンド文字列を直接打つ経路を使ってください）
      </p>

      <div class="section">
        <div class="preview" data-testid="preview">{{ built || preview }}</div>
        <p v-if="built" class="note">サーバーが組んだ文字列（引用込み）</p>
        <p v-if="missing.length" class="err">
          必須が空です: {{ missing.map((p) => p.keyword).join(", ") }}
        </p>
        <button class="ghost" :disabled="tpl === undefined || busy" @click="build">確かめる</button>
        <button :disabled="!canRun" @click="run">実行</button>
      </div>
    </template>

    <div v-if="result" class="section">
      <div class="preview" data-testid="ran">{{ result.command }}</div>
      <p :class="result.success ? 'ok' : 'err'">
        {{ result.success ? "成功" : "失敗" }}（戻りコード {{ result.returnCode }}）
      </p>
      <ul class="msgs">
        <li v-for="(m, i) in result.messages" :key="i">
          <b>{{ m.id }}</b> {{ m.text }}
        </li>
      </ul>
    </div>
  </div>
</template>

<style scoped>
.pane {
  padding: 0;
  overflow: auto;
  height: 100%;
  background: var(--paper);
  color: var(--ink);
}
.head {
  display: flex;
  gap: 10px;
  align-items: center;
  flex-wrap: wrap;
  min-height: 44px;
  box-sizing: border-box;
  padding: 8px 12px;
  background: var(--card);
  border-bottom: 1px solid var(--line);
}
.head b {
  font-family: var(--mono);
  font-size: 13px;
}
.note,
.dim {
  color: var(--muted);
  font-size: 12px;
}
.form {
  display: flex;
  gap: 8px 12px;
  align-items: center;
  flex-wrap: wrap;
  padding: 8px 12px;
  background: var(--card);
  border-bottom: 1px solid var(--line);
}
.form label {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  font-size: 12px;
  color: var(--muted);
}
.args {
  border-collapse: collapse;
  width: 100%;
  background: var(--card);
  border-top: 1px solid var(--line);
  margin-bottom: 8px;
}
.args th,
.args td {
  padding: 6px 10px;
  text-align: left;
  font-size: 12.5px;
  vertical-align: middle;
  border-bottom: 1px solid var(--line);
}
.args th {
  font-size: 11.5px;
  color: var(--muted);
  background: var(--surface-subtle);
  font-weight: 600;
}
.kwd {
  font-family: var(--mono);
  font-weight: 600;
}
.req {
  color: var(--danger);
  margin-left: 2px;
}
.section {
  padding: 10px 12px;
}
.err {
  color: var(--danger);
  padding: 4px 12px;
}
.ok {
  color: var(--accent);
}
.preview {
  font-family: var(--screen-mono, monospace);
  padding: 0.3rem 0.4rem;
  border: 1px solid color-mix(in srgb, currentColor 25%, transparent);
  border-radius: 4px;
  white-space: pre-wrap;
  word-break: break-all;
  margin-bottom: 0.4rem;
}
.section {
  margin-top: 0.8rem;
}
.msgs {
  margin: 0.3rem 0;
  padding-left: 1.2rem;
}
.err {
  color: #b00;
}
.ok {
  color: #0a0;
}
</style>
