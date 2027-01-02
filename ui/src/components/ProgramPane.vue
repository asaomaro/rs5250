<script setup lang="ts">
/**
 * **プログラム呼び出し**（画面を経由せずに RPG / COBOL / システム提供のプログラムを呼ぶ）。
 *
 * 引数は**型で書く**——文字・詰め 10 進・ゾーン 10 進・2 進。
 * 型で表せない構造体は「生バイト（base64）」で渡せる（逃げ道）。
 *
 * **数値も文字列で入力する。** `number` は 2^53 を超えると精度を失い、
 * 金額のような値が静かに誤る（サーバー側も文字列でやり取りしている）。
 */
import { ref, computed, onUnmounted } from "vue";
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
  type HostProgramOutputView,
  type HostProgramParamSpec
} from "../native/host-api.js";

const props = defineProps<{ tabId: string; active?: boolean; system?: string }>();

type ArgType = "char" | "packed" | "zoned" | "bin" | "bytes" | "null";
type Dir = "in" | "out" | "inout";

interface ArgRow {
  type: ArgType;
  dir: Dir;
  value: string;
  length: number;
  digits: number;
  decimals: number;
  bytes: 2 | 4 | 8;
}

const newRow = (): ArgRow => ({
  type: "char",
  dir: "in",
  value: "",
  length: 10,
  digits: 15,
  decimals: 5,
  bytes: 4
});

const program = ref("QCMDEXC");
const library = ref("QSYS");
const args = ref<ArgRow[]>([newRow()]);
// 0.5 秒を超えたときだけ読み込み表示を出す（一瞬で終わる呼び出しでちらつかせない）
const { visible: loading, busy, run: withBusy } = useDelayedLoading();
const error = ref("");
let activeController: AbortController | undefined;
let runSeq = 0;

function cancelAll(): void {
  runSeq++;
  activeController?.abort();
  activeController = undefined;
}

onUnmounted(() => {
  cancelAll();
});
const result = ref<
  | {
      success: boolean;
      returnCode: number;
      messages: { id?: string; text?: string; severity?: number }[];
      outputs: (string | null)[];
    }
  | undefined
>();

/** その型で意味を持つ入力欄だけを出す（意味の無い欄を並べると誤入力を誘う） */
const needsValue = (a: ArgRow): boolean => a.type !== "null" && a.dir !== "out";
const needsLength = (a: ArgRow): boolean => a.type === "char" || a.type === "bytes";
const needsDigits = (a: ArgRow): boolean => a.type === "packed" || a.type === "zoned";

function parseDecimalDigits(raw: string, digits: number, decimals: number): { neg: boolean; digs: number[] } {
  const s = raw.trim();
  const neg = s.startsWith("-");
  const clean = s.replace(/^[+-]/, "");
  const [intPart = "", fracPart = ""] = clean.split(".");
  const intLen = Math.max(0, digits - decimals);
  const paddedInt = intPart.replace(/\D/g, "").padStart(intLen, "0").slice(-intLen);
  const paddedFrac = fracPart.replace(/\D/g, "").padEnd(decimals, "0").slice(0, decimals);
  const all = (paddedInt + paddedFrac).padStart(digits, "0").slice(-digits);
  return { neg, digs: [...all].map((ch) => ch.charCodeAt(0) - 48) };
}

function encodePacked(raw: string, digits: number, decimals: number): Uint8Array {
  const { neg, digs } = parseDecimalDigits(raw, digits, decimals);
  const byteLen = Math.floor(digits / 2) + 1;
  const nibbles = [...digs, neg ? 0x0d : 0x0f];
  if (nibbles.length % 2 === 1) nibbles.unshift(0);
  const out = new Uint8Array(byteLen);
  for (let i = 0; i < byteLen; i++) {
    out[i] = ((nibbles[i * 2] ?? 0) << 4) | (nibbles[i * 2 + 1] ?? 0);
  }
  return out;
}

function encodeZoned(raw: string, digits: number, decimals: number): Uint8Array {
  const { neg, digs } = parseDecimalDigits(raw, digits, decimals);
  const out = new Uint8Array(digits);
  for (let i = 0; i < digits; i++) {
    const zone = i === digits - 1 ? (neg ? 0xd0 : 0xf0) : 0xf0;
    out[i] = zone | (digs[i] ?? 0);
  }
  return out;
}

function encodeBin(raw: string, byteLen: 2 | 4 | 8): Uint8Array {
  const out = new Uint8Array(byteLen);
  const view = new DataView(out.buffer);
  const n = BigInt(raw.trim() || "0");
  if (byteLen === 2) view.setInt16(0, Number(n), false);
  else if (byteLen === 4) view.setInt32(0, Number(n), false);
  else view.setBigInt64(0, n, false);
  return out;
}

