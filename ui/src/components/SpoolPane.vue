<script setup lang="ts">
import { ref, computed, onMounted, onUnmounted } from "vue";
import ReportText from "./ReportText.vue";
import { systemsStore } from "../stores/systems.js";
import { hostCredentialsStore } from "../stores/hostCredentials.js";
import { MSG_SYSTEM_GONE } from "../composables/opMessages.js";
import {
  HostApiError,
  decodeBase64Bytes,
  decodeBase64Utf8,
  decodeSpoolPages,
  isHostApiCancelled,
  nativeHostApi
} from "../native/host-api.js";
import HostCredentialBar from "./HostCredentialBar.vue";
import LoadingBar from "./LoadingBar.vue";
import PaneSplitter from "./PaneSplitter.vue";
import { usePaneSplit } from "../composables/usePaneSplit.js";
import { useDelayedLoading } from "../composables/useDelayedLoading.js";
import { useColumnWidths } from "../composables/useColumnWidths.js";

/**
 * pull 型スプールのペイン（`spool:files`）。
 *
 * **プリンターペイン（push 型）とは別物**——あちらはプリンターセッションを開いている間に
 * 受信した帳票を見るもので、過去のスプールは持っていない。こちらは任意の出力待ち行列から
 * **既存の**スプールを検索して中身を取る。両者を同じペインに混ぜないのは、
 * 接続要件も取得経路も違うのに「同じもの」と誤解させないため（spec 方針4）。
 *
 * 構成は「一覧 → 選択 → 中身」の 2 段。一覧はコマンドサーバー、中身はネットワーク印刷
 * サーバー経由だが、その非対称はサーバー側（host-spools.ts）が吸収するのでここでは見えない。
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
 * 帳票の復号 CCSID。**表示コード切替（カナ ⇄ 英）の向きを決めるのに要る**
 * ——「そのまま復号した字がどちらの読みか」はここでしか分からない。
 * 未設定なら既定（`DEFAULT_SPOOL_CCSID`）で、そちらは英小文字系。
 */
const spoolCcsid = computed(
  () => systemsStore.systems.find((x) => x.ref === props.system)?.spoolCcsid
);

/** 一覧の 1 行（サーバーの SpoolEntry と対） */
interface SpoolRow {
  jobName: string;
  jobUser: string;
  jobNumber: string;
  systemName: string;
  fileName: string;
  fileNumber: number;
  outputQueue: string;
  outputQueueLibrary: string;
  status: string;
  totalPages: number;
  userData: string;
  formType: string;
  dateOpened: string;
  timeOpened: string;
  size: number;
}
interface LogicalPage {
  rows: number;
  cols: number;
  lines: string[];
}

const rows = ref<SpoolRow[]>([]);
/**
 * 上限で切られたか。**総件数は出せない**——ホスト側（QGYOLSPL）が返す「総件数」は
 * 実際には返した件数と同値で、一致総数ではないため（実機で確認）。
 * よって「1234 件中」ではなく「先頭 N 件のみ」と断る。
 */
const truncated = ref(false);
const { visible: slowLoading, busy: loading, run } = useDelayedLoading();
const error = ref("");

// 選択中スプールの中身
const DEFAULT_SPOOL_MAX_BYTES = 256 * 1024;
const selected = ref<SpoolRow | undefined>();
const pages = ref<LogicalPage[]>([]);
const previewHtml = ref("");
const { busy: contentLoading, run: runContent } = useDelayedLoading();
const contentError = ref("");

interface SpoolWaitingMessage {
  messageId?: string;
  text: string;
  defaultReply?: string;
  messageType?: number;
  severity?: number;
}
interface SpoolAttributesView {
  format?: string;
  availableBytes?: number;
  jobCcsid?: number;
}
const waitingMsg = ref<SpoolWaitingMessage | undefined>();
const msgReply = ref("");
const msgNotice = ref("");
const spoolAttrs = ref<SpoolAttributesView | undefined>();

function isMessageWait(r: SpoolRow | undefined): boolean {
  if (!r) return false;
  const s = r.status.toUpperCase();
  return s.includes("MSGW") || s.includes("MESSAGE");
}

function isNonFallbackError(err: unknown): boolean {
  if (!(err instanceof HostApiError)) return false;
  return (
    err.status === 401 ||
    err.status === 403 ||
    err.status === 422 ||
    err.status === 504 ||
    err.code === "HOST_REJECTED" ||
    err.code === "HOST_TIMEOUT"
  );
}

