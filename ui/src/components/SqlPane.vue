<script setup lang="ts">
import { MSG_SYSTEM_GONE } from "../composables/opMessages.js";
import { ref, computed, watch, nextTick, onUnmounted } from "vue";
import { hostCredentialsStore } from "../stores/hostCredentials.js";
import { isHostApiCancelled, nativeHostApi } from "../native/host-api.js";
import HostCredentialBar from "./HostCredentialBar.vue";
import LoadingBar from "./LoadingBar.vue";
import PaneSplitter from "./PaneSplitter.vue";
import { usePaneSplit } from "../composables/usePaneSplit.js";
import { useDelayedLoading } from "../composables/useDelayedLoading.js";
import { csvBlob, csvFileName, toCsv } from "../csv.js";
// 型は在り処（`@ts5250/hostserver`）から。`import type` なのでバンドルに入らない
import type { LobPlaceholder } from "@ts5250/hostserver";
import { splitSqlStatements, summarizeSql } from "@ts5250/base";
import PlanViewer from "./PlanViewer.vue";
import {
  explainSql,
  runSql,
  type CaptureMode,
  type IndexAdvice,
  type QueryPlan
} from "../planApi.js";
import { pushHistory } from "../planStore.js";
import {
  MSG_PLAN_MODE_RUN,
  MSG_PLAN_MODE_NO_ROWS,
  MSG_PLAN_MODE_RUN_HINT,
  MSG_PLAN_MODE_NO_ROWS_HINT
} from "../composables/opMessages.js";
import SqlLogPanel from "./SqlLogPanel.vue";
import SqlCompletion from "./SqlCompletion.vue";
import { toggleLineComment, indentLines, outdentLines } from "../sqlEdit.js";
import { isTablePosition, qualifierAt, resolveQualifier, tableRefsOf } from "../sqlRefs.js";
import { fetchColumns, fetchTables, type Candidate, type CandidateKind } from "../sqlColumns.js";
import { caretPosition } from "../composables/caretPosition.js";
import SqlResultTable from "./SqlResultTable.vue";
import { appendSqlLog, type SqlLogEntry } from "../sqlLog.js";

/**
 * SQL の実行と CSV ダウンロード（ACS のデータ転送に相当する入り口）。
 *
 * 一覧ペインと同じ「特殊なタブ ID」方式で開く（`sql:query`）。
 * 取得できる範囲は IBM i の権限が決めるため、アプリ側で追加の制限は掛けない。
 *
 * **SELECT だけでなく、結果を返さない文（INSERT / UPDATE / DELETE / CREATE …）も実行できる**
 * （`20260730-sql-non-query-statements`）。振り分けは**サーバーが行う**ので、ここでは
 * 応答の `kind` を見て「表を出す」か「行数・完了を出す」かを選ぶだけ。
 * ⚠ **書き込みは取り消せない**（コミットメント制御を使っていない）。
 *
 * **`;` で区切れば複数の文を順に実行する**。結果を返した文ごとに結果領域のタブを積み、
 * 表示中のタブに対して列幅・CSV・読み足しが働く。失敗したらそこで止め、
 * 何番目の文かを添える（後続は投げない）。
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
const props = defineProps<{ tabId: string; active?: boolean; system?: string; initialSql?: string }>();

interface Column {
  name: string;
  typeName: string;
  nullable: boolean;
}
// LOB は**実体の型**を使う。`{ kind: "lob" }` とだけ書くと `SqlResultTable` の
// `Row` と構造が食い違い、prop として渡せない（vue-tsc TS2719）
type Row = Record<string, string | number | boolean | null | LobPlaceholder>;

// 保存された SQL は入力欄へ置くだけ。実行は利用者の操作でのみ行う。
const sql = ref(props.initialSql ?? "");
/** 1 度に取得する件数。**上限ではなく 1 回の読み足し量** */
const pageSize = ref(200);
const PAGE_SIZES = [50, 200, 500, 1000] as const;
/** LOB の中身も取るか。**既定オフ**——大きな LOB を無自覚に引かないため */
const fetchLob = ref(false);
/**
 * 結果タブ。**`;` 区切りの文ごとに 1 つ**積む。
 *
 * 表示に関わる状態（列・行・続き・期限切れ）はすべてここに持ち、
 * 画面は「表示中のタブ」から引く。単一文のときはタブが 1 つになるだけで、
 * 見え方は今までと変わらない（タブ帯は 2 つ以上のときだけ出す）。
 */
interface ResultTab {
  id: string;
  /** 何番目の文か（1 起点） */
  index: number;
  /** 実行した文。見出しの要約と CSV のファイル名に使う */
  sql: string;
  columns: Column[];
  rows: Row[];
  hasMore: boolean;
  nextOffset?: number;
  resultSetId: string;
  expired: boolean;
  /**
   * 結果を返さない文（DML / DDL）の実行結果。**これがあるタブは表の代わりにこれを出す**。
   * 行が 0 件の SELECT と区別するために、`rows.length` ではなくこの有無で見分ける。
   */
  execute?: ExecuteInfo;
}

/** 非クエリ文の実行結果（サーバーの `kind: "execute"` 応答） */
interface ExecuteInfo {
  /** 影響した行数。`hasRowCount` が false のときは意味を持たない */
  updateCount: number;
  /** 影響行数に意味があるか（DML なら true。DDL は false） */
  hasRowCount: boolean;
  /** 警告つき成功（`7905` など）。**捨てると「作られたのに何も言われない」になる** */
  warning?: { sqlCode: number; sqlState: string };
  /**
   * `CALL P(…, ?)` の出力パラメーター（`?` と同じ並び）。
   * **これが手続きの結果そのもの**なので、出さないと呼んだ意味が分からない。
   */
  outputs?: (string | number | boolean | null)[];
  /**
   * 手続きが返した結果セットの数（`CALL` で `SQLCODE +466`）。
   * **表に出せるのは 1 個目だけ**なので、2 個以上あることは文章で言う——
   * 黙って 1 個目だけ出すと「全部見た」と思わせてしまう。
   */
  resultSets?: number;
  /** 結果セットを上限で切ったか（続きは取りに行けない） */
  truncated?: boolean;
}

const tabs = ref<ResultTab[]>([]);
const activeTabId = ref("");
let tabSeq = 0;

const activeTab = computed(() => tabs.value.find((t) => t.id === activeTabId.value));
/** 以下は「表示中のタブ」から引く。テンプレートと既存の処理をそのまま使えるようにするため */
const columns = computed<Column[]>(() => activeTab.value?.columns ?? []);
const rows = computed<Row[]>(() => activeTab.value?.rows ?? []);
const hasMore = computed(() => activeTab.value?.hasMore ?? false);
/**
 * 表示中のタブが「結果を返さない文」なら、その実行結果。
 * **行が 0 件の SELECT と混ぜない**ためにタブの `execute` の有無で見る。
 */
const executeInfo = computed(() => activeTab.value?.execute);
/**
 * 行数に意味がある文は件数を、意味が無い文（DDL）は完了だけを伝える。
 *
 * **手続きの結果セットは数を必ず言う。** 表に出せるのは 1 個目だけなので、
 * 2 個以上あることを黙っていると「全部見た」と思わせてしまう。
 * 上限で切ったことも同じ理由で言う（続きは取りに行けない）。
 */
