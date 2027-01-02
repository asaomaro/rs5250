<script setup lang="ts">
/**
 * **記述（PCML）からプログラムを呼ぶ。**
 *
 * `pgm:call` は位置指定——構造体は base64 の手詰めになり、桁ずれが型で止まらない。
 * こちらは `.pcml` を読んで、**名前で**出し入れする。
 *
 * 記述の出どころは**コンパイラ**（`CRTBNDRPG ... PGMINFO(*PCML) INFOSTMF('/…')`）。
 * だから既定は **IFS の道**を指定する形にしてある。貼り付けもできる。
 *
 * **並べる欄はサーバーの組み立てと同じ規則**で決める（構造体は入れ子、配列は件数ぶん）。
 * ただし**組むのはサーバー**——ここは見せるだけで、正しさの判断は 1 か所に置く。
 */
import { ref, computed, watch, onUnmounted } from "vue";
import LoadingBar from "./LoadingBar.vue";
import HostCredentialBar from "./HostCredentialBar.vue";
import { useDelayedLoading } from "../composables/useDelayedLoading.js";
import { hostCredentialsStore } from "../stores/hostCredentials.js";
import {
  decodeBase64Bytes,
  decodeBase64Utf8,
  encodeBytesBase64,
  isHostApiCancelled,
  nativeHostApi,
  type HostPcmlFieldView
} from "../native/host-api.js";

const props = defineProps<{ tabId: string; active?: boolean; system?: string }>();

interface Field {
  /** 名前なしの予約域は `""` */
  name: string;
  /** 予約域は `""`（名前では触れない） */
  path: string;
  type: string;
  usage: "input" | "output" | "inputoutput";
  /** 整数、または長さを持つ別項目の完全名 */
  length?: number | string;
  precision?: number;
  ccsid?: number;
  init?: string;
  count?: number | string;
  passby?: "reference" | "value";
  fields?: Field[];
}

interface Program {
  name: string;
  targetName?: string;
  library?: string;
  path?: string;
  entrypoint?: string;
  threadsafe?: boolean;
  fields: Field[];
}

/** 画面に並べる 1 行（葉、または構造体の見出し） */
interface Row {
  /** **予約域は `""`**（名前で触れない）。表の鍵には使えないので `key` を別に持つ */
  path: string;
  key: string;
  label: string;
  depth: number;
  /** 見出し（構造体・配列の親）は入力欄を持たない */
  heading: boolean;
  type: string;
  usage: "input" | "output" | "inputoutput";
  hint: string;
}

const source = ref<"path" | "text">("path");
const path = ref("");
const text = ref("");
const loadedXml = ref("");
const doc = ref<{ version?: string; programs: Program[] } | undefined>();
const chosen = ref("");
const values = ref<Record<string, string>>({});
const { visible: loading, busy, run: withBusy } = useDelayedLoading();
const error = ref("");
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
const result = ref<
  | {
      success: boolean;
      returnCode: number;
      called?: string;
      messages: { id?: string; text?: string }[];
      values: Record<string, string>;
    }
  | undefined
>();

const program = computed(() => doc.value?.programs.find((p) => p.name === chosen.value));

/** その項目の型を人に読める形で（長さと桁が合っているかを目で確かめられるように） */
function hintOf(f: Field): string {
  // **長さは名前でありうる**（`length="bytesReturned"`）。その場合は名前を出す
  const n = f.length;
  switch (f.type) {
    case "char":
      return `文字 ${n}`;
    case "byte":
      return `生バイト ${n}（base64）`;
    case "packed":
      return `詰め 10 進 ${n}.${f.precision ?? 0}`;
    case "zoned":
      return `ゾーン 10 進 ${n}.${f.precision ?? 0}`;
    case "int":
      // **符号は precision で決まる**（16/32/64 が符号なし）
      return `整数 ${n} バイト${typeof n === "number" && f.precision === n * 8 ? "・符号なし" : ""}`;
    case "float":
      return `浮動小数 ${n} バイト`;
    default:
      return f.type;
  }
}