/**
 * 進行中の要求を識別する通し番号。**古い応答に新しい表示を上書きさせないため**。
 *
 * 一覧も中身も毎回ホストへ新規接続する（秒単位かかる）ので、続けて操作すると
 * 応答が逆順で返りうる。素朴に書くと「見出しは B なのに本文は A」という、
 * 別のスプールの中身を別のファイル名で見せる状態になる——しかもエラーが出ないので気づけない。
 */
let listSeq = 0;
let contentSeq = 0;
let listController: AbortController | undefined;
let contentController: AbortController | undefined;

function cancelAll(): void {
  listController?.abort();
  listController = undefined;
  contentController?.abort();
  contentController = undefined;
}

onUnmounted(() => {
  cancelAll();
});

// 絞り込み（SpoolListFilter の 6 項目に 1:1 で対応）
const fUser = ref("");
const fOutq = ref("");
const fOutqLib = ref("");
const fStatus = ref("");
const fFormType = ref("");
const fUserData = ref("");

const {
  resizing: resizingCol,
  widthStyle,
  onDown: onColDown,
  onMove: onColMove,
  onUp: onColUp,
  reset: resetColWidth,
  clear: clearColWidths
} = useColumnWidths();

const COLUMNS = [
  "ファイル",
  "番号",
  "ジョブ",
  "ユーザー",
  "ジョブ番号",
  "OUTQ",
  "状態",
  "ページ",
  "作成日",
  "時刻",
  "ユーザーデータ"
] as const;

async function load(preserveNotice?: unknown): Promise<void> {
  if (!props.system) {
    error.value = MSG_SYSTEM_GONE;
    return;
  }
  const outq = fOutq.value.trim().toUpperCase();
  const outqLib = fOutqLib.value.trim().toUpperCase();
  if ((outq && !outqLib) || (!outq && outqLib)) {
    error.value = "OUTQ とライブラリーは両方指定するか両方空欄にしてください";
    return;
  }
  let credentials;
  try {
    credentials = hostCredentialsStore.requireFor(props.system);
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e);
    return;
  }
  listController?.abort();
  const controller = new AbortController();
  listController = controller;
  hostCredentialsStore.trackAbort(controller);
  error.value = "";
  selected.value = undefined;
  pages.value = [];
  previewHtml.value = "";
  contentError.value = "";
  waitingMsg.value = undefined;
  msgReply.value = "";
  if (preserveNotice !== true) msgNotice.value = "";
  spoolAttrs.value = undefined;
  clearColWidths();
  const seq = ++listSeq;
  await run(async () => {
    try {
      const data = await nativeHostApi.listSpools(
        props.system!,
        credentials,
        {
          ...(fUser.value.trim() ? { user: fUser.value.trim().toUpperCase() } : {}),
          ...(outq && outqLib ? { output_queue: outq, output_queue_library: outqLib } : {}),
          ...(fStatus.value ? { status: fStatus.value } : {}),
          ...(fFormType.value.trim() ? { form_type: fFormType.value.trim().toUpperCase() } : {}),
          ...(fUserData.value.trim() ? { user_data: fUserData.value.trim() } : {}),
          max_entries: 200
        } as Parameters<typeof nativeHostApi.listSpools>[2] & { status?: string },
        controller.signal
      );
      if (seq !== listSeq) return;
      rows.value = data.entries.map((e) => ({
        jobName: e.job_name,
        jobUser: e.job_user,
        jobNumber: e.job_number,
        systemName: e.system_name,
        fileName: e.name,
        fileNumber: e.spool_number,
        outputQueue: e.output_queue,
        outputQueueLibrary: e.output_queue_library,
        status: e.status,
        totalPages: e.total_pages,
        userData: e.user_data,
        formType: e.form_type,
        dateOpened: e.created_date,
        timeOpened: e.created_time,
        size: e.size_bytes
      }));
      truncated.value = data.completion !== "complete";
    } catch (e) {
      if (seq !== listSeq || isHostApiCancelled(e)) return;
      rows.value = [];
      truncated.value = false;
      error.value = e instanceof Error ? e.message : `取得に失敗しました: ${String(e)}`;
    } finally {
      hostCredentialsStore.untrackAbort(controller);
      if (listController === controller) listController = undefined;
    }
  });
}

/**
 * 1 行のセル値。**COLUMNS と同じ並び**にすること——列幅は位置で持っているため、
 * 片方だけ足すと見出しと中身がずれる。
 */
