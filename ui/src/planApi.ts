/**
 * 実行計画 API の呼び出しと、画面側で使う型。
 *
 * **型はサーバー（`@ts5250/hostserver` の `plan-model.ts`）から `import type` する。**
 * 手で写すと、サーバー側で形が変わったときに**黙ってずれる**（AGENTS.md が繰り返し戒めている
 * 「同じ定義が 2 か所」）。`@ts5250/hostserver` は web-ui の **devDependency** だが、
 * `import type` は実行時コードを出さないのでバンドルにも本番インストールにも入らない
 * （AGENTS.md「パッケージ分割と入口」。`SpoolPane.vue` が `@ts5250/server` の型で同じ手を使っている）。
 */
export type {
  QueryPlan,
  PlanBlock,
  PlanTreeNode,
  PlanTreeOpKind,
  PlanNode,
  PlanNodeKind,
  PlanAttribute,
  PlanSummary,
  PlanCapture,
  IndexAdvice
} from "@ts5250/hostserver";
import { watch } from "vue";
import type { IndexAdvice, PlanCapture, PlanNode, PlanNodeKind, QueryPlan } from "@ts5250/hostserver";
import { authStore } from "./stores/auth.js";
import { hostCredentialsStore } from "./stores/hostCredentials.js";
import { nativeHostApi, type HostPlanDetailView, type HostPlanNodeView } from "./native/host-api.js";

export interface ExplainResponse {
  plan: QueryPlan;
  /**
   * 同じ採取に含まれる**他の文の計画**（実行順）。文が 1 つのときは付かない。
   * 手続きの `CALL` は中のカーソルごとに別の文になるので、ここに 2 本目以降が入る。
   */
  plans?: QueryPlan[];
  /** `plans` の中で `plan` と同じ記録から作られたものの位置（初期選択） */
  primaryIndex?: number;
  rows?: Record<string, unknown>[];
  columns?: { name: string; typeName: string }[];
  truncated?: boolean;
  warnings?: string[];
}

export interface PlanListItem {
  id: string;
  statement: string;
  tables: string[];
  recordCount: number;
}

export interface PlanListResponse {
  available: boolean;
  reason?: string;
  items: PlanListItem[];
}

/** 採取モード。**`no-rows` は「実行しない」ではない**（行を返さないだけ） */
export type CaptureMode = "run" | "no-rows";

function recordKindOf(recordId: number): PlanNodeKind {
  switch (recordId) {
    case 1000: return "sql-information";
    case 3000: return "table-scan";
    case 3001: return "index-used";
    case 3002: return "index-created";
    case 3003: return "sort";
    case 3004: return "temp-table";
    case 3006: return "access-plan-rebuilt";
    case 3007: return "optimizer-timeout";
    case 3008: return "subquery";
    case 3010: return "host-variable";
    case 3014: return "generic-info";
    case 3015: return "statistics";
    case 3020: return "index-advised";
    case 3021: return "bitmap-created";
    case 3023: return "temp-hash-table";
    case 3025: return "distinct";
    case 3026: return "set-operation";
    case 3028: return "grouping";
    default: return "other";
  }
}

function splitQualifiedTable(raw: string): { schema: string; name: string } {
  const parts = raw.split(/[./]/);
  if (parts.length >= 2) {
    return { schema: parts[0]!, name: parts.slice(1).join(".") };
  }
  return { schema: "", name: raw };
}

function splitQualifiedIndex(raw: string): { schema?: string; name: string } {
  const parts = raw.split(/[./]/);
  if (parts.length >= 2) {
    return { schema: parts[0]!, name: parts.slice(1).join(".") };
  }
  return { name: raw };
}