/** PCML `count="0"` はスカラー扱い（Rust `extended.rs` に揃える）。正の整数または動的参照のみ配列 */
function isArrayField(f: Field): boolean {
  return typeof f.count === "string" || (typeof f.count === "number" && f.count > 0);
}

/**
 * `count` を件数に解く。決まらなければ `undefined`（並べようがない）。
 *
 * **呼んだあとの結果を先に見る**——IBM の書式は件数を出力で知らせる
 * （`count="numberOfSupplementalGroups"`）。呼ぶ前は並べようがないが、
 * 呼んだあとは並べられる。
 */
function countOf(f: Field): number | undefined {
  if (!isArrayField(f)) return 1;
  if (typeof f.count === "number") return f.count;
  const raw = result.value?.values?.[f.count!] ?? values.value[f.count!] ?? initOf(f.count!);
  if (raw === undefined || !/^\d+$/u.test(raw.trim())) return undefined;
  return Number.parseInt(raw.trim(), 10);
}

/** 件数を決める項目が出力なら、呼ぶ前には決まらない（入れようがない） */
function countHint(f: Field): string {
  const ref = String(f.count);
  const target = fieldAt(ref);
  return target?.usage === "output"
    ? `件数は ${ref} で決まります。**呼ぶまで分かりません**`
    : `件数が ${ref} で決まります。先に入れてください`;
}

/** 完全名から記述の項目を引く */
function fieldAt(fullPath: string): Field | undefined {
  const parts = fullPath.replace(/\(\d+\)/gu, "").split(".");
  if (!program.value || parts[0] !== program.value.name) return undefined;
  let list: Field[] = program.value.fields;
  let found: Field | undefined;
  for (const part of parts.slice(1)) {
    found = list.find((f) => f.name === part);
    if (!found) return undefined;
    list = found.fields ?? [];
  }
  return found;
}

/** 完全名から記述の `init` を引く */
function initOf(fullPath: string): string | undefined {
  return fieldAt(fullPath)?.init;
}

/**
 * 記述を行に開く（サーバーの組み立てと同じ順序・同じ名前）。
 *
 * **名前の無い項目（予約域）も出す**——バイトを占めているので、
 * 隠すと「なぜ長さが合わないのか」が画面から分からなくなる。ただし触れない。
 */
function rowsOf(
  fields: readonly Field[],
  depth: number,
  prefix: string,
  addressable: boolean,
  keyPrefix: string
): Row[] {
  const out: Row[] = [];
  for (const [at, f] of fields.entries()) {
    const mine = addressable && f.name !== "";
    const base = mine ? (prefix === "" ? f.path : `${prefix}.${f.name}`) : "";
    const key = `${keyPrefix}/${at}`;
    const label = mine ? f.name : "（予約）";
    const n = countOf(f);
    if (n === undefined) {
      out.push({
        path: base,
        key,
        label,
        depth,
        heading: true,
        type: f.type,
        usage: f.usage,
        hint: countHint(f)
      });
      continue;
    }
    const isArr = isArrayField(f);
    for (let i = 0; i < n; i++) {
      const here = !mine || !isArr ? base : `${base}(${i + 1})`;
      const shown = !isArr ? label : `${label}(${i + 1})`;
      const rowKey = !isArr ? key : `${key}#${i}`;
      if (f.type === "struct") {
        out.push({
          path: here,
          key: rowKey,
          label: shown,
          depth,
          heading: true,
          type: "struct",
          usage: f.usage,
          hint: "構造体"
        });
        out.push(...rowsOf(f.fields ?? [], depth + 1, here, mine, rowKey));
      } else {
        out.push({
          path: here,
          key: rowKey,
          label: shown,
          depth,
          heading: false,
          type: f.type,
          usage: f.usage,
          hint: hintOf(f)
        });
      }
    }
  }
  return out;
}

const rows = computed<Row[]>(() =>
  program.value ? rowsOf(program.value.fields, 0, "", true, program.value.name) : []
);

/** 値を入れる欄を出すか（出力専用と予約域はホストの領分） */
const editable = (r: Row): boolean => !r.heading && r.path !== "" && r.usage !== "output";