const executeMessage = computed(() => {
  const e = executeInfo.value;
  if (!e) return "";
  const head = e.hasRowCount ? `${e.updateCount} 行に影響しました。` : "実行しました。";
  if (e.resultSets === undefined) return head;
  // **取れないことまで言う。** 「1 個目を表示」だけだと、2 個目を出す操作を探させてしまう
  // ——ホストがこの経路に 1 個目しか出さない（`execute.ts` の注記。実機で確認済み）
  const many =
    e.resultSets > 1
      ? `結果セット ${e.resultSets} 個のうち 1 個目を表示しています（2 個目以降はこの経路では取得できません）。`
      : "結果セットを表示しています。";
  const cut = e.truncated ? `先頭 ${rows.value.length} 件だけです（続きは取得しません）。` : "";
  return `${head}${many}${cut}`;
});
const resultSetId = computed(() => activeTab.value?.resultSetId ?? "");
const expired = computed(() => activeTab.value?.expired ?? false);
const loadingMore = ref(false);
const executed = ref(false);
const { visible: slowLoading, busy: loading, run } = useDelayedLoading();
const error = ref("");
/** SQLCODE / SQLSTATE。これが無いと文法誤りと権限不足を区別できない */
const sqlDetail = ref("");

/** フッターに出す直近の 1 件（開かなくても最後の結果が分かるように） */
const lastLog = computed<SqlLogEntry | undefined>(() => logEntries.value[logEntries.value.length - 1]);

const canRun = computed(
  () => !loading.value && sql.value.trim().length > 0 && Boolean(props.system)
);

// ---- 実行計画（Visual Explain 相当。`20260802-sql-visual-explain`） ----

/**
 * 採った計画。**結果タブと同じ帯の「実行計画」タブ**に出す。
 *
 * 以前は SQL 欄と結果表の**間**に挟んだパネルだったが、`.sql-pane` は縦積みで
 * 掴める境界が「SQL 欄／結果欄」の 1 本しか無く、挟まれた段は伸び縮みさせられない。
 * `max-height: 60vh` の内側でグラフがほとんど見えなかった（利用者の指摘）。
 * タブにすれば結果表と**同じ領域**を丸ごと使うので、既存の境界ドラッグと
 * 「最大化」がそのまま計画にも効く（新しい操作を覚えさせない）。
 */
const plan = ref<QueryPlan | undefined>();
/**
 * 同じ採取に含まれる文の一覧（実行順）。**手続きの `CALL` は中のカーソルごとに別の文**に
 * なるので、2 本目以降はここに入る。普通の SELECT では空のまま。
 */
const plans = ref<QueryPlan[]>([]);
/** いま見ている文（`plans` の位置） */
const planIndex = ref(0);
/** 画面に出す計画。選択が無ければ採取の主計画 */
const shownPlan = computed<QueryPlan | undefined>(() => plans.value[planIndex.value] ?? plan.value);
const planBusy = ref(false);
const planError = ref("");
/** 計画タブが帯にあるか。**閉じるまで残す**——結果を見てから計画へ戻れるように */
const planOpen = ref(false);
/** 計画タブの ID。結果タブは `tab-N` なので衝突しない */
const PLAN_TAB_ID = "plan";
/** いま計画タブを見ているか。**結果側の描画はこれで抑える**（同じ領域を奪い合う） */
const planActive = computed(() => planOpen.value && activeTabId.value === PLAN_TAB_ID);

/**
 * `行を返さず計画` は SELECT 系でしか使えない（`capturePlan` が非クエリ文を拒む）が、
 * **こちらの推測でボタンを塞がない。**
 *
 * `docs/UI-DESIGN.md` /（AGENTS.md「UI デザインガイド」）:
 * 「環境の検出結果で選択肢を塞がない。**印を出すに留め、選ばせて結果で分からせる**」。
 * 文種の判定は本来 hostserver 側にある純関数で、web-ui に写すと**同じ判定が 2 か所**になる
 * （`db-decode.ts` がまさにそれで事故った）。サーバーは
 * 「行を返さずに計画だけ取るモードは SELECT 系の文でのみ使えます」と明示して断るので、
 * **押せるようにしておいて結果で分からせる**方が、判定の重複も塞ぎ過ぎも避けられる。
 */

/**
 * 計画を採る。
 *
 * **`no-rows` を「実行しない」と呼ばない**——IBM i に文を実行せずに計画だけ得る経路は無く
 * （research F7）、行を返さないだけで文はホストで実行される。
 */
async function explain(mode: CaptureMode): Promise<void> {
  if (!props.system) {
    error.value = MSG_SYSTEM_GONE;
    return;
  }
  const text = sql.value.trim();
  if (!text) return;
  planController?.abort();
  const controller = new AbortController();
  planController = controller;
  hostCredentialsStore.trackAbort(controller);
  error.value = "";
  planError.value = "";
  planBusy.value = true;
  planOpen.value = true;
  activeTabId.value = PLAN_TAB_ID;
  await run(async () => {
    try {
      const res = await explainSql({
        source: props.system!,
        sql: text,
        mode,
        maxRows: pageSize.value,
        signal: controller.signal
      });
      if (controller.signal.aborted) return;
      plan.value = res.plan;
      plans.value = res.plans ?? [];
      planIndex.value = res.primaryIndex ?? 0;
      pushHistory(res.plan);
    } catch (e) {
      if (isHostApiCancelled(e)) return;
      planError.value = e instanceof Error ? e.message : String(e);
    } finally {
      hostCredentialsStore.untrackAbort(controller);
      if (planController === controller) planController = undefined;
      planBusy.value = false;
    }
  });
}

/**
 * 計画タブを閉じる。**採った計画も捨てる**（帯だけ残しても開き直せない）。
 * 履歴（`planStore`）には積んであるので、見返したいときは実行計画ペインから開ける。
 */
function closePlan(): void {
  planOpen.value = false;
  plan.value = undefined;
  plans.value = [];
  planIndex.value = 0;
  planError.value = "";
  // 見ていたタブが消えるので結果の先頭へ戻す（結果が無ければ空＝案内文に戻る）
  if (activeTabId.value === PLAN_TAB_ID) activeTabId.value = tabs.value[0]?.id ?? "";
}

/**
 * 助言の索引を作る。**専用の入口を作らず既存の SQL 経路へ送る**——
 * SQL 欄に同じ文を打てば通るので新しい権限を増やさず、監査もそのまま乗る。
 */
async function createIndex(advice: IndexAdvice): Promise<void> {
  if (!props.system) throw new Error(MSG_SYSTEM_GONE);
  await runSql({ source: props.system, sql: advice.createStatement });
}

/**
 * 実行ログ。**フッターのボタンで開く**（5250 セッションの操作ログと同じ作法）。
 * 状態はここが持ち、パネルは結果領域に重ねる。
 *
 * ⚠ SQL 文をそのまま持つので、**サーバーへは送らない**（`sqlLog.ts` の理由）。
 */
const logEntries = ref<SqlLogEntry[]>([]);
const showHint = ref(false);
const logOpen = ref(false);

function record(e: Omit<SqlLogEntry, "id" | "ts">): void {
  logEntries.value = appendSqlLog(logEntries.value, { ...e, ts: Date.now() });
}

interface ConnectionInfo {
  job?: string;
  host?: string;
  port?: number;
  reused?: boolean;
  ms?: number;
}

/**
 * いまこのペインの後ろにあるホスト接続。フッターに出す。
 *
 * **使い回し（reused）でも更新する**——ログ行と違って「いつ張り直したか」ではなく
 * 「いまどのジョブに繋がっているか」を示すので、毎回の応答が最新の答えになる。
 */