function toPlanNode(n: HostPlanNodeView, idx: number): PlanNode {
  const kind = recordKindOf(n.record_id);
  const category =
    kind === "generic-info" || kind === "access-plan-rebuilt" || kind === "statistics" || kind === "sql-information"
      ? "info"
      : "step";
  const attributes: PlanNode["attributes"] = [
    { label: "記録種別 (QQRID)", value: String(n.record_id), column: "QQRID" }
  ];
  const tableRaw = n.table ?? n.base_table ?? n.query_table;
  const indexRaw = n.index_name ?? n.index_used;
  const estimatedMs = n.estimated_time_ms ?? n.estimated_processing_time;
  const joinPosition = n.join_position !== undefined && n.join_position > 0 ? n.join_position : undefined;

  if (n.table) attributes.push({ label: "対象表", value: n.table, group: "表・索引" });
  if (n.base_table && n.base_table !== n.table) {
    attributes.push({ label: "基底表", value: n.base_table, group: "表・索引" });
  }
  if (n.query_table && n.query_table !== n.table && n.query_table !== n.base_table) {
    attributes.push({ label: "クエリ表", value: n.query_table, group: "表・索引" });
  }
  if (n.index_name) attributes.push({ label: "索引名", value: n.index_name, group: "表・索引" });
  if (n.index_used && n.index_used !== n.index_name) {
    attributes.push({ label: "使用索引", value: n.index_used, group: "表・索引" });
  }
  if (n.operation) attributes.push({ label: "操作", value: n.operation, group: "操作" });
  if (n.estimated_rows !== undefined) {
    attributes.push({ label: "推定行数", value: String(n.estimated_rows), group: "見積もり" });
  }
  if (n.total_rows !== undefined) {
    attributes.push({ label: "総行数", value: String(n.total_rows), group: "見積もり" });
  }
  if (n.estimated_time_ms !== undefined) {
    attributes.push({ label: "推定時間 (ms)", value: String(n.estimated_time_ms), group: "見積もり" });
  } else if (n.estimated_processing_time !== undefined) {
    attributes.push({ label: "推定処理時間", value: String(n.estimated_processing_time), group: "見積もり" });
  }
  if (n.estimated_cost !== undefined) {
    attributes.push({ label: "推定コスト", value: String(n.estimated_cost), group: "見積もり" });
  }
  if (n.reason_code) attributes.push({ label: "理由コード", value: n.reason_code, group: "理由" });
  if (joinPosition !== undefined) {
    attributes.push({ label: "結合位置", value: String(joinPosition), group: "結合" });
  }
  if (n.index_advised) attributes.push({ label: "助言索引", value: n.index_advised, group: "助言" });
  if (n.index_advised_columns) {
    attributes.push({ label: "助言キー列", value: n.index_advised_columns, group: "助言" });
  }

  return {
    id: `1-${idx + 1}`,
    kind,
    category,
    recordType: n.record_id,
    label: n.label,
    ...(tableRaw ? { table: splitQualifiedTable(tableRaw) } : {}),
    ...(indexRaw ? { index: splitQualifiedIndex(indexRaw) } : {}),
    ...(n.total_rows !== undefined ? { totalRows: n.total_rows } : {}),
    ...(n.estimated_rows !== undefined ? { estimatedRows: n.estimated_rows } : {}),
    ...(estimatedMs !== undefined ? { estimatedMs } : {}),
    ...(n.reason_code ? { reasonCode: n.reason_code } : {}),
    ...(joinPosition !== undefined ? { joinPosition } : {}),
    attributes
  };
}

function detailToQueryPlan(detail: HostPlanDetailView, captured: PlanCapture): QueryPlan {
  const nodes = detail.nodes.map(toPlanNode);
  const stepCount = nodes.filter((n) => n.category === "step").length;
  const unknownRecordTypes = Array.from(
    new Set(nodes.filter((n) => n.kind === "other").map((n) => n.recordType))
  ).sort((a, b) => a - b);

  const indexSet = new Set<string>();
  const advice: IndexAdvice[] = [];
  let maxEstimatedMs: number | undefined;

  for (const n of detail.nodes) {
    const idxName = n.index_name ?? n.index_used;
    if (idxName) indexSet.add(idxName);
    const estMs = n.estimated_time_ms ?? n.estimated_processing_time;
    if (estMs !== undefined && (maxEstimatedMs === undefined || estMs > maxEstimatedMs)) {
      maxEstimatedMs = estMs;
    }
    const keyColumns = n.index_advised_columns?.trim() || n.index_advised?.trim();
    if (keyColumns) {
      const tableRaw = n.table ?? n.base_table ?? n.query_table ?? "";
      const table = splitQualifiedTable(tableRaw);
      const qualifiedTable = table.schema ? `${table.schema}.${table.name}` : table.name;
      const idxBase = table.name ? `${table.name}_IDX` : "ADVISED_IDX";
      const createStatement = qualifiedTable
        ? `CREATE INDEX ${table.schema ? `${table.schema}.` : ""}${idxBase} ON ${qualifiedTable} (${keyColumns})`
        : "";
      advice.push({
        table,
        keyColumns,
        createStatement,
        ...(n.reason_code ? { reasonCode: n.reason_code } : {}),
        ...(n.total_rows !== undefined ? { totalRows: n.total_rows } : {})
      });
    }
  }

  const indexes = Array.from(indexSet);
  return {
    statement: detail.statement,
    captured,
    at: new Date().toISOString(),
    blocks: [{ number: 1, nodes }],
    advice,
    summary: {
      nodeCount: nodes.length,
      stepCount,
      blockCount: 1,
      tables: detail.tables,
      indexes,
      adviceCount: advice.length,
      ...(maxEstimatedMs !== undefined ? { maxEstimatedMs } : {})
    },
    unknownRecordTypes
  };
}