function cellsOf(r: SpoolRow): (string | number)[] {
  return [
    r.fileName,
    r.fileNumber,
    r.jobName,
    r.jobUser,
    r.jobNumber,
    `${r.outputQueueLibrary}/${r.outputQueue}`,
    r.status,
    r.totalPages,
    r.dateOpened,
    r.timeOpened,
    r.userData
  ];
}

async function select(r: SpoolRow): Promise<void> {
  if (!props.system) {
    contentError.value = MSG_SYSTEM_GONE;
    return;
  }
  let credentials;
  try {
    credentials = hostCredentialsStore.requireFor(props.system);
  } catch (e) {
    contentError.value = e instanceof Error ? e.message : String(e);
    return;
  }
  selected.value = r;
  contentError.value = "";
  pages.value = [];
  previewHtml.value = "";
  waitingMsg.value = undefined;
  msgReply.value = "";
  msgNotice.value = "";
  spoolAttrs.value = undefined;
  contentController?.abort();
  const controller = new AbortController();
  contentController = controller;
  hostCredentialsStore.trackAbort(controller);
  const seq = ++contentSeq;
  await runContent(async () => {
    try {
      if (isMessageWait(r)) {
        try {
          const msgRes = await (nativeHostApi as any).spoolMessage(
            props.system!,
            credentials,
            spoolIdentityOf(r),
            controller.signal
          );
          if (seq !== contentSeq) return;
          if (msgRes?.has_message) {
            waitingMsg.value = {
              ...(msgRes.message_id ? { messageId: msgRes.message_id } : {}),
              text: msgRes.text ?? "",
              ...(msgRes.default_reply !== undefined ? { defaultReply: msgRes.default_reply } : {}),
              ...(msgRes.message_type !== undefined ? { messageType: msgRes.message_type } : {}),
              ...(msgRes.severity !== undefined ? { severity: msgRes.severity } : {})
            };
            msgReply.value = msgRes.default_reply ?? "";
          }
        } catch (msgErr) {
          if (seq !== contentSeq || isHostApiCancelled(msgErr)) return;
          contentError.value =
            msgErr instanceof Error ? msgErr.message : `応答待ちメッセージの取得に失敗しました: ${String(msgErr)}`;
        }
      }
      try {
        const htmlRes = await nativeHostApi.spoolHtml(
          props.system!,
          credentials,
          spoolTargetOf(r),
          controller.signal
        );
        if (seq !== contentSeq) return;
        if (htmlRes.html) {
          previewHtml.value = htmlRes.html;
          return;
        }
      } catch (htmlErr) {
        if (seq !== contentSeq || isHostApiCancelled(htmlErr)) return;
        if (isNonFallbackError(htmlErr)) {
          throw htmlErr;
        }
        // Fall back to raw spool read if HTML rendering is unavailable.
      }
      const data = await nativeHostApi.readSpool(
        props.system!,
        credentials,
        {
          ...spoolIdentityOf(r),
          max_bytes: DEFAULT_SPOOL_MAX_BYTES
        },
        controller.signal
      );
      if (seq !== contentSeq) return;
      pages.value = decodeSpoolPages(data.bytes_base64);
    } catch (e) {
      if (seq !== contentSeq || isHostApiCancelled(e)) return;
      contentError.value = e instanceof Error ? e.message : `中身を取得できませんでした: ${String(e)}`;
    } finally {
      hostCredentialsStore.untrackAbort(controller);
      if (contentController === controller) contentController = undefined;
    }
  });
}

/**
 * 論理ページを 1 枚のテキストにする。
 * 改ページの区切りは**プリンターペインと同じ**にする——経路が違うだけで中身は同じものなので、
 * 見え方まで変えると別物に見えてしまう。
 */
const selectedText = computed(() =>
  pages.value
    .map((p) => p.lines.join("\n"))
    .join("\n" + "─".repeat(20) + " (改ページ) " + "─".repeat(20) + "\n")
);

function spoolIdentityOf(r: SpoolRow) {
  return {
    spool_name: r.fileName,
    spool_number: r.fileNumber,
    job_name: r.jobName,
    job_user: r.jobUser,
    job_number: r.jobNumber,
    system_name: r.systemName,
    created_date: r.dateOpened,
    created_time: r.timeOpened
  };
}