const conn = ref<ConnectionInfo | undefined>();
/** フッター用の接続先表記（host:port）。ホスト不明なら出さない */
const connTarget = computed(() => (conn.value?.host ? `${conn.value.host}:${conn.value.port ?? "?"}` : ""));

/**
 * 接続の確立を記録する。**張り直したときだけ**——使い回した場合は接続が
 * 起きていないので出さない（毎回同じ行が並ぶと本当に張り直した回が埋もれる）。
 */
function recordConnection(info: ConnectionInfo | undefined): void {
  // ログに出すかとは別に、フッターの表示は常に最新へ更新する
  if (info) conn.value = info;
  if (!info || info.reused) return;
  record({
    kind: "connect",
    sql: "",
    status: "ok",
    ms: info.ms ?? 0,
    ...(info.job ? { job: info.job } : {}),
    ...(info.host ? { target: `${info.host}:${info.port ?? "?"}` } : {})
  });
}

/**
 * 接続を先に暖めておく。
 *
 * ホストへの接続確立に約 4.6 秒かかる（うち 2.1 秒は database ポートの
 * TLS ハンドシェイクで、こちらでは短くできない）。**利用者が SQL を打っている間**に
 * 済ませておけば、「実行」を押してからの待ちが SQL 本体ぶんだけになる。
 *
 * 失敗しても実行時に開き直せばよいので、**画面には何も出さない**。
 */
let activeController: AbortController | undefined;
let planController: AbortController | undefined;
let execSeq = 0;

function cancelExecute(): void {
  activeController?.abort();
  activeController = undefined;
  planController?.abort();
  planController = undefined;
}

async function releaseResultSets(): Promise<void> {
  cancelExecute();
  for (const t of tabs.value) t.resultSetId = "";
}

onUnmounted(() => {
  cancelExecute();
});

async function execute(): Promise<void> {
  if (!props.system) {
    error.value = MSG_SYSTEM_GONE;
    return;
  }
  const statements = splitSqlStatements(sql.value);
  if (statements.length === 0) return;
  let credentials;
  try {
    credentials = hostCredentialsStore.requireFor(props.system);
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e);
    return;
  }
  error.value = "";
  sqlDetail.value = "";
  await releaseResultSets();
  tabs.value = [];
  activeTabId.value = "";
  executed.value = true;
  const seq = ++execSeq;

  await run(async () => {
    for (const [i, statement] of statements.entries()) {
      if (seq !== execSeq) return;
      const ok = await executeOne(statement.sql, i + 1, statements.length, credentials, seq);
      if (!ok) return;
    }
  });
}

async function executeOne(
  one: string,
  position: number,
  total: number,
  credentials: ReturnType<typeof hostCredentialsStore.requireFor>,
  seq: number
): Promise<boolean> {
  const started = Date.now();
  const where = total > 1 ? `${position} 番目の文: ` : "";
  const controller = new AbortController();
  activeController = controller;
  hostCredentialsStore.trackAbort(controller);
  try {
    const data = await nativeHostApi.querySql(
      props.system!,
      credentials,
      { sql: one, max_rows: pageSize.value, fetch_lob: fetchLob.value },
      controller.signal
    );
    if (seq !== execSeq) return false;
    const seen = new Map<string, number>();
    const rawCols =
      data.columns.length > 0
        ? data.columns
        : (data.rows[0]?.map((_, i) => ({ name: `COL_${i + 1}`, type_code: 0 })) ?? []);
    const columns: Column[] = rawCols.map((c, idx) => {
      const base = c.name || `COL_${idx + 1}`;
      const count = seen.get(base) ?? 0;
      seen.set(base, count + 1);
      return {
        name: count === 0 ? base : `${base}_${count + 1}`,
        typeName: String(c.type_code),
        nullable: true
      };
    });
    const mappedRows: Row[] = data.rows.map((vals) => {
      const obj: Row = {};
      for (let i = 0; i < columns.length; i++) {
        const v = vals[i];
        obj[columns[i]!.name] =
          v === null || v === undefined || typeof v === "string" || typeof v === "number" || typeof v === "boolean"
            ? (v ?? null)
            : JSON.stringify(v);
      }
      return obj;
    });
    const statementKind = (data as { statement_kind?: string }).statement_kind;
    const isExecute =
      columns.length === 0 &&
      (data.update_count !== null || statementKind === "change" || statementKind === "call");
    const tab: ResultTab = {
      id: `tab-${++tabSeq}`,
      index: position,
      sql: one,
      columns,
      rows: mappedRows,
      hasMore: Boolean(data.truncated),
      ...(data.next_offset !== undefined ? { nextOffset: data.next_offset } : {}),
      resultSetId: "",
      expired: false,
      ...(isExecute
        ? {
            execute: {
              updateCount: Number(data.update_count ?? 0),
              hasRowCount: data.update_count !== null,
              ...(data.truncated ? { truncated: true } : {})
            }
          }
        : {})
    };
    tabs.value = [...tabs.value, tab];
    if (!activeTabId.value) activeTabId.value = tab.id;
    record({
      kind: "run",
      sql: one,
      status: "ok",
      ms: Date.now() - started,
      ...(tab.execute ? { rowCount: tab.execute.updateCount } : { rowCount: tab.rows.length }),
      hasMore: Boolean(data.truncated)
    });
    return true;
  } catch (e) {
    if (seq !== execSeq || isHostApiCancelled(e)) return false;
    error.value = `${where}${e instanceof Error ? e.message : `実行に失敗しました: ${String(e)}`}`;
    record({ kind: "run", sql: one, status: "error", ms: Date.now() - started, detail: String(error.value) });
    return false;
  } finally {
    hostCredentialsStore.untrackAbort(controller);
    if (activeController === controller) activeController = undefined;
  }
}

function selectTab(id: string): void {
  activeTabId.value = id;
}

async function loadMore(): Promise<void> {
  if (!props.system || loadingMore.value) return;
  const tab = activeTab.value;
  if (!tab || !tab.hasMore || tab.expired) return;
  let credentials;
  try {
    credentials = hostCredentialsStore.requireFor(props.system);
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e);
    return;
  }
  const started = Date.now();
  const offset = tab.nextOffset ?? tab.rows.length;
  loadingMore.value = true;
  error.value = "";
  const controller = new AbortController();
  activeController = controller;
  hostCredentialsStore.trackAbort(controller);
  try {
    const data = await nativeHostApi.querySql(
      props.system,
      credentials,
      { sql: tab.sql, max_rows: pageSize.value, offset, fetch_lob: fetchLob.value },
      controller.signal
    );
    const cols = tab.columns;
    const appended: Row[] = data.rows.map((vals) => {
      const obj: Row = {};
      for (let i = 0; i < cols.length; i++) {
        const v = vals[i];
        obj[cols[i]!.name] =
          v === null || v === undefined || typeof v === "string" || typeof v === "number" || typeof v === "boolean"
            ? (v ?? null)
            : JSON.stringify(v);
      }
      return obj;
    });
    tab.rows = [...tab.rows, ...appended];
    tab.hasMore = Boolean(data.truncated && data.next_offset !== undefined);
    if (data.next_offset !== undefined) {
      tab.nextOffset = data.next_offset;
    } else {
      delete tab.nextOffset;
    }
    record({
      kind: "more",
      sql: tab.sql,
      status: "ok",
      ms: Date.now() - started,
      rowCount: appended.length,
      hasMore: tab.hasMore
    });
  } catch (e) {
    if (isHostApiCancelled(e)) return;
    error.value = e instanceof Error ? e.message : `追加読み込みに失敗しました: ${String(e)}`;
    record({
      kind: "more",
      sql: tab.sql,
      status: "error",
      ms: Date.now() - started,
      detail: String(error.value)
    });
  } finally {
    hostCredentialsStore.untrackAbort(controller);
    if (activeController === controller) activeController = undefined;
    loadingMore.value = false;
  }
}