const canLoad = computed(() =>
  source.value === "text" ? text.value.trim() !== "" : !!props.system && path.value.trim() !== ""
);

function mapPcmlField(
  f: HostPcmlFieldView,
  prefix: string,
  parentUsage: Field["usage"] = "input"
): Field {
  const ext = f as HostPcmlFieldView & {
    length_ref?: string;
    count_ref?: string;
    init?: string;
    ccsid?: number;
    path?: string;
    passby?: "reference" | "value";
  };
  const fullPath = ext.path || (f.name ? `${prefix}.${f.name}` : "");
  const usage: Field["usage"] =
    f.usage === "output"
      ? "output"
      : f.usage === "inputoutput"
        ? "inputoutput"
        : f.usage === "inherit"
          ? parentUsage
          : "input";
  const type = f.data_type ?? (f.kind === "struct" ? "struct" : "char");
  const length = f.length !== undefined ? f.length : ext.length_ref;
  const count = f.count !== undefined ? f.count : ext.count_ref;
  const children = f.children?.length
    ? f.children.map((c) => mapPcmlField(c, fullPath || prefix, usage))
    : undefined;
  return {
    name: f.name,
    path: fullPath,
    type,
    usage,
    ...(length !== undefined ? { length } : {}),
    ...(f.precision !== undefined ? { precision: f.precision } : {}),
    ...(count !== undefined ? { count } : {}),
    ...(ext.init !== undefined ? { init: ext.init } : {}),
    ...(ext.ccsid !== undefined ? { ccsid: ext.ccsid } : {}),
    ...(ext.passby !== undefined ? { passby: ext.passby } : {}),
    ...(children ? { fields: children } : {})
  };
}

function coerceScalarInput(f: Field, raw: string): unknown {
  if (f.type === "int") {
    const n = Number.parseInt(raw.trim() || "0", 10);
    return Number.isNaN(n) ? 0 : n;
  }
  if (f.type === "float") {
    const n = Number.parseFloat(raw.trim() || "0");
    return Number.isNaN(n) ? 0 : n;
  }
  return raw;
}

function buildPcmlInputForField(f: Field, prefix: string): unknown {
  const base = prefix === "" ? f.path : `${prefix}.${f.name}`;
  if (isArrayField(f)) {
    const n = countOf(f) ?? 0;
    const arr: unknown[] = [];
    for (let i = 0; i < n; i++) {
      const here = `${base}(${i + 1})`;
      if (f.type === "struct") {
        const obj: Record<string, unknown> = {};
        for (const child of f.fields ?? []) {
          if (!child.name || child.usage === "output") continue;
          obj[child.name] = buildPcmlInputForField(child, here);
        }
        arr.push(obj);
      } else {
        arr.push(coerceScalarInput(f, values.value[here] ?? ""));
      }
    }
    return arr;
  }
  if (f.type === "struct") {
    const obj: Record<string, unknown> = {};
    for (const child of f.fields ?? []) {
      if (!child.name || child.usage === "output") continue;
      obj[child.name] = buildPcmlInputForField(child, base);
    }
    return obj;
  }
  return coerceScalarInput(f, values.value[base] ?? "");
}

function flattenPcmlOutputs(prefix: string, value: unknown, out: Record<string, string>): void {
  if (Array.isArray(value)) {
    value.forEach((item, idx) => flattenPcmlOutputs(`${prefix}(${idx + 1})`, item, out));
  } else if (value && typeof value === "object") {
    for (const [k, v] of Object.entries(value as Record<string, unknown>)) {
      flattenPcmlOutputs(`${prefix}.${k}`, v, out);
    }
  } else if (value !== null && value !== undefined) {
    out[prefix] = String(value);
  }
}

function fieldByteLength(f: Field): number {
  if (typeof f.length === "number" && f.length > 0) return f.length;
  if (f.type === "int") return typeof f.length === "number" ? f.length : 4;
  if (f.type === "float") return typeof f.length === "number" ? f.length : 8;
  if (f.type === "struct") {
    return Math.max(
      1,
      (f.fields ?? []).reduce((sum, child) => sum + fieldByteLength(child), 0)
    );
  }
  return 16;
}