function spoolTargetOf(r: SpoolRow) {
  return {
    ...spoolIdentityOf(r),
    max_bytes: DEFAULT_SPOOL_MAX_BYTES,
    ...(spoolCcsid.value !== undefined ? { ccsid: spoolCcsid.value } : {})
  };
}

/** 選択中スプールの属性を取得する（Rust `POST /api/host/spool/attributes`）。 */
async function loadAttributes(): Promise<void> {
  const r = selected.value;
  if (!r || !props.system) return;
  let credentials;
  try {
    credentials = hostCredentialsStore.requireFor(props.system);
  } catch (e) {
    contentError.value = e instanceof Error ? e.message : String(e);
    return;
  }
  contentError.value = "";
  contentController?.abort();
  const controller = new AbortController();
  contentController = controller;
  hostCredentialsStore.trackAbort(controller);
  const seq = ++contentSeq;
  await runContent(async () => {
    try {
      const res = await (nativeHostApi as any).spoolAttributes(
        props.system!,
        credentials,
        spoolIdentityOf(r),
        controller.signal
      );
      if (seq !== contentSeq) return;
      spoolAttrs.value = {
        ...(res?.format !== undefined ? { format: res.format } : {}),
        ...(res?.available_bytes !== undefined ? { availableBytes: res.available_bytes } : {}),
        ...(res?.job_ccsid !== undefined ? { jobCcsid: res.job_ccsid } : {})
      };
    } catch (e) {
      if (seq !== contentSeq || isHostApiCancelled(e)) return;
      contentError.value = e instanceof Error ? e.message : `属性の取得に失敗しました: ${String(e)}`;
    } finally {
      hostCredentialsStore.untrackAbort(controller);
      if (contentController === controller) contentController = undefined;
    }
  });
}

/** 選択中スプールの応答待ちメッセージへ応答する（Rust `POST /api/host/spool/answer`）。 */
async function answerWaitingMessage(): Promise<void> {
  const r = selected.value;
  const reply = msgReply.value.trim();
  if (!r || !props.system || !reply) return;
  let credentials;
  try {
    credentials = hostCredentialsStore.requireFor(props.system);
  } catch (e) {
    contentError.value = e instanceof Error ? e.message : String(e);
    return;
  }
  contentError.value = "";
  msgNotice.value = "";
  contentController?.abort();
  const controller = new AbortController();
  contentController = controller;
  hostCredentialsStore.trackAbort(controller);
  const seq = ++contentSeq;
  await runContent(async () => {
    try {
      await (nativeHostApi as any).spoolAnswer(
        props.system!,
        credentials,
        { ...spoolIdentityOf(r), reply },
        controller.signal
      );
      if (seq !== contentSeq) return;
      waitingMsg.value = undefined;
      msgReply.value = "";
      msgNotice.value = "応答を送信しました";
      void load(true);
    } catch (e) {
      if (seq !== contentSeq || isHostApiCancelled(e)) return;
      contentError.value = e instanceof Error ? e.message : `メッセージへの応答に失敗しました: ${String(e)}`;
    } finally {
      hostCredentialsStore.untrackAbort(controller);
      if (contentController === controller) contentController = undefined;
    }
  });
}

/**
 * スプールをファイルに落とす（Rust `POST /api/host/spool/{pdf,html}`）。
 */
async function download(kind: "pdf" | "html"): Promise<void> {
  const r = selected.value;
  if (!r || !props.system) return;
  let credentials;
  try {
    credentials = hostCredentialsStore.requireFor(props.system);
  } catch (e) {
    contentError.value = e instanceof Error ? e.message : String(e);
    return;
  }
  contentError.value = "";
  contentController?.abort();
  const controller = new AbortController();
  contentController = controller;
  hostCredentialsStore.trackAbort(controller);
  await runContent(async () => {
    try {
      const target = spoolTargetOf(r);
      let blob: Blob;
      if (kind === "pdf") {
        const res = await nativeHostApi.spoolPdf(props.system!, credentials, target, controller.signal);
        const bytes = decodeBase64Bytes(res.pdf_base64) ?? new Uint8Array(0);
        blob = new Blob([bytes as BlobPart], { type: "application/pdf" });
      } else {
        const res = await nativeHostApi.spoolHtml(props.system!, credentials, target, controller.signal);
        blob = new Blob([res.html], { type: "text/html;charset=utf-8" });
      }
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = `${r.fileName}-${r.fileNumber}.${kind}`;
      a.click();
      URL.revokeObjectURL(url);
    } catch (e) {
      if (isHostApiCancelled(e)) return;
      contentError.value = e instanceof Error ? e.message : `ダウンロードに失敗しました: ${String(e)}`;
    } finally {
      hostCredentialsStore.untrackAbort(controller);
      if (contentController === controller) contentController = undefined;
    }
  });
}