// ---- SQL 欄のキー操作と列の補完 ----

/**
 * 入力欄の実体。**選択範囲を戻すのに要る**——`v-model` で書き換えると
 * キャレットが末尾へ飛ぶので、更新後に自分で置き直す。
 */
const editor = ref<HTMLTextAreaElement | undefined>();

/**
 * 編集結果を流し込む。**`nextTick` を挟んでから選択を戻す**——
 * `sql.value` を変えた時点ではまだ DOM に反映されておらず、先に位置を書いても消える。
 */
async function applyEdit(result: { text: string; start: number; end: number }): Promise<void> {
  sql.value = result.text;
  await nextTick();
  const el = editor.value;
  if (!el) return;
  el.selectionStart = result.start;
  el.selectionEnd = result.end;
}

/**
 * 補完の候補。`.` を打つと出る。
 *
 * - `別名.` / `表名.` … その表の**列**
 * - `ライブラリー.` … そのライブラリーの**表**
 *
 * **`textarea` のままにする**（CodeMirror 等は入れない。AGENTS.md のバンドル規律）。
 * 候補は入力欄に重ねた別の箱で、キーはこちらで捌く——候補側にフォーカスを渡すと
 * 日本語の変換中に確定してしまう。
 */
const completion = ref<
  { items: Candidate[]; kind: CandidateKind; index: number; left: number; top: number } | undefined
>();
/** いま出ている候補が置き換える範囲（`.` の次〜キャレット） */
let completionRange: { from: number; to: number } | undefined;
/** 打鍵のたびに前の問い合わせが後から返って上書きしないための世代番号 */
let completionSeq = 0;

function closeCompletion(): void {
  completion.value = undefined;
  completionRange = undefined;
  // **返ってきた結果を捨てる**（閉じたあとに前の問い合わせが開き直さないように）
  completionSeq += 1;
}

/**
 * キャレットの手前を見て候補を出す。**`.` の直後と、その後の打ち足しの両方**で走る。
 *
 * 表が解けない・列が引けないときは**黙って閉じる**——候補が出ないだけで、
 * SQL を書く手は止めない。
 */
async function updateCompletion(): Promise<void> {
  const el = editor.value;
  if (!el || !props.system) return closeCompletion();
  const caret = el.selectionEnd;
  // 範囲選択中は出さない（選択を潰す操作になる）
  if (el.selectionStart !== caret) return closeCompletion();
  const q = qualifierAt(sql.value, caret);
  if (!q) return closeCompletion();

  /**
   * 列か表かを決める。
   *
   * **表を書く位置（`FROM ライブラリー.`）は先に弾く**——`tableRefsOf` から見ると
   * `FROM TESTLIB` は表 1 つに見えるので、素直に解くと「`TESTLIB` という表の列」を
   * 引きに行って空振りする。それ以外は別名・表名で解き、解けなければ
   * ライブラリーとみなす（`WHERE TESTLIB.` のような書き方も拾える）。
   */
  const ref = isTablePosition(sql.value, q.start)
    ? undefined
    : resolveQualifier(tableRefsOf(sql.value), q.qualifier);
  const kind: CandidateKind = ref ? "column" : "table";

  const seq = ++completionSeq;
  const found = ref
    ? await fetchColumns(props.system, ref)
    : await fetchTables(props.system, q.qualifier);
  // 打鍵が進んでいたら捨てる
  if (seq !== completionSeq) return;
  const prefix = q.prefix.toUpperCase();
  const items = found.filter((c) => c.name.toUpperCase().startsWith(prefix)).slice(0, 50);
  if (items.length === 0) return closeCompletion();

  const at = caretPosition(el, q.from);
  completionRange = { from: q.from, to: q.to };
  completion.value = { items, kind, index: 0, left: at.left, top: at.top + at.height };
}

/** 候補を確定する。**`.` の後ろに打ちかけていた文字を置き換える** */
async function pickCompletion(item: Candidate): Promise<void> {
  const range = completionRange;
  if (!range) return;
  const text = sql.value.slice(0, range.from) + item.name + sql.value.slice(range.to);
  const caret = range.from + item.name.length;
  closeCompletion();
  await applyEdit({ text, start: caret, end: caret });
  editor.value?.focus();
}

function moveCompletion(delta: number): void {
  const c = completion.value;
  if (!c) return;
  c.index = (c.index + delta + c.items.length) % c.items.length;
}

/**
 * SQL 欄のキー操作。
 *
 * - Ctrl+Enter … 実行（`textarea` なので Enter は改行のまま残す）
 * - Ctrl+/ … 選択行のコメントを切り替え
 * - Tab / Shift+Tab … インデントの追加・削除
 * - 候補が出ている間は ↑↓ / Enter / Tab / Esc が候補側の操作になる
 *
 * ⚠ **Tab を奪うとキーボードだけで欄から出られなくなる。** Esc で候補を閉じたうえで、
 * **Esc の直後の Tab は素通しする**（`escaped`）ことで逃げ道を残す。
 */
let escaped = false;

function onKeydown(e: KeyboardEvent): void {
  const el = editor.value;
  const c = completion.value;

  if (c) {
    if (e.key === "ArrowDown") return e.preventDefault(), moveCompletion(1);
    if (e.key === "ArrowUp") return e.preventDefault(), moveCompletion(-1);
    if (e.key === "Enter" || e.key === "Tab") {
      // **変換中の Enter は取らない**（日本語入力の確定を横取りしない）
      if (e.isComposing) return;
      e.preventDefault();
      void pickCompletion(c.items[c.index]!);
      return;
    }
    if (e.key === "Escape") {
      e.preventDefault();
      closeCompletion();
      return;
    }
  }

  if (e.key === "Escape") {
    // 次の Tab を素通しさせる（フォーカスの逃げ道）
    escaped = true;
    return;
  }

  if (e.key === "Enter" && (e.ctrlKey || e.metaKey) && canRun.value) {
    e.preventDefault();
    void execute();
    return;
  }

  // `/` は配列によって `.` などになるが、`code` は物理キーなので両方見る
  if ((e.ctrlKey || e.metaKey) && (e.key === "/" || e.code === "Slash") && el) {
    e.preventDefault();
    void applyEdit(toggleLineComment(sql.value, el.selectionStart, el.selectionEnd));
    return;
  }

  if (e.key === "Tab" && el) {
    if (escaped) {
      // Esc の直後だけは素通し（欄から出る）
      escaped = false;
      return;
    }
    e.preventDefault();
    const edit = e.shiftKey
      ? outdentLines(sql.value, el.selectionStart, el.selectionEnd)
      : indentLines(sql.value, el.selectionStart, el.selectionEnd);
    void applyEdit(edit);
    return;
  }

  escaped = false;
}

/** 打つたび・動くたびに候補を出し直す。**閉じる判断もここ**（`.` から離れたら消える） */
function onEditorInput(): void {
  void updateCompletion();
}

/**
 * SQL 欄と結果欄の境界。**スプールペインと同じ操作**にするため共通化してある
 * （境界を掴む・上下キー・結果の最大化）。
 */
const split = usePaneSplit({ initial: 110, min: 60, max: 600 });