function encodeServiceFieldBase64(f: Field, raw: string): string {
  if (f.type === "byte") return raw.trim();
  const len = fieldByteLength(f);
  if (f.type === "int") {
    const out = new Uint8Array(len === 2 || len === 4 || len === 8 ? len : 4);
    const view = new DataView(out.buffer);
    const n = BigInt(raw.trim() || "0");
    if (out.length === 2) view.setInt16(0, Number(n), false);
    else if (out.length === 8) view.setBigInt64(0, n, false);
    else view.setInt32(0, Number(n), false);
    return encodeBytesBase64(out);
  }
  const bytes = new TextEncoder().encode(raw);
  const buf = new Uint8Array(len);
  buf.fill(0x20);
  buf.set(bytes.subarray(0, len));
  return encodeBytesBase64(buf);
}

function decodeServiceFieldOutput(
  field: Field,
  out: { text?: string; data_base64: string }
): string {
  if (field.type === "int") {
    const bytes = decodeBase64Bytes(out.data_base64);
    if (bytes && (bytes.length === 2 || bytes.length === 4 || bytes.length === 8)) {
      const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
      const unsigned = field.precision === bytes.length * 8;
      if (bytes.length === 2) return String(unsigned ? view.getUint16(0, false) : view.getInt16(0, false));
      if (bytes.length === 4) return String(unsigned ? view.getUint32(0, false) : view.getInt32(0, false));
      return String(unsigned ? view.getBigUint64(0, false) : view.getBigInt64(0, false));
    }
    return out.data_base64;
  }
  if (field.type === "byte") return out.data_base64;
  return out.text !== undefined ? out.text : decodeBase64Utf8(out.data_base64);
}

function buildServiceParameters(fields: readonly Field[]): Record<string, unknown>[] {
  return fields.map((f) => {
    const raw = f.path ? (values.value[f.path] ?? f.init ?? "") : "";
    const len = fieldByteLength(f);
    const ccsid = f.ccsid ?? 37;
    if (f.usage === "output") {
      return {
        pass_by: "reference",
        usage: "output",
        length: len,
        ...(f.type === "char" ? { decode_ccsid: ccsid } : {})
      };
    }
    if (f.usage === "inputoutput") {
      return f.type === "char"
        ? {
            pass_by: "reference",
            usage: "input_output",
            text: raw,
            ccsid,
            output_length: len,
            decode_ccsid: ccsid
          }
        : {
            pass_by: "reference",
            usage: "input_output",
            data_base64: encodeServiceFieldBase64(f, raw),
            output_length: len
          };
    }
    if (f.passby === "value" && f.type === "int") {
      const parsed = Number.parseInt(raw.trim() || "0", 10);
      return {
        pass_by: "value",
        value: Number.isNaN(parsed) ? 0 : parsed
      };
    }
    return f.type === "char"
      ? {
          pass_by: f.passby ?? "reference",
          usage: "input",
          text: raw,
          ccsid,
          length: len
        }
      : {
          pass_by: f.passby ?? "reference",
          usage: "input",
          data_base64: encodeServiceFieldBase64(f, raw)
        };
  });
}

function resetProgramValues(): void {
  result.value = undefined;
  values.value = {};
  const next: Record<string, string> = {};
  for (const r of rows.value) {
    if (!editable(r)) continue;
    next[r.path] = initOf(r.path) ?? "";
  }
  values.value = next;
}

watch(chosen, () => {
  resetProgramValues();
});