/** スプール操作（保留・解放は `/api/host/action`、削除は `/api/host/spool/delete`） */
async function spoolAction(kind: "hold" | "release" | "delete"): Promise<void> {
  const r = selected.value;
  if (!r || !props.system) return;
  if (
    kind === "delete" &&
    typeof confirm === "function" &&
    !confirm(`スプール ${r.fileName} (#${r.fileNumber}) を削除しますか？`)
  ) {
    return;
  }
  let credentials;
  try {
    credentials = hostCredentialsStore.requireFor(props.system);
  } catch (e) {
    contentError.value = e instanceof Error ? e.message : String(e);
    return;
  }
  contentError.value = "";
  contentController?.abort();
  const controller = new AbortController();
  contentController = controller;
  hostCredentialsStore.trackAbort(controller);
  await runContent(async () => {
    try {
      if (kind === "delete") {
        await nativeHostApi.spoolDelete(props.system!, credentials, spoolTargetOf(r), controller.signal);
        selected.value = undefined;
        pages.value = [];
        previewHtml.value = "";
        waitingMsg.value = undefined;
        spoolAttrs.value = undefined;
      } else {
        const res = await nativeHostApi.hostAction(
          props.system!,
          credentials,
          {
            action: kind === "hold" ? "hold_spool" : "release_spool",
            job_name: r.jobName,
            job_user: r.jobUser,
            job_number: r.jobNumber,
            spool_name: r.fileName,
            spool_number: r.fileNumber
          },
          controller.signal
        );
        if (res.return_code !== 0) {
          const detail = res.messages
            .flatMap((m) => m.fields_base64.map(decodeBase64Utf8))
            .map((s) => s.replace(/[\u0000-\u001f]+/g, " ").trim())
            .filter(Boolean)
            .join(" / ");
          contentError.value = detail
            ? `スプール操作に失敗しました (RC=${res.return_code}): ${detail}`
            : `スプール操作に失敗しました (RC=${res.return_code})`;
          return;
        }
      }
      void load();
    } catch (e) {
      if (isHostApiCancelled(e)) return;
      contentError.value = e instanceof Error ? e.message : `スプール操作に失敗しました: ${String(e)}`;
    } finally {
      hostCredentialsStore.untrackAbort(controller);
      if (contentController === controller) contentController = undefined;
    }
  });
}

/**
 * 一覧と表示領域の分割。**SQL ペインと同じ操作**にする（境界を掴む・上下キー・最大化）。
 * 帳票は横にも縦にも長いので、表示だけを広げたい場面が多い。
 */
const split = usePaneSplit({ initial: 220, min: 80, max: 700 });

/**
 * 一覧の高さ。**v-show と :style を同じ要素へ併用しない**——v-show が付けた
 * `display: none` と :style の再適用がぶつかり、最大化を戻しても消えたままになる。
 * 表示/非表示も高さもこの 1 つの束で決める。
 */
const listStyle = computed(() => {
  if (!selected.value) return undefined;
  if (split.maximized.value) return { display: "none" };
  return { height: `${split.size.value ?? 0}px`, flex: "none" };
});

const sortCol = ref<number | undefined>(undefined);
const sortDir = ref<"asc" | "desc">("asc");
const collator = new Intl.Collator("ja", { numeric: true, sensitivity: "base" });

function toggleSort(ci: number): void {
  if (sortCol.value === ci) {
    sortDir.value = sortDir.value === "asc" ? "desc" : "asc";
  } else {
    sortCol.value = ci;
    sortDir.value = "asc";
  }
}

const sortedRows = computed(() => {
  const ci = sortCol.value;
  if (ci === undefined) return rows.value;
  const sign = sortDir.value === "asc" ? 1 : -1;
  return [...rows.value].sort((a, b) => {
    const va = cellsOf(a)[ci] ?? "";
    const vb = cellsOf(b)[ci] ?? "";
    if (typeof va === "number" && typeof vb === "number") return (va - vb) * sign;
    return collator.compare(String(va), String(vb)) * sign;
  });
});