/**
 * **複数のクエリを持ち、左の一覧で切り替える。**
 *
 * 1 本の SQL を書き換えながら使うと、前の結果を見返したいときに打ち直すしかない。
 * 上の各 ref は「いま見えているクエリ」の状態そのものなので、切り替えのたびに
 * 現在値を控えて、行き先の控えを流し込む（各所のロジックは触らずに済む）。
 *
 * 結果セット（resultSetId）はサーバー側に残るため、切り替えても読み足しは続けられる。
 */
interface QuerySnapshot {
  id: number;
  sql: string;
  /** 結果はタブごと控える（複数文を実行したクエリを行き来しても崩れない） */
  tabs: ResultTab[];
  activeTabId: string;
  executed: boolean;
  error: string;
  sqlDetail: string;
  /**
   * 実行計画も**クエリごとに持つ**。1 本の ref を共有していると、クエリを切り替えても
   * 前のクエリの計画がタブに残り、どの文の計画なのか分からなくなる
   * （計画をタブにして結果と同じ帯へ並べたことで、この食い違いが目に見えるようになった）
   */
  plan: QueryPlan | undefined;
  planError: string;
  planOpen: boolean;
}

let querySeq = 0;
function blankQuery(): QuerySnapshot {
  return {
    id: ++querySeq,
    sql: "",
    tabs: [],
    activeTabId: "",
    executed: false,
    error: "",
    sqlDetail: "",
    plan: undefined,
    planError: "",
    planOpen: false
  };
}

const queries = ref<QuerySnapshot[]>([{ ...blankQuery(), sql: sql.value }]);
const activeId = ref(queries.value[0]!.id);

/**
 * クエリ一覧に出す行数。複数文なら全タブの合計。
 * **非クエリ文は影響行数を足す**（行数に意味が無い DDL は 0 のまま）。
 */
function queryRowCount(q: QuerySnapshot): number {
  return q.tabs.reduce(
    (n, t) => n + (t.execute ? (t.execute.hasRowCount ? t.execute.updateCount : 0) : t.rows.length),
    0
  );
}

/** 一覧に出す名前。SQL の 1 行目を詰めたもの（未入力なら通し番号） */
function queryTitle(q: QuerySnapshot, index: number): string {
  const head = q.sql.trim().split("\n")[0]?.trim() ?? "";
  return head.length > 0 ? head.slice(0, 40) : `クエリ ${index + 1}`;
}

/** いま見えている状態を控えへ書き戻す */
function captureActive(): void {
  const q = queries.value.find((x) => x.id === activeId.value);
  if (!q) return;
  q.sql = sql.value;
  q.tabs = tabs.value;
  q.activeTabId = activeTabId.value;
  q.executed = executed.value;
  q.error = error.value;
  q.sqlDetail = sqlDetail.value;
  q.plan = plan.value;
  q.planError = planError.value;
  q.planOpen = planOpen.value;
}

function restore(q: QuerySnapshot): void {
  sql.value = q.sql;
  tabs.value = q.tabs;
  activeTabId.value = q.activeTabId;
  executed.value = q.executed;
  error.value = q.error;
  sqlDetail.value = q.sqlDetail;
  plan.value = q.plan;
  planError.value = q.planError;
  planOpen.value = q.planOpen;
}

function selectQuery(id: number): void {
  if (id === activeId.value) return;
  captureActive();
  const q = queries.value.find((x) => x.id === id);
  if (!q) return;
  activeId.value = id;
  restore(q);
}

function addQuery(): void {
  captureActive();
  const q = blankQuery();
  queries.value.push(q);
  activeId.value = q.id;
  restore(q);
}

/** 閉じる。**最後の 1 本は閉じない**（空のペインになって行き場が無くなる） */
function closeQuery(id: number): void {
  if (queries.value.length <= 1) return;
  const i = queries.value.findIndex((x) => x.id === id);
  if (i < 0) return;
  queries.value.splice(i, 1);
  if (id === activeId.value) {
    const next = queries.value[Math.min(i, queries.value.length - 1)]!;
    activeId.value = next.id;
    restore(next);
  }
}

/**
 * 列幅の手動指定（列の右端をドラッグ）。**実装は composable に共通化**してある
 * （データ転送ペインと同じ振る舞いにするため。片方だけ直す事故を避ける）。
 *
 * 既定は中身に合わせた幅で、長い値は CSS の `max-width` で打ち切る。
 * 手で指定した幅は打ち切りの基準そのものを動かすので、**広げれば隠れていた文字が見える**。
 */





function download(): void {
  const csv = toCsv(
    columns.value.map((c) => c.name),
    rows.value
  );
  const url = URL.createObjectURL(csvBlob(csv));
  const a = document.createElement("a");
  a.href = url;
  // **複数のタブを続けて落とすときに同じ名前にしない**（何番目の文かを付ける）
  const name = csvFileName();
  a.download =
    tabs.value.length > 1 && activeTab.value
      ? name.replace(/\.csv$/, `-${activeTab.value.index}.csv`)
      : name;
  a.click();
  // 解放しないと Blob がタブの寿命だけ残る
  URL.revokeObjectURL(url);
}
</script>