async function load(): Promise<void> {
  if (!canLoad.value || busy.value) return;
  error.value = "";
  result.value = undefined;
  doc.value = undefined;
  const controller = beginRequest();
  await withBusy(async () => {
    try {
      let xml = text.value;
      if (source.value === "path") {
        if (!props.system) throw new Error("接続先システムが未指定です");
        const credentials = hostCredentialsStore.requireFor(props.system);
        const file = await nativeHostApi.readIfs(
          props.system,
          credentials,
          {
            path: path.value.trim(),
            mode: "text"
          },
          controller.signal
        );
        if (!file.text) throw new Error("IFS から PCML ファイルを読み込めませんでした");
        xml = file.text;
      }
      const parsed = await nativeHostApi.parsePcml(xml, controller.signal);
      loadedXml.value = xml;
      doc.value = {
        programs: parsed.programs.map((p) => {
          const extP = p as typeof p & { path?: string };
          return {
            name: p.name,
            targetName: p.target_name,
            ...(p.library ? { library: p.library } : {}),
            path:
              extP.path ??
              (p.library
                ? `/QSYS.LIB/${p.library}.LIB/${p.target_name}.${p.entrypoint ? "SRVPGM" : "PGM"}`
                : p.target_name),
            ...(p.entrypoint ? { entrypoint: p.entrypoint } : {}),
            fields: p.fields.map((f) => mapPcmlField(f, p.name))
          };
        })
      };
      chosen.value = doc.value.programs[0]?.name ?? "";
      resetProgramValues();
    } catch (e) {
      if (isHostApiCancelled(e)) return;
      error.value = e instanceof Error ? e.message : String(e);
    } finally {
      endRequest(controller);
    }
  });
}

const canCall = computed(() => !!props.system && !!program.value);

async function call(): Promise<void> {
  if (!canCall.value || busy.value || !props.system || !program.value) return;
  let credentials;
  try {
    credentials = hostCredentialsStore.requireFor(props.system);
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e);
    return;
  }
  error.value = "";
  result.value = undefined;
  const controller = beginRequest();
  await withBusy(async () => {
    try {
      if (program.value!.entrypoint) {
        const res = await nativeHostApi.serviceProgram(
          props.system!,
          credentials,
          {
            library: (program.value!.library || "*LIBL").toUpperCase(),
            service_program: (program.value!.targetName || program.value!.name).toUpperCase(),
            procedure: program.value!.entrypoint,
            parameters: buildServiceParameters(program.value!.fields) as any,
            message_option: "all"
          },
          controller.signal
        );
        const flatValues: Record<string, string> = {};
        for (const out of res.outputs) {
          const field = program.value!.fields[out.index];
          if (field?.path) {
            flatValues[field.path] = decodeServiceFieldOutput(field, out);
          }
        }
        result.value = {
          success: res.return_code === 0 && !res.api_rejected,
          returnCode: res.return_code,
          ...(program.value?.path ? { called: `${program.value.path}(${program.value.entrypoint})` } : {}),
          messages: res.messages.map((m) => ({
            id: `0x${m.code_point.toString(16)}`,
            text: m.fields_base64.map(decodeBase64Utf8).filter(Boolean).join(" ")
          })),
          values: flatValues
        };
        return;
      }
      const inputs: Record<string, unknown> = {};
      for (const f of program.value!.fields) {
        if (!f.name || f.usage === "output") continue;
        inputs[f.name] = buildPcmlInputForField(f, "");
      }
      const res = await nativeHostApi.callPcml(
        props.system!,
        credentials,
        {
          xml: loadedXml.value || text.value,
          program: chosen.value,
          inputs
        },
        controller.signal
      );
      const flatValues: Record<string, string> = {};
      flattenPcmlOutputs(chosen.value, res.outputs, flatValues);
      result.value = {
        success: res.return_code === 0,
        returnCode: res.return_code,
        ...(program.value?.path ? { called: program.value.path } : {}),
        messages: res.messages.map((m) => ({
          id: `0x${m.code_point.toString(16)}`,
          text: m.fields_base64.map(decodeBase64Utf8).filter(Boolean).join(" ")
        })),
        values: flatValues
      };
    } catch (e) {
      if (isHostApiCancelled(e)) return;
      error.value = e instanceof Error ? e.message : String(e);
    } finally {
      endRequest(controller);
    }
  });
}
</script>