function statusTone(val: unknown): string {
  const s = String(val ?? "").toUpperCase();
  if (s.includes("READY") || s.includes("PRINT")) return "accent";
  if (s.includes("HELD") || s.includes("OPEN")) return "warn";
  if (s.includes("MSG") || s.includes("MESSAGE")) return "danger";
  return "";
}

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
  <div class="spool-pane admin">
    <HostCredentialBar :system="props.system" :busy="loading || contentLoading" @cancel="cancelAll" />
    <header class="spool-header">
      <div class="spool-title-row">
        <h2>スプール</h2>
        <span v-if="rows.length > 0" class="app-badge">{{ rows.length }} 件</span>
        <span class="header-spacer"></span>
        <button class="btn-primary" :disabled="loading" @click="load">{{ loading ? "取得中…" : "取得" }}</button>
      </div>
      <div class="spool-filters">
        <label>
          ユーザー
          <input v-model="fUser" placeholder="空欄＝自分" size="10" @keyup.enter="load" />
        </label>
        <label>
          OUTQ
          <input v-model="fOutq" placeholder="*ALL" size="10" @keyup.enter="load" />
        </label>
        <label>
          ライブラリー
          <input v-model="fOutqLib" placeholder="*ALL" size="10" @keyup.enter="load" />
        </label>
        <label>
          状態
          <select v-model="fStatus">
            <option value="">すべて</option>
            <option value="*READY">READY</option>
            <option value="*HELD">HELD</option>
            <option value="*OPEN">OPEN</option>
            <option value="*CLOSED">CLOSED</option>
            <option value="*MESSAGE">MESSAGE_WAIT</option>
            <option value="*PRINTER">PRINTING</option>
          </select>
        </label>
        <label>
          帳票
          <input v-model="fFormType" placeholder="*ALL" size="8" @keyup.enter="load" />
        </label>
        <label>
          ユーザーデータ
          <input v-model="fUserData" placeholder="*ALL" size="8" @keyup.enter="load" />
        </label>
      </div>
    </header>

    <LoadingBar v-if="slowLoading" label="取得しています…" />
    <p v-if="msgNotice" class="app-banner ok spool-banner">{{ msgNotice }}</p>
    <p v-if="error" class="app-banner error spool-banner">{{ error }}</p>
    <!-- 打ち切りは黙って隠さない。全件見たと誤解させないため必ず断る -->
    <p v-if="truncated" class="app-banner warn spool-banner">
      先頭 {{ rows.length }} 件のみ表示しています（条件を絞り込んでください）
    </p>

    <div class="scroll" :style="listStyle">
      <table v-if="rows.length > 0">
        <thead>
          <tr>
            <th
              v-for="(c, ci) in COLUMNS"
              :key="c"
              :style="widthStyle(ci)"
              class="sortable-th"
              :class="{ active: sortCol === ci }"
              @click="toggleSort(ci)"
            >
              <span class="th-label">{{ c }}<span v-if="sortCol === ci" class="sort-mark">{{ sortDir === "asc" ? " ▲" : " ▼" }}</span></span>
              <span
                class="col-grip"
                :class="{ dragging: resizingCol === ci }"
                title="ドラッグで列幅を変えられます（ダブルクリックで戻す）"
                @click.stop
                @pointerdown="onColDown($event, ci)"
                @pointermove="onColMove"
                @pointerup="onColUp"
                @pointercancel="onColUp"
                @dblclick.stop="resetColWidth(ci)"
              ></span>
            </th>
          </tr>
        </thead>
        <tbody>
          <!-- 行を選ぶと中身を取る。キーボードでも操作できるようにする（マウス専用にしない） -->
          <tr
            v-for="r in sortedRows"
            :key="`${r.jobName}/${r.jobUser}/${r.jobNumber}/${r.fileName}/${r.fileNumber}`"
            :class="{ sel: selected === r }"
            tabindex="0"
            role="button"
            :aria-pressed="selected === r"
            @click="select(r)"
            @keydown.enter.prevent="select(r)"
            @keydown.space.prevent="select(r)"
          >
            <!-- 幅は th と td の**両方**に当てる。th だけだと max-width が既定のままで、
                 広げても隠れた文字が出てこない（useColumnWidths.ts:42-44） -->
            <td v-for="(v, ci) in cellsOf(r)" :key="ci" :style="widthStyle(ci)" :title="String(v)">
              <span v-if="COLUMNS[ci] === '状態' && v" class="app-badge" :class="statusTone(v)">{{ v }}</span>
              <template v-else>{{ v }}</template>
            </td>
          </tr>
        </tbody>
      </table>
      <p v-else-if="!loading && !error" class="empty">
        「取得」を押すとスプール一覧を表示します（空欄の条件は絞り込みません）
      </p>
    </div>

    <PaneSplitter
      v-if="selected && !split.maximized.value"
      :split="split"
      label="一覧の高さ"
    />

    <section v-if="selected" class="viewer">
      <div class="viewer-bar">
        <strong>{{ selected.fileName }}</strong>
        <span class="muted">
          {{ selected.jobName }}/{{ selected.jobUser }}/{{ selected.jobNumber }} ・
          {{ selected.totalPages }} ページ
        </span>
        <button class="max" :title="split.maximized.value ? '一覧を出す' : '表示を最大化する'"
          @click="split.toggleMaximize()">
          {{ split.maximized.value ? "◱ 元に戻す" : "⛶ 最大化" }}
        </button>
        <button :disabled="contentLoading" @click="loadAttributes">
          属性
        </button>
        <button :disabled="contentLoading" @click="download('pdf')">
          PDF
        </button>
        <button :disabled="contentLoading" @click="download('html')">
          HTML
        </button>
        <button :disabled="contentLoading" @click="spoolAction('hold')">
          保留
        </button>
        <button :disabled="contentLoading" @click="spoolAction('release')">
          解放
        </button>
        <button class="danger" :disabled="contentLoading" @click="spoolAction('delete')">
          削除
        </button>
      </div>
      <div v-if="spoolAttrs" class="spool-meta">
        <span v-if="spoolAttrs.format">形式: {{ spoolAttrs.format }}</span>
        <span v-if="spoolAttrs.availableBytes !== undefined">サイズ: {{ spoolAttrs.availableBytes }} バイト</span>
        <span v-if="spoolAttrs.jobCcsid !== undefined">ジョブ CCSID: {{ spoolAttrs.jobCcsid }}</span>
      </div>
      <div v-if="waitingMsg" class="spool-msgw">
        <div class="spool-msgw-text">
          <strong v-if="waitingMsg.messageId">{{ waitingMsg.messageId }}</strong>
          <span v-if="waitingMsg.severity !== undefined" class="muted">(重大度 {{ waitingMsg.severity }})</span>
          <span>{{ waitingMsg.text }}</span>
        </div>
        <div class="spool-msgw-reply">
          <input
            v-model="msgReply"
            type="text"
            size="16"
            :placeholder="waitingMsg.defaultReply ? `既定: ${waitingMsg.defaultReply}` : '応答を入力'"
            @keyup.enter="answerWaitingMessage"
          />
          <button :disabled="contentLoading || !msgReply.trim()" @click="answerWaitingMessage">応答</button>
        </div>
      </div>
      <p v-if="contentError" class="error">{{ contentError }}</p>
      <pre v-else-if="contentLoading" class="muted">読み込んでいます…</pre>
      <iframe
        v-else-if="previewHtml"
        class="spool-frame"
        :srcdoc="previewHtml"
        sandbox=""
        title="スプールプレビュー"
      />
      <!-- 本文は共用の `ReportText` へ（`⚙ 表示` のリンク化・フォントが効く）。
           カスケードの鍵はタブ ID——スプールはセッションを持たないため -->
      <ReportText v-else :session-id="tabId" :pages="pages" :ccsid="spoolCcsid" />
    </section>
  </div>