<template>
  <div class="sql-layout admin">
    <HostCredentialBar :system="props.system" :busy="loading" @cancel="cancelExecute" />
    <div class="sql-body">
    <!-- 左の一覧。複数のクエリを持ち、結果ごと切り替える -->
    <aside class="qlist">
      <div class="qlist-bar">
        <span class="qlist-title">クエリ</span>
        <button class="qadd" title="クエリを追加する" @click="addQuery">＋</button>
      </div>
      <ul>
        <li v-for="(q, i) in queries" :key="q.id" :class="{ sel: q.id === activeId }">
          <button class="qitem" :title="q.sql || '（未入力）'" @click="selectQuery(q.id)">
            <span class="qname">{{ queryTitle(q, i) }}</span>
            <!-- 複数文なら合計の行数（タブごとの内訳は結果側のタブで見る） -->
            <span v-if="q.executed && !q.error" class="qcount">{{ queryRowCount(q) }}</span>
            <span v-else-if="q.error" class="qerr" title="失敗">!</span>
          </button>
          <button
            v-if="queries.length > 1"
            class="qclose"
            title="このクエリを閉じる"
            @click="closeQuery(q.id)"
          >
            ×
          </button>
        </li>
      </ul>
    </aside>

  <div class="sql-pane">
    <header class="sql-header">
      <h2>SQL</h2>
      <label title="1 回の読み足しで取得する件数です（上限ではありません）">
        1 度に取得
        <select v-model.number="pageSize">
          <option v-for="n in PAGE_SIZES" :key="n" :value="n">{{ n }} 件</option>
        </select>
      </label>
      <label title="LOB は既定でロケーターのみ取得します。中身が要るときだけ有効にしてください（1 セル 64KB まで）">
        <input v-model="fetchLob" type="checkbox" />
        LOB の中身も取得
      </label>
      <button class="btn-primary" :disabled="!canRun" @click="execute">{{ loading ? "実行中…" : "実行" }}</button>
      <button :disabled="!canRun || planBusy" :title="MSG_PLAN_MODE_RUN_HINT" @click="explain('run')">
        {{ MSG_PLAN_MODE_RUN }}
      </button>
      <button
        :disabled="!canRun || planBusy"
        :title="MSG_PLAN_MODE_NO_ROWS_HINT"
        @click="explain('no-rows')"
      >
        {{ MSG_PLAN_MODE_NO_ROWS }}
      </button>
      <button v-if="rows.length" class="link" @click="download">
        CSV（{{ rows.length }} 件）
      </button>
      <button
        class="btn-ghost"
        :class="{ 'hint-on': showHint }"
        title="SQL の書き方・ショートカットを表示"
        @click="showHint = !showHint"
      >
        {{ showHint ? "ヒントを閉じる" : "? ヒント" }}
      </button>
      <button
        class="max"
        :title="split.maximized.value ? 'SQL 欄を出す' : '結果を最大化する'"
        @click="split.toggleMaximize()"
      >
        {{ split.maximized.value ? "◱ 元に戻す" : "⛶ 最大化" }}
      </button>
    </header>

    <!-- 候補を重ねる基準。入力欄の左上を原点に置きたいので position: relative -->
    <div v-show="!split.maximized.value" class="editor-wrap">
      <textarea
        ref="editor"
        v-model="sql"
        class="editor"
        :style="{ height: `${split.size.value}px` }"
        spellcheck="false"
        placeholder="SELECT * FROM QSYS2.SYSTABLES FETCH FIRST 100 ROWS ONLY"
        @keydown="onKeydown"
        @input="onEditorInput"
        @click="onEditorInput"
        @blur="closeCompletion"
      ></textarea>
      <SqlCompletion
        v-if="completion"
        :items="completion.items"
        :kind="completion.kind"
        :index="completion.index"
        :left="completion.left"
        :top="completion.top"
        @pick="pickCompletion"
      />
    </div>
    <p v-show="!split.maximized.value && showHint" class="hint app-banner">
      SELECT も更新（INSERT / UPDATE / DELETE / MERGE）も定義（CREATE / DROP / ALTER）も実行できます
      （Ctrl+Enter で実行）。
      <strong>更新は取り消せません。</strong><strong>「;」で区切ると順に実行し、
      結果ごとにタブが出ます。</strong>下までスクロールするか End / PageDown で続きを読み足します
      （「1 度に取得」はその 1 回ぶんの件数）。
      <br />
      <!--
        **手続き・関数の作り方をここに書く。** `BEGIN … END` の中の `;` は区切りにしない
        と決めたので、他の SQL と同じように貼って実行できる——それが分からないと
        「`;` で切られるはず」と思って避けてしまう
      -->
      <strong>CREATE PROCEDURE / FUNCTION / TRIGGER はそのまま貼れます</strong>
      （BEGIN … END の中の「;」では切りません）。
      CALL の出力パラメーターは「?」と書くと値が返ります（入力に値が要る位置には値を書いてください）。
      手続きが返す結果セットも表に出ます（<strong>出せるのは 1 個目だけ</strong>）。
      <br />
      Ctrl+/ でコメントの切り替え、Tab / Shift+Tab で字下げ。
      <strong>表名や別名に「.」を打つと列の候補、ライブラリー名に「.」を打つと表の候補が出ます</strong>
      （↑↓ で選び、Enter か Tab で確定）。
      Tab で欄から出たいときは Esc を押してから Tab を押します。
    </p>

    <!-- SQL 欄と結果欄の境界。この罫線を掴んで高さを変える -->
    <PaneSplitter v-if="!split.maximized.value" :split="split" label="SQL 欄の高さ" />

    <LoadingBar v-if="slowLoading" label="実行しています…" />

    <p v-if="error" class="error">
      {{ error }}
      <span v-if="sqlDetail" class="detail">（{{ sqlDetail }}）</span>
    </p>

    <p v-if="expired" class="warn">
      結果セットの保持期限が切れました。もう一度「実行」してください。
    </p>

    <!--
      結果と実行計画のタブ帯。**2 つ以上のときだけ出す**——単一文の見え方を変えないため
      （1 つのときにタブ帯を出すと、今までの画面に無かった段が増える）。
      計画タブがあるときは 1 本でも出す——切り替えと「閉じる」の手立てがここにしか無い
    -->
    <div v-if="tabs.length > 1 || planOpen" class="rtabs" role="tablist" aria-label="結果">
      <button
        v-for="t in tabs"
        :key="t.id"
        class="rtab"
        role="tab"
        :class="{ sel: t.id === activeTabId }"
        :aria-selected="t.id === activeTabId"
        :title="t.sql"
        @click="selectTab(t.id)"
      >
        <span class="rtab-no">{{ t.index }}</span>
        <span class="rtab-name">{{ summarizeSql(t.sql) }}</span>
        <!--
          非クエリ文は行が無い。**行数の意味が無い文は「済」**（0 と出すと 0 行に見える）。
          ただし手続きの結果セットは行があるので、そちらは件数を出す
        -->
        <span v-if="t.execute && t.rows.length" class="rtab-count">{{ t.rows.length }}</span>
        <span v-else-if="t.execute" class="rtab-count">{{ t.execute.hasRowCount ? t.execute.updateCount : "済" }}</span>
        <span v-else class="rtab-count">{{ t.rows.length }}{{ t.hasMore ? "+" : "" }}</span>
      </button>

      <!--
        実行計画のタブ。**結果を置き換えるのではなく並べる**ので、計画を見たあとに
        結果へ戻れる（別パネルにしていた理由はタブでも満たせる）。
        閉じる ✕ はタブの中に重ねる。`role="tablist"` の直下にタブ以外のボタンを
        並べたくないので、包みは `presentation` にして中身だけを親へ見せる
      -->
      <span v-if="planOpen" class="rtab-slot" role="presentation">
        <button
          class="rtab plan"
          role="tab"
          :class="{ sel: planActive }"
          :aria-selected="planActive"
          :title="plan?.statement || '実行計画'"
          @click="selectTab(PLAN_TAB_ID)"
        >
          <span class="rtab-name">実行計画</span>
          <!-- 失敗・警告は帯の時点で分かるようにする（開かないと気づけないのを避ける） -->
          <span v-if="planError" class="rtab-count err">!</span>
          <span v-else-if="plan" class="rtab-count">{{ plan.summary.stepCount }}</span>
        </button>
        <button class="rtab-x" title="実行計画を閉じる" @click="closePlan">✕</button>
      </span>
    </div>

    <!-- ログを重ねる基準。ここを position: relative にしないとパネルが置けない -->
    <div class="results" @click="logOpen && (logOpen = false)">
    <!--
      実行計画。**結果表と同じ枠を丸ごと使う**——ここがスクロールするので、
      グラフが縦に伸びても SQL 欄との境界を動かせば見える高さを取れる
    -->
    <div v-if="planActive" class="plan-view">
      <LoadingBar v-if="planBusy" label="計画を取得しています…" />
      <p v-if="planError" class="plan-error">{{ planError }}</p>
      <PlanViewer
        v-if="shownPlan"
        :plan="shownPlan"
        :plans="plans"
        :plan-index="planIndex"
        :on-create-index="createIndex"
        @pick-plan="planIndex = $event"
      />
    </div>

    <!-- 結果側。計画タブを見ている間は出さない（同じ領域なので重なる） -->
    <template v-else>
    <!--
      **タブごとに表のインスタンスを保つ**（KeepAlive）。切り替えのたびに作り直すと
      200 行 × 40 列で 220〜280ms のブロッキングが出て、描画後に操作を受け付けない
      （実測。DOM を挿し直すだけなら 65ms なので、大半は vnode の作り直し）。
      `:max` は保持するタブ数の上限——多数のタブで DOM を抱え込みすぎないため
    -->
    <KeepAlive :max="4">
      <SqlResultTable
        v-if="activeTab && activeTab.rows.length"
        :key="activeTab.id"
        :columns="activeTab.columns"
        :rows="activeTab.rows"
        :has-more="activeTab.hasMore"
        :loading-more="loadingMore"
        @load-more="loadMore"
      />
    </KeepAlive>

    <!--
      結果を返さない文（DML / DDL）の結果。**表の代わりにここへ出す**。
      警告（SQLCODE > 0）も併記する——捨てると「作られたのに何も言われない」になる
    -->
    <!--
      **`v-if` の連なりを切らない。** 間に別の要素を挟むと `v-else-if` が繋がらず、
      非クエリ文の結果と一緒に「該当する行はありません」まで出る（テストで踏んだ）
    -->
    <template v-if="executeInfo">
      <p class="done">
        {{ executeMessage }}
        <span v-if="executeInfo.warning" class="detail">
          （警告 SQLCODE={{ executeInfo.warning.sqlCode }} SQLSTATE={{ executeInfo.warning.sqlState }}）
        </span>
      </p>
      <!--
        `CALL P(…, ?)` の出力パラメーター。**表と同じ体裁で出す**——手続きの結果は
        これしか無いので、本文と同じ重みで読めないと呼んだ意味が分からない
      -->
      <table v-if="executeInfo.outputs" class="outparams">
        <thead>
          <tr><th>?</th><th>値</th></tr>
        </thead>
        <tbody>
          <tr v-for="(v, i) in executeInfo.outputs" :key="i">
            <td class="n">?{{ i + 1 }}</td>
            <td :class="{ null: v === null }">{{ v === null ? "NULL" : v }}</td>
          </tr>
        </tbody>
      </table>
    </template>

    <p v-else-if="executed && !error && !loading && !rows.length" class="empty">該当する行はありません。</p>
    <p v-else-if="!executed && !error && !rows.length" class="empty">
      接続を選び、SQL を入力して「実行」を押してください。実行できる範囲は IBM i の権限によります。
    </p>
    </template>

      <!-- .sql-pane 直下に置くとフッターを覆ってしまうので、結果領域の中に置く -->
      <SqlLogPanel
        :entries="logEntries"
        :open="logOpen"
        @close="logOpen = false"
        @clear="logEntries = []"
        @click.stop
      />
    </div>

    <!-- フッター。5250 セッションと同じく、ここからログを開く -->
    <footer class="statusbar">
      <span v-if="lastLog" class="last" :class="{ err: lastLog.status === 'error' }">
        {{ lastLog.status === "error" ? "失敗" : "完了" }}・{{ lastLog.ms }}ms
      </span>
      <span v-else class="last muted">未実行</span>
      <!--
        いま繋がっているホスト側のジョブ。5250 の OIA と同じで「どこに繋がっているか」を
        常に見えるところへ置く（従来はログを開かないと分からなかった）。
      -->
      <span v-if="conn" class="conn" :title="`SQL 接続先 ${connTarget}${conn.job ? ` / ジョブ ${conn.job}` : ''}`">
        <template v-if="conn.job">job={{ conn.job }}</template>
        <template v-else>job=—</template>
        <span v-if="connTarget" class="target">{{ connTarget }}</span>
      </span>
      <span v-else class="conn muted">未接続</span>
      <span class="spacer"></span>
      <button
        class="logbtn"
        :class="{ on: logOpen }"
        title="SQL 実行ログ（この画面の中だけの記録です）"
        @click="logOpen = !logOpen"
      >
        <!-- 三角は `StatusBar` のログと同じ字（`▴`/`▾` は一回り小さく揃って見えない） -->
        {{ logOpen ? "▼" : "▲" }} 実行ログ <span class="cnt">{{ logEntries.length }}</span>
      </button>
    </footer>
  </div>
  </div>
  </div>