const planDetailCache = new Map<string, QueryPlan>();
let planCacheEpoch = 0;

watch(
  () => authStore.identity,
  () => {
    planCacheEpoch++;
    planDetailCache.clear();
  },
  { flush: "sync" }
);

/**
 * 計画を採る（Rust `POST /api/host/sql/explain`）。
 */
export async function explainSql(args: {
  source: string;
  sql: string;
  mode: CaptureMode;
  maxRows?: number;
  signal?: AbortSignal;
}): Promise<ExplainResponse> {
  const credentials = hostCredentialsStore.requireFor(args.source);
  const res = await nativeHostApi.explainSql(
    args.source,
    credentials,
    {
      sql: args.sql,
      mode: args.mode,
      ...(args.maxRows !== undefined ? { max_rows: Math.min(args.maxRows, 200) } : {})
    },
    args.signal
  );
  const detail: HostPlanDetailView = res.detail ?? {
    statement_id: "1",
    statement: args.sql,
    tables: [],
    nodes: [],
    record_count: res.record_count
  };
  return {
    plan: detailToQueryPlan(detail, args.mode)
  };
}

/**
 * 助言の索引を作る。**専用の入口を作らず既存の SQL 経路（`/api/host/sql/query`）へ送る**。
 */
export async function runSql(args: { source: string; sql: string; signal?: AbortSignal }): Promise<void> {
  const credentials = hostCredentialsStore.requireFor(args.source);
  await nativeHostApi.querySql(args.source, credentials, { sql: args.sql }, args.signal);
}

/**
 * プランキャッシュ一覧（Rust `POST /api/host/plans`）。**権限が無いときも例外にならない**——
 * `available:false` と `reason` が返る（画面は理由を出して履歴側へ切り替える）。
 */
export async function fetchPlanList(args: {
  source: string;
  topN?: number;
  signal?: AbortSignal;
}): Promise<PlanListResponse> {
  const credentials = hostCredentialsStore.requireFor(args.source);
  const epoch = planCacheEpoch;
  const res = await nativeHostApi.listPlans(
    args.source,
    credentials,
    {
      ...(args.topN !== undefined ? { top_n: args.topN } : {})
    },
    args.signal
  );
  if (epoch === planCacheEpoch) {
    for (const d of res.details) {
      planDetailCache.set(`${args.source}:${d.statement_id}`, detailToQueryPlan(d, "plan-cache"));
    }
  }
  const available = res.status === "available";
  return {
    available,
    ...(res.reason !== undefined ? { reason: res.reason } : {}),
    items: res.items.map((it) => ({
      id: it.statement_id,
      statement: it.statement,
      tables: it.tables,
      recordCount: it.record_count
    }))
  };
}

export async function fetchPlan(args: {
  source: string;
  id: string;
  topN?: number;
  signal?: AbortSignal;
}): Promise<QueryPlan> {
  const cached = planDetailCache.get(`${args.source}:${args.id}`);
  if (cached) return cached;
  await fetchPlanList({
    source: args.source,
    ...(args.topN !== undefined ? { topN: args.topN } : {}),
    ...(args.signal !== undefined ? { signal: args.signal } : {})
  });
  const reloaded = planDetailCache.get(`${args.source}:${args.id}`);
  if (!reloaded) {
    throw new Error("指定された実行計画が見つかりませんでした（キャッシュから消えた可能性があります）");
  }
  return reloaded;
}