</template>

<style scoped>
/* ペイン自体はスクロールさせない。スクロールは .scroll と .viewer の中だけに閉じ込め、
   絞り込みの帯と列見出しが常に見えるようにする（UI-DESIGN「一覧表の列見出し」） */
.spool-pane {
  padding: 0;
  height: 100%;
  display: flex;
  flex-direction: column;
  min-height: 0;
  overflow: hidden;
  background: var(--paper);
}
.spool-header {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 8px 12px;
  background: var(--card);
  border-bottom: 1px solid var(--line);
  flex: none;
}
.spool-title-row {
  display: flex;
  align-items: center;
  gap: 8px;
}
.header-spacer { flex: 1; }
.spool-filters {
  display: flex;
  gap: 8px 12px;
  align-items: center;
  flex-wrap: wrap;
}
.spool-banner { margin: 6px 12px 0; flex: none; }
.scroll { flex: 1 1 auto; min-height: 0; overflow: auto; background: var(--card); }
h2 { margin: 0; font-size: 13px; font-family: var(--mono); font-weight: 700; }
label { display: inline-flex; gap: 5px; align-items: center; font-size: 12px; color: var(--muted); }
.sortable-th { cursor: pointer; user-select: none; }
.sortable-th:hover { color: var(--ink); }
.sortable-th.active { color: var(--accent); }
.sort-mark { font-size: 10px; }