</template>

<style scoped>
/* 上に認証バーを全幅固定し、下に「左のクエリ一覧＋本体」の 2 列を置く */
.sql-layout {
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
  box-sizing: border-box;
  background: var(--paper);
}
.sql-body {
  display: flex;
  flex: 1 1 auto;
  min-height: 0;
}
.qlist {
  flex: none;
  width: 184px;
  border-right: 1px solid var(--line);
  background: var(--surface-subtle);
  display: flex;
  flex-direction: column;
  min-height: 0;
  overflow: auto;
  padding: 10px 6px 10px 8px;
  box-sizing: border-box;
}
.qlist-bar { display: flex; align-items: center; gap: 6px; padding-right: 8px; margin-bottom: 6px; }
.qlist-title { font-size: 12px; color: var(--muted); font-weight: 600; }
.qadd { margin-left: auto; }
.qlist ul { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 2px; }
.qlist li { display: flex; align-items: center; gap: 2px; padding-right: 6px; }
/* 名前は 1 行に収める。長い SQL でも一覧の幅を押し広げない */
.qitem {
  flex: 1 1 auto;
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 6px;
  text-align: left;
  font-size: 12px;
  padding: 4px 6px;
  border: 1px solid transparent;
  background: none;
  border-radius: 4px;
  cursor: pointer;
}
.qitem:hover { background: var(--accent-soft); }
.qlist li.sel .qitem { background: var(--accent-soft); border-color: var(--accent); }
.qname { flex: 1 1 auto; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-family: var(--mono); }
.qcount { flex: none; font-size: 11px; color: var(--muted); }
.qerr { flex: none; font-size: 11px; color: var(--danger); font-weight: 700; }
.qclose { flex: none; border: none; background: none; cursor: pointer; color: var(--muted); font-size: 12px; padding: 0 2px; }
.qclose:hover { color: var(--danger); }

/* ペインは縦に積み、**表領域だけがスクロール**する。 */
.sql-pane { flex: 1 1 auto; min-width: 0; padding: 0; height: 100%; display: flex; flex-direction: column; min-height: 0; box-sizing: border-box; background: var(--paper); }
.sql-header { flex: none; display: flex; gap: 8px 10px; align-items: center; flex-wrap: wrap; min-height: 44px; box-sizing: border-box; padding: 8px 12px; background: var(--card); border-bottom: 1px solid var(--line); }
.hint-on { color: var(--accent) !important; background: var(--accent-soft) !important; }
h2 { margin: 0; font-size: 13px; font-family: var(--mono); font-weight: 700; }
label { display: inline-flex; gap: 4px; align-items: center; font-size: 12px; color: var(--muted); }
/* 候補を重ねる基準。入力欄と同じ矩形にするため、余白も枠も持たせない */
.editor-wrap { flex: none; position: relative; width: 100%; padding: 8px 12px 0; box-sizing: border-box; }
.editor { flex: none;
  width: 100%;
  box-sizing: border-box;
  font-family: var(--mono);
  font-size: 13px;
  padding: 8px;
  border: 1px solid var(--line);
  border-radius: 6px;
  background: var(--card);
  color: var(--ink);
  /* 高さは下の罫線（.splitter）で変える。右下のつまみは出さない */
  resize: none;
}
/* SQL 欄と結果欄の境界。掴めることが見て分かるように、罫線に握り手を描く */
/* ヘッダーの右端に寄せる。結果を広く見たいときのための切替 */
header .max { margin-left: auto; }
.hint { font-size: 12px; color: var(--muted); margin: 6px 0 10px; }
.hint code { font-family: var(--mono); }
/* **列幅は中身に合わせる**。`width: 100%` だと 4 列の表でも画面いっぱいに
   引き伸ばされ、5 文字の値の間に空白が空いてしまう（利用者の指摘）。
   代わりに横幅が足りなければ .rows-scroll が横スクロールする */
