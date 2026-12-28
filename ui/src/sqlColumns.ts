/**
 * 補完の候補（列・表）をホストから引く。
 *
 * **専用の入口を作らず既存の `/api/host/sql` へ投げる**（`planApi.ts` の索引作成と同じ理由）。
 * SQL 欄に同じ文を打てば通るので**新しい権限を増やさず**、監査もそのまま乗る。
 *
 * 打鍵のたびにホストへ行かないよう、**接続先＋対象ごとに 1 度だけ引いて覚える**。
 * 表の列もライブラリーの表も SQL を書いている最中に変わらないので、寿命はタブと同じでよい。
 */
import { watch } from "vue";
import type { TableRef } from "./sqlRefs.js";
import { authStore } from "./stores/auth.js";
import { hostCredentialsStore } from "./stores/hostCredentials.js";
import { nativeHostApi } from "./native/host-api.js";

export interface Candidate {
  name: string;
  /** 種別（列ならデータ型、表なら `表` / `ビュー` / `別名`）。候補の脇に出す */
  type?: string;
  /** 説明（`COLUMN_TEXT` / `TABLE_TEXT`。あれば出す） */
  text?: string;
}

/** いま出している候補の種類。読み上げの見出しに使う */
export type CandidateKind = "column" | "table";

/** 引けなかったことも覚える（同じ対象に毎回問い合わせない） */
type Entry = { items: Candidate[] };

const cache = new Map<string, Promise<Entry>>();
let cacheEpoch = 0;

watch(
  () => authStore.identity,
  () => {
    cacheEpoch++;
    cache.clear();
  },
  { flush: "sync" }
);

/** SQL の文字列リテラルに埋める。**`'` は 2 つに増やす** */
function quote(s: string): string {
  return `'${s.replace(/'/gu, "''")}'`;
}

/**
 * 1 度だけ引いて覚える。
 *
 * ⚠ **失敗しても投げない。** 候補が出ないだけで、SQL を書く手は止めない。
 */
function once(key: string, run: () => Promise<Candidate[]>): Promise<Candidate[]> {
  const hit = cache.get(key);
  if (hit) return hit.then((e) => e.items);
  const epoch = cacheEpoch;
  const task = (async (): Promise<Entry> => {
    try {
      return { items: await run() };
    } catch {
      return { items: [] };
    }
  })();
  if (epoch === cacheEpoch) {
    cache.set(key, task);
    void task.finally(() => {
      if (epoch !== cacheEpoch && cache.get(key) === task) {
        cache.delete(key);
      }
    });
  }
  return task.then((e) => e.items);
}

/**
 * 補完用の SQL を native Rust `/api/host/sql/query` で実行する。
 * 対象システムの資格情報が既にメモリ上にある場合のみ問い合わせ、未入力時は黙って空配列を返す。
 */
async function rowsOf(source: string, sql: string): Promise<Record<string, unknown>[]> {
  if (!hostCredentialsStore.isReady(source)) return [];
  try {
    const credentials = hostCredentialsStore.requireFor(source);
    const res = await nativeHostApi.querySql(source, credentials, { sql, max_rows: 500 });
    const names = res.columns.map((c) => c.name.toUpperCase());
    return res.rows.map((vals) => {
      const row: Record<string, unknown> = {};
      for (let i = 0; i < names.length; i++) {
        const col = names[i];
        if (col) row[col] = vals[i] ?? null;
      }
      return row;
    });
  } catch {
    return [];
  }
}

const str = (row: Record<string, unknown>, key: string): string =>
  typeof row[key] === "string" ? row[key].trim() : "";

/**
 * 表の列を引く（`別名.` / `表名.` の候補）。
 *
 * ライブラリーが書かれていなければ**絞り込まない**——ライブラリー・リストの解決までは
 * こちらでは追えないので、同じ表名が複数のライブラリーにあれば全部返す
 * （重複する列名は 1 つに畳む）。
 */
export async function fetchColumns(source: string, ref: TableRef): Promise<Candidate[]> {
  if (!hostCredentialsStore.isReady(source)) return [];
  const where = [`TABLE_NAME = ${quote(ref.name)}`];
  if (ref.schema) where.push(`TABLE_SCHEMA = ${quote(ref.schema)}`);
  const sql =
    "SELECT COLUMN_NAME, DATA_TYPE, COLUMN_TEXT FROM QSYS2.SYSCOLUMNS " +
    `WHERE ${where.join(" AND ")} ORDER BY ORDINAL_POSITION`;

  return once(`col ${source} ${ref.schema ?? ""} ${ref.name}`, async () => {
    const seen = new Set<string>();
    const out: Candidate[] = [];
    for (const row of await rowsOf(source, sql)) {
      const name = str(row, "COLUMN_NAME");
      if (name === "" || seen.has(name)) continue;
      seen.add(name);
      const type = str(row, "DATA_TYPE");
      const text = str(row, "COLUMN_TEXT");
      out.push({ name, ...(type ? { type } : {}), ...(text ? { text } : {}) });
    }
    return out;
  });
}

/**
 * `TABLE_TYPE` の表示名。
 *
 * **実測で確かめたものだけ**に名前を付ける（実機 7.3）——`A` は `BASE_TABLE_NAME` を
 * 持つ（別名）、`V` は `SYSVIEWS` に載る（ビュー）、`T` は表。
 * 確かめていないコード（`P` など）は**コードのまま出す**。
 */
function tableTypeLabel(code: string): string {
  if (code === "T") return "表";
  if (code === "V") return "ビュー";
  if (code === "A") return "別名";
  return code;
}

/**
 * ライブラリー（スキーマ）の表を引く（`ライブラリー.` の候補）。
 *
 * 表・ビュー・別名をまとめて出す——SQL からはどれも `FROM` に書けるので、
 * 書く側にとっては同じ「表の候補」。種別は脇に出して見分けられるようにする。
 */
export async function fetchTables(source: string, schema: string): Promise<Candidate[]> {
  if (!hostCredentialsStore.isReady(source)) return [];
  const name = schema.toUpperCase();
  const sql =
    "SELECT TABLE_NAME, TABLE_TYPE, TABLE_TEXT FROM QSYS2.SYSTABLES " +
    `WHERE TABLE_SCHEMA = ${quote(name)} ORDER BY TABLE_NAME`;

  return once(`tbl ${source} ${name}`, async () => {
    const out: Candidate[] = [];
    for (const row of await rowsOf(source, sql)) {
      const table = str(row, "TABLE_NAME");
      if (table === "") continue;
      const type = tableTypeLabel(str(row, "TABLE_TYPE"));
      const text = str(row, "TABLE_TEXT");
      out.push({ name: table, ...(type ? { type } : {}), ...(text ? { text } : {}) });
    }
    return out;
  });
}

/** テスト用。**接続や表を切り替えたときに前の結果を引きずらない**ようにするため */
export function clearColumnCache(): void {
  cacheEpoch++;
  cache.clear();
}