function argByteLen(a: ArgRow): number {
  if (a.type === "char" || a.type === "bytes") return Math.max(1, a.length);
  if (a.type === "packed") return Math.floor(a.digits / 2) + 1;
  if (a.type === "zoned") return Math.max(1, a.digits);
  if (a.type === "bin") return a.bytes;
  return 0;
}

function encodeArgBase64(a: ArgRow): string {
  if (a.type === "bytes") return a.value.trim();
  if (a.type === "char") {
    const raw = new TextEncoder().encode(a.value);
    const len = Math.max(1, a.length);
    const buf = new Uint8Array(len);
    buf.fill(0x20);
    buf.set(raw.subarray(0, len));
    return encodeBytesBase64(buf);
  }
  if (a.type === "packed") return encodeBytesBase64(encodePacked(a.value, a.digits, a.decimals));
  if (a.type === "zoned") return encodeBytesBase64(encodeZoned(a.value, a.digits, a.decimals));
  if (a.type === "bin") return encodeBytesBase64(encodeBin(a.value, a.bytes));
  return "";
}

function decodeOutputValue(a: ArgRow, out: HostProgramOutputView): string {
  const dataBase64 = out.data_base64;
  if (a.type === "bytes") return dataBase64;
  if (a.type === "char") {
    return (out.text !== undefined ? out.text : decodeBase64Utf8(dataBase64)).trimEnd();
  }
  const bytes = decodeBase64Bytes(dataBase64);
  if (!bytes) return dataBase64;
  if (a.type === "bin") {
    const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    if (bytes.length >= 8) return view.getBigInt64(0, false).toString();
    if (bytes.length >= 4) return view.getInt32(0, false).toString();
    if (bytes.length >= 2) return view.getInt16(0, false).toString();
    return dataBase64;
  }
  if (a.type === "packed" && bytes.length > 0) {
    const nibbles: number[] = [];
    for (const b of bytes) {
      nibbles.push((b >> 4) & 0x0f, b & 0x0f);
    }
    const sign = nibbles.pop() ?? 0x0f;
    const digits = nibbles.map(String).join("");
    const neg = sign === 0x0d || sign === 0x0b ? "-" : "";
    if (a.decimals <= 0) return `${neg}${digits.replace(/^0+(?=\d)/, "")}`;
    const split = Math.max(0, digits.length - a.decimals);
    return `${neg}${digits.slice(0, split).replace(/^0+(?=\d)/, "") || "0"}.${digits.slice(split)}`;
  }
  if (a.type === "zoned" && bytes.length > 0) {
    const last = bytes[bytes.length - 1] ?? 0xf0;
    const neg = (last & 0xf0) === 0xd0 || (last & 0xf0) === 0xb0 ? "-" : "";
    const digits = [...bytes].map((b) => String(b & 0x0f)).join("");
    if (a.decimals <= 0) return `${neg}${digits.replace(/^0+(?=\d)/, "")}`;
    const split = Math.max(0, digits.length - a.decimals);
    return `${neg}${digits.slice(0, split).replace(/^0+(?=\d)/, "") || "0"}.${digits.slice(split)}`;
  }
  return dataBase64;
}

/** 画面の行 → Rust `/api/host/program` のパラメータ仕様 */
function toProgramParam(a: ArgRow): HostProgramParamSpec {
  if (a.type === "null") return { usage: "null" };
  const len = argByteLen(a);
  if (a.type === "char") {
    if (a.dir === "out") return { usage: "output", length: len, decode_ccsid: 37 };
    if (a.dir === "inout") {
      return { usage: "input_output", text: a.value, ccsid: 37, output_length: len, decode_ccsid: 37 };
    }
    return { usage: "input", text: a.value, ccsid: 37, length: len };
  }
  if (a.dir === "out") return { usage: "output", length: len };
  const data_base64 = encodeArgBase64(a);
  if (a.dir === "inout") return { usage: "input_output", data_base64, output_length: len };
  return { usage: "input", data_base64 };
}

const canRun = computed(() => !!props.system && program.value.trim() !== "" && library.value.trim() !== "");