table { border-collapse: collapse; width: auto; table-layout: auto; }
th, td { border-bottom: 1px solid var(--line); padding: 5px 8px; text-align: left; font-size: 13px; }
th { color: var(--muted); font-weight: 600; font-size: 12px; font-family: var(--mono); }
td { font-family: var(--mono); white-space: pre; }
/* ただし**際限なく伸ばさない**。長い CLOB や説明文の 1 列で表が使えなくなるため、
   40 文字ぶんで打ち切って「…」を出す（全文は title で読める） */
th, td { max-width: 40ch; overflow: hidden; text-overflow: ellipsis; }
.null { color: var(--muted); font-style: italic; }
.lob { color: var(--muted); font-style: italic; }
.error { color: var(--danger); }
.detail { font-family: var(--mono); font-size: 12px; }
.warn { color: var(--muted); border-left: 3px solid var(--accent); padding-left: 8px; font-size: 12px; }
.empty { color: var(--muted); text-align: center; }
/* 非クエリ文の結果。**エラーと見間違えないよう**赤にはしない（成功の報告） */
.done { padding: 8px 4px; border-left: 3px solid var(--accent); }
/* 出力パラメーター。**結果表と同じ体裁**にする（読み方を 2 通り覚えさせない）。
   **幅は中身ぶんだけ**——親が伸ばすので `width: auto` では効かず、`?` と値の間に
   画面幅ぶんの空白が空いた（実ブラウザで確認）。`max-content` と `align-self` で止める */
.outparams { width: max-content; max-width: 100%; align-self: start; margin: 0 4px 8px; }
.outparams .n { color: var(--muted); }
/* 地の色を明示する。親（.group）が半透明の緑を重ねているため、
   固定列にだけ色を敷くと**そこだけ色がずれる**（実ブラウザの拡大で判明）。
   表の領域を不透明にして、固定列と本文を同じ地の上に載せる */
/* 結果領域。ログパネルを重ねる基準（position: relative）になる */
/* 結果と実行計画のタブ。2 つ以上のときだけ出る（単一文の見え方を変えない）。
   **色は実在する変数から取る**——`--border` / `--bg` / `--fg` はこのリポジトリに
   定義が無く、var() の解決に失敗したプロパティは初期値へ落ちる。`border` の
   shorthand では border-style が none になるので、枠が一切描かれていなかった */
.rtabs {
  display: flex;
  gap: 4px;
  padding: 4px 6px 0;
  overflow-x: auto;
  flex: 0 0 auto;
  border-bottom: 1px solid var(--line);
}
.rtab {
  display: flex;
  align-items: center;
  gap: 6px;
  max-width: 260px;
  padding: 3px 10px;
  border: 1px solid var(--line);
  border-bottom: none;
  border-radius: 6px 6px 0 0;
  background: transparent;
  color: var(--muted);
  cursor: pointer;
  white-space: nowrap;
}
.rtab.sel {
  background: var(--accent-soft);
  color: var(--ink);
  border-color: var(--accent);
}
.rtab-no {
  font-variant-numeric: tabular-nums;
  opacity: 0.7;
}
.rtab-name {
  overflow: hidden;
  text-overflow: ellipsis;
}
.rtab-count {
  font-variant-numeric: tabular-nums;
  opacity: 0.7;
}
.rtab-count.err {
  color: #c62828;
  font-weight: 700;
  opacity: 1;
}
/* 計画タブは「閉じる」を内側に重ねる。包み自体は見た目を持たない（枠はタブ側） */
.rtab-slot {
  position: relative;
  display: flex;
  align-items: stretch;
}
.rtab.plan {
  /* ✕ のぶんだけ右を空ける。文字と重ねない */
  padding-right: 26px;
}
.rtab-x {
  position: absolute;
  right: 4px;
  top: 50%;
  transform: translateY(-50%);
  border: none;
  background: none;
  padding: 0 2px;
  line-height: 1;
  font-size: 11px;
  color: var(--muted);
  cursor: pointer;
  border-radius: 3px;
}
.rtab-x:hover {
  color: #c62828;
}

.results { position: relative; flex: 1 1 auto; min-height: 0; display: flex; flex-direction: column; }
.rows-scroll { overflow: auto; flex: 1 1 auto; min-height: 0; border-top: 1px solid var(--line); background: var(--paper); }
/* 列見出しはスクロールしても残す */
.rows-scroll thead th { position: sticky; top: 0; background: var(--card); z-index: 1; }
/* 列の右端の掴み手。見出しは sticky＝配置済みなので、これを基準に置ける。
   掴める幅は 8px 取る（1px の罫線ちょうどでは掴めない） */
.col-grip {
  position: absolute;
  top: 0;
  /* 見出しは overflow: hidden なので、はみ出させると掴み手が切れる */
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
/* レコード番号は**横スクロールでも動かさない**。
   背景を敷かないと、下を流れるセルが透けて重なる */
.rownum {
  position: sticky;
  left: 0;
  /* 本文の行は背景を敷いていないので、地の色（--paper）を敷く。
     --card（白）にすると**固定列だけ白い帯**になる（実ブラウザの拡大で判明） */
  background: var(--paper);
  text-align: right;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
  /* border-collapse 下の sticky セルは border が付いてこないので影で引く */
  box-shadow: 1px 0 0 var(--line);
  user-select: none;
}
/* 左上の角は縦・横どちらの sticky にも勝つ必要がある。見出し行は --card */
.rows-scroll thead th.rownum { z-index: 2; background: var(--card); }
.rows-scroll:focus { outline: 1px solid var(--accent); outline-offset: -1px; }
.more { color: var(--muted); font-size: 12px; text-align: center; padding: 6px 0; }
/* フッター。5250 の OIA と同じ位置づけで、ここからログを開く */
.statusbar {
  flex: none;
  display: flex;
  gap: 8px;
  align-items: center;
  padding: 4px 8px;
  border-top: 1px solid var(--line);
  font-size: 12px;
  font-family: var(--mono);
}
.statusbar .spacer { flex: 1; }
.statusbar .last { color: var(--muted); }
.statusbar .last.err { color: #c62828; }
/* 接続中のホスト側ジョブ。長いジョブ名でフッターが 2 行にならないよう省略する */
.statusbar .conn {
  color: var(--muted);
  display: inline-flex;
  gap: 6px;
  align-items: baseline;
  min-width: 0;
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
}
.statusbar .conn .target { opacity: 0.75; }
.logbtn {
  background: none;
  border: 1px solid var(--line);
  border-radius: 4px;
  color: var(--ink);
  cursor: pointer;
  font: inherit;
  padding: 1px 8px;
}
.logbtn.on { border-color: var(--accent); color: var(--accent); }
/* 件数が伸びても右がずれないように幅を取る */
.logbtn .cnt { min-width: 4ch; display: inline-block; text-align: right; font-variant-numeric: tabular-nums; }

/* 実行計画。高さは親（.results）から貰うので、SQL 欄との境界を動かせばそのまま広がる。
   **スクロールはここではしない**——図と詳細が別々に縦スクロールする
   （`PlanViewer` の `.pv-main` / `.pv-side`）。ここを `auto` にすると
   その 2 本に加えてペイン全体の縦棒が出て、どれを動かせばよいか分からなくなる */
.plan-view {
  flex: 1 1 auto;
  min-height: 0;
  overflow: hidden;
  padding: 8px 4px 0;
  display: flex;
  flex-direction: column;
}
/* 中の `PlanViewer` に高さを渡す（`height: 100%` の受け皿になる） */
.plan-view :deep(.plan-viewer) {
  flex: 1 1 auto;
  min-height: 0;
}
.plan-error {
  color: var(--t-red);
  font-size: 12px;
  margin: 0 0 6px;
}
</style>