<template>
  <div class="pane" :data-tab="props.tabId">
    <HostCredentialBar :system="props.system" :busy="busy" @cancel="cancelAll" />
    <LoadingBar v-if="loading" />
    <div class="head">
      <b>PCML から呼び出し</b>
      <span class="note">
        記述はコンパイラが吐く（<code>CRTBNDRPG … PGMINFO(*PCML) INFOSTMF('/…')</code>）。
        構造体も配列も名前で扱える
      </span>
    </div>

    <div class="form">
      <label><input v-model="source" type="radio" value="path" /> IFS から</label>
      <label><input v-model="source" type="radio" value="text" /> 貼り付け</label>
      <input
        v-if="source === 'path'"
        v-model="path"
        size="40"
        placeholder="/home/&lt;user&gt;/mypgm.pcml"
        data-testid="pcml-path"
      />
      <button :disabled="!canLoad || busy" data-testid="pcml-load" @click="load">読み込む</button>
    </div>
    <textarea
      v-if="source === 'text'"
      v-model="text"
      rows="6"
      class="paste"
      placeholder="&lt;pcml version=&quot;6.0&quot;&gt; …"
      data-testid="pcml-text"
    ></textarea>

    <p v-if="error" class="err" data-testid="pcml-error">{{ error }}</p>

    <div v-if="doc" class="section">
      <div class="form">
        <label>
          プログラム
          <select v-model="chosen" data-testid="pcml-program">
            <option v-for="p in doc.programs" :key="p.name" :value="p.name">{{ p.name }}</option>
          </select>
        </label>
        <span v-if="program?.path" class="note">{{ program.path }}</span>
        <button :disabled="!canCall || busy" data-testid="pcml-call" @click="call">呼ぶ</button>
      </div>

      <p v-if="program?.entrypoint" class="note">
        {{ program.name }} は entrypoint（{{ program.entrypoint }}）を持つサービスプログラムとして呼び出します
      </p>

      <table class="args">
        <thead>
          <tr><th>項目</th><th>型</th><th>向き</th><th>値</th><th>結果</th></tr>
        </thead>
        <tbody>
          <tr v-for="r in rows" :key="r.key" :class="{ heading: r.heading }">
            <td :style="{ paddingLeft: `${0.4 + r.depth * 1}rem` }">{{ r.label }}</td>
            <td class="dim">{{ r.hint }}</td>
            <td class="dim">
              {{ r.usage === "input" ? "入力" : r.usage === "output" ? "出力" : "入出力" }}
            </td>
            <td>
              <input
                v-if="editable(r)"
                v-model="values[r.path]"
                size="22"
                :data-kwd="r.path"
              />
              <span v-else class="dim">—</span>
            </td>
            <td :data-out="r.path || undefined">{{ r.path ? (result?.values?.[r.path] ?? "") : "" }}</td>
          </tr>
        </tbody>
      </table>
    </div>

    <div v-if="result" class="section">
      <p :class="result.success ? 'ok' : 'err'" data-testid="pcml-result">
        {{ result.success ? "成功" : "失敗" }}（戻り {{ result.returnCode }}）
        <span v-if="result.called" class="note">呼び先 {{ result.called }}</span>
      </p>
      <ul v-if="result.messages.length" class="msgs">
        <li v-for="(m, i) in result.messages" :key="i"><b>{{ m.id }}</b> {{ m.text }}</li>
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
.paste {
  width: calc(100% - 24px);
  margin: 8px 12px;
  font-family: var(--mono);
  font-size: 12.5px;
  padding: 8px;
  border: 1px solid var(--line);
  border-radius: var(--radius-sm);
  background: var(--card);
  color: var(--ink);
  box-sizing: border-box;
}
.args {
  border-collapse: collapse;
  margin-bottom: 8px;
  width: 100%;
  background: var(--card);
}
.args th,
.args td {
  padding: 6px 10px;
  text-align: left;
  font-size: 12.5px;
  border-bottom: 1px solid var(--line);
}
.args th {
  font-size: 11.5px;
  color: var(--muted);
  background: var(--surface-subtle);
  font-weight: 600;
}
.args tr.heading {
  font-weight: 600;
  background: var(--surface-subtle);
}
.section {
  padding: 10px 12px;
}
.msgs {
  margin: 6px 0;
  padding-left: 18px;
}
.err {
  color: var(--danger);
  padding: 4px 12px;
}
.ok {
  color: var(--accent);
}
</style>