/* 列幅は中身に合わせる（SqlPane と同じ）。width: 100% だと値の間が間延びする */
table { border-collapse: collapse; width: auto; table-layout: auto; }
th, td { border-bottom: 1px solid var(--line); padding: 5px 8px; text-align: left; font-size: 13px; }
th, td { max-width: 40ch; overflow: hidden; text-overflow: ellipsis; }
td { font-family: var(--mono); white-space: pre; }
/* 列見出しはスクロールしても残す。
   border-collapse: collapse では sticky にした th の罫線が一緒にスクロールして消えるため、
   罫線は border ではなく box-shadow で描く。背景色も必須——行に背景が無いので、
   無いと本文が透けて重なる（UI-DESIGN） */
th {
  color: var(--muted);
  font-weight: 600;
  font-size: 12px;
  font-family: var(--mono);
  position: sticky;
  top: 0;
  z-index: 1;
  background: var(--card);
  border-bottom: none;
  box-shadow: inset 0 -1px 0 var(--line);
}
/* 列の右端の掴み手。掴める幅は 8px 取る（1px の罫線ちょうどでは掴めない） */
.col-grip {
  position: absolute;
  top: 0;
  right: 0;
  bottom: 0;
  width: 8px;
  cursor: col-resize;
  touch-action: none;
  z-index: 2;
}
.col-grip::after {
  content: "";
  position: absolute;
  top: 3px;
  bottom: 3px;
  left: 3px;
  width: 2px;
  background: transparent;
}
thead th:hover .col-grip::after,
.col-grip.dragging::after { background: var(--accent); }

tbody tr { cursor: pointer; }
tbody tr:hover { background: var(--accent-soft); }
tbody tr.sel { background: var(--accent-soft); }

/* 中身の表示。一覧と同じくここだけをスクロールさせる */
.viewer { flex: 1 1 auto; min-height: 0; display: flex; flex-direction: column; border-top: 1px solid var(--line); background: var(--card); }
.viewer-bar { display: flex; gap: 8px; align-items: center; flex-wrap: wrap; padding: 8px 12px; background: var(--surface-subtle); border-bottom: 1px solid var(--line); flex: none; }
/* 右寄せは最大化ボタンから。PDF はその隣に並べる */
.viewer-bar .max { margin-left: auto; }
/* **本文と読み込み中の両方を掴む。** `ReportText` のルートは `<pre>` から
   `<div class="report">` になった（SO/SI の印を重ねる基準を行ごとに持つため）。
   ここが `pre` だけだと**スクロールも等幅も外れる**——実際に外れて、
   スプール側のスクロールバーが消えた（利用者の指摘）。 */
.viewer .report,
.viewer pre {
  flex: 1 1 auto;
  min-height: 0;
  overflow: auto;
  margin: 0;
  /* 帳票は桁揃えが命。日本語対応の等幅（半角:全角=1:2）で桁を保つ（--screen-mono） */
  font-family: var(--screen-mono);
  font-size: 12px;
  white-space: pre;
}
.spool-frame {
  flex: 1 1 auto;
  min-height: 0;
  width: 100%;
  border: 0;
  background: #fff;
}
.muted { color: var(--muted); font-size: 12px; }
.spool-meta {
  display: flex;
  gap: 12px;
  flex-wrap: wrap;
  font-size: 12px;
  color: var(--muted);
  padding: 2px 0 6px;
  flex: none;
}
.spool-msgw {
  display: flex;
  gap: 10px;
  align-items: center;
  justify-content: space-between;
  flex-wrap: wrap;
  padding: 6px 8px;
  margin-bottom: 6px;
  border: 1px solid var(--line);
  border-radius: 4px;
  background: var(--card);
  font-size: 12px;
  flex: none;
}
.spool-msgw-text {
  display: flex;
  gap: 6px;
  align-items: baseline;
  flex-wrap: wrap;
}
.spool-msgw-reply {
  display: flex;
  gap: 6px;
  align-items: center;
}
.truncated { color: var(--muted); font-size: 12px; margin: 0 0 6px; }
.error { color: #c62828; }
.empty { color: var(--muted); text-align: center; }
</style>