async function run(): Promise<void> {
  if (!canRun.value || busy.value || !props.system) return;
  let credentials;
  try {
    credentials = hostCredentialsStore.requireFor(props.system);
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e);
    return;
  }
  error.value = "";
  result.value = undefined;
  cancelAll();
  const controller = new AbortController();
  activeController = controller;
  hostCredentialsStore.trackAbort(controller);
  const seq = ++runSeq;
  await withBusy(async () => {
    try {
      const res = await nativeHostApi.callProgram(
        props.system!,
        credentials,
        {
          library: library.value.trim().toUpperCase(),
          program: program.value.trim().toUpperCase(),
          parameters: args.value.map(toProgramParam)
        },
        controller.signal
      );
      if (seq !== runSeq) return;
      const outByIdx = new Map(res.outputs.map((o) => [o.index, o]));
      result.value = {
        success: res.return_code === 0,
        returnCode: res.return_code,
        messages: res.messages.map((m) => ({
          id: `0x${m.code_point.toString(16)}`,
          text: m.fields_base64.map(decodeBase64Utf8).filter(Boolean).join(" "),
          ...(m.severity !== null ? { severity: m.severity } : {})
        })),
        outputs: args.value.map((a, idx) => {
          const out = outByIdx.get(idx);
          return out === undefined ? null : decodeOutputValue(a, out);
        })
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

/** `QCMDEXC` の呼び方を入れる（この API の使い方が一番分かりやすい例） */
function fillQcmdexc(): void {
  const cmd = "DSPLIBL";
  program.value = "QCMDEXC";
  library.value = "QSYS";
  args.value = [
    { ...newRow(), type: "char", dir: "in", value: cmd, length: cmd.length },
    { ...newRow(), type: "packed", dir: "in", value: String(cmd.length), digits: 15, decimals: 5 }
  ];
}
</script>

<template>
  <div class="pane" :data-tab="props.tabId">
    <HostCredentialBar :system="props.system" :busy="busy" @cancel="cancelAll" />
    <LoadingBar v-if="loading" />
    <div class="head">
      <b>プログラム呼び出し</b>
      <span class="note">画面を経由せずに呼ぶ。数値も文字列で入れる（大きな値で精度を失わないため）</span>
    </div>

    <div class="form">
      <label>ライブラリー <input v-model="library" size="10" placeholder="QSYS / *LIBL" /></label>
      <label>プログラム <input v-model="program" size="10" placeholder="QCMDEXC" /></label>
      <button :disabled="!canRun || busy" @click="run">呼び出す</button>
      <button class="ghost" @click="fillQcmdexc">例を入れる</button>
    </div>

    <table class="args">
      <thead>
        <tr><th>型</th><th>向き</th><th>値</th><th>長さ / 桁</th><th></th></tr>
      </thead>
      <tbody>
        <tr v-for="(a, i) in args" :key="i">
          <td>
            <select v-model="a.type">
              <option value="char">文字</option>
              <option value="packed">詰め 10 進</option>
              <option value="zoned">ゾーン 10 進</option>
              <option value="bin">2 進</option>
              <option value="bytes">生バイト(base64)</option>
              <option value="null">ヌル</option>
            </select>
          </td>
          <td>
            <select v-if="a.type !== 'null'" v-model="a.dir">
              <option value="in">入力</option>
              <option value="out">出力</option>
              <option value="inout">入出力</option>
            </select>
          </td>
          <td>
            <input v-if="needsValue(a)" v-model="a.value" size="24" />
            <span v-else class="dim">—</span>
          </td>
          <td>
            <input v-if="needsLength(a)" v-model.number="a.length" type="number" min="0" size="5" />
            <template v-else-if="needsDigits(a)">
              <input v-model.number="a.digits" type="number" min="1" max="63" size="3" title="桁数" />
              .
              <input v-model.number="a.decimals" type="number" min="0" max="63" size="3" title="小数位" />
            </template>
            <select v-else-if="a.type === 'bin'" v-model.number="a.bytes">
              <option :value="2">2</option>
              <option :value="4">4</option>
              <option :value="8">8</option>
            </select>
            <span v-else class="dim">—</span>
          </td>
          <td><button class="ghost" @click="args.splice(i, 1)">削除</button></td>
        </tr>
      </tbody>
    </table>
    <button class="ghost" @click="args.push(newRow())">＋ 引数を足す</button>

    <p v-if="error" class="err">{{ error }}</p>

    <div v-if="result" class="section">
      <p :class="result.success ? 'ok' : 'err'">
        {{ result.success ? "成功" : "失敗" }}（戻り {{ result.returnCode }}）
      </p>
      <ul v-if="result.messages.length" class="msgs">
        <li v-for="(m, i) in result.messages" :key="i">
          <b>{{ m.id }}</b> {{ m.text }}
        </li>
      </ul>
      <table v-if="result.outputs.length" class="args">
        <thead><tr><th>引数</th><th>出力</th></tr></thead>
        <tbody>
          <tr v-for="(o, i) in result.outputs" :key="i">
            <td>{{ i + 1 }}</td>
            <!-- **入力専用の位置は null**（読むものが無い） -->
            <td>{{ o === null ? "—" : o }}</td>
          </tr>
        </tbody>
      </table>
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
  margin-bottom: 8px;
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
