<script setup lang="ts">
/**
 * 実行計画の一覧（ACS の Performance Center 相当の入口）。
 *
 * ## ソースが 2 つあり、**特権の要否が違う**
 *
 * | ソース | 中身 | 特権 |
 * |---|---|---|
 * | プランキャッシュ | システム上の計画（他の利用者のものも） | **要**（`*JOBCTL` 等） |
 * | 実行履歴 | このアプリで採った計画（`planStore`） | **不要** |
 *
 * 実測（`20260802-sql-visual-explain` research F15）で、特権が無い接続では
 * `SQLCODE -443 / SQLSTATE 38501` が返る。サーバーはそれを `available:false` ＋ 理由に畳むので、
 * **画面は「使えない理由」を出したうえで履歴側へ逃がす**。黙って空の一覧にしない。
 */
import { computed, onUnmounted, ref, watch } from "vue";
import PlanViewer from "./PlanViewer.vue";
import HostCredentialBar from "./HostCredentialBar.vue";
import { fetchPlan, fetchPlanList, type PlanListItem, type QueryPlan } from "../planApi.js";
import { planStore, removeSaved, exportPlans, importPlans, savePlan } from "../planStore.js";
import { hostCredentialsStore } from "../stores/hostCredentials.js";
import { HostApiCancelledError, isHostApiCancelled } from "../native/host-api.js";
import {
  MSG_PLAN_CACHE_FALLBACK,
  MSG_PLAN_SAVE_DROPPED,
  MSG_PLAN_SAVE_NOT_PERSISTED
} from "../composables/opMessages.js";

const props = defineProps<{ tabId: string; active?: boolean; system?: string }>();

type Source = "cache" | "history" | "saved";
const source = ref<Source>("cache");
const topN = ref(20);
const TOP_N_CHOICES = [10, 20, 50, 100] as const;

const items = ref<PlanListItem[]>([]);
const available = ref(true);
const reason = ref("");
const loading = ref(false);
const error = ref("");
const notice = ref("");

let activeController: AbortController | undefined;
let reqSeq = 0;

function cancelAll(): void {
  reqSeq++;
  activeController?.abort();
  activeController = undefined;
  loading.value = false;
}

onUnmounted(() => {
  cancelAll();
});

function beginRequest(): { controller: AbortController; seq: number } {
  cancelAll();
  const controller = new AbortController();
  activeController = controller;
  hostCredentialsStore.trackAbort(controller);
  return { controller, seq: ++reqSeq };
}

function endRequest(controller: AbortController, seq: number): void {
  hostCredentialsStore.untrackAbort(controller);
  if (activeController === controller) activeController = undefined;
  if (seq === reqSeq) loading.value = false;
}

function withAbort<T>(controller: AbortController, task: Promise<T>): Promise<T> {
  if (controller.signal.aborted) {
    return Promise.reject(new HostApiCancelledError());
  }
  return new Promise<T>((resolve, reject) => {
    const onAbort = () => reject(new HostApiCancelledError());
    controller.signal.addEventListener("abort", onAbort, { once: true });
    task.then(
      (value) => {
        controller.signal.removeEventListener("abort", onAbort);
        resolve(value);
      },
      (err) => {
        controller.signal.removeEventListener("abort", onAbort);
        reject(err);
      }
    );
  });
}

const plan = ref<QueryPlan | undefined>();
/** 比較の相手（選ぶと 2 つ並べる） */
const compareWith = ref<QueryPlan | undefined>();

const historyItems = computed(() => planStore.history);
const savedItems = computed(() => planStore.saved);

async function reload(): Promise<void> {
  if (source.value !== "cache" || !props.system) return;
  const { controller, seq } = beginRequest();
  loading.value = true;
  error.value = "";
  try {
    const res = await withAbort(
      controller,
      (fetchPlanList as (args: { source: string; topN?: number; signal?: AbortSignal }, signal?: AbortSignal) => ReturnType<typeof fetchPlanList>)(
        { source: props.system, topN: topN.value, signal: controller.signal },
        controller.signal
      )
    );
    if (seq !== reqSeq) return;
    available.value = res.available;
    reason.value = res.reason ?? "";
    items.value = res.items;
  } catch (e) {
    if (seq !== reqSeq || isHostApiCancelled(e)) return;
    error.value = e instanceof Error ? e.message : String(e);
    items.value = [];
  } finally {
    endRequest(controller, seq);
  }
}

async function openFromCache(id: string): Promise<void> {
  if (!props.system) return;
  const { controller, seq } = beginRequest();
  loading.value = true;
  error.value = "";
  try {
    const fetched = await withAbort(
      controller,
      (fetchPlan as (args: { source: string; id: string; topN?: number; signal?: AbortSignal }, signal?: AbortSignal) => ReturnType<typeof fetchPlan>)(
        { source: props.system, id, topN: topN.value, signal: controller.signal },
        controller.signal
      )
    );
    if (seq !== reqSeq) return;
    plan.value = fetched;
  } catch (e) {
    if (seq !== reqSeq || isHostApiCancelled(e)) return;
    // **「消えた」を黙らない**（プランキャッシュは変わりうる）
    error.value = e instanceof Error ? e.message : String(e);
  } finally {
    endRequest(controller, seq);
  }
}

function save(): void {
  if (!plan.value) return;
  const { dropped, persisted } = savePlan(plan.value);
  // **書けなかったことを黙らない**（次に開いたとき消えている）
  if (!persisted) {
    error.value = MSG_PLAN_SAVE_NOT_PERSISTED;
    notice.value = "";
    return;
  }
  error.value = "";
  notice.value = dropped > 0 ? MSG_PLAN_SAVE_DROPPED : "保存しました";
}

function download(): void {
  const text = exportPlans(planStore.saved);
  const url = URL.createObjectURL(new Blob([text], { type: "application/json" }));
  const a = document.createElement("a");
  a.href = url;
  a.download = "rs5250-plans.json";
  a.click();
  URL.revokeObjectURL(url);
}

async function upload(ev: Event): Promise<void> {
  const file = (ev.target as HTMLInputElement).files?.[0];
  if (!file) return;
  error.value = "";
  try {
    const added = importPlans(await file.text());
    notice.value = `${added.length} 件を読み込みました`;
    source.value = "saved";
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e);
  }
}

// タブが見えているときだけ読みに行く（裏で働かせない）
watch(
  () => [props.active, props.system, source.value, topN.value] as const,
  () => {
    if (props.active) void reload();
  },
  { immediate: true }
);
</script>

<template>
  <div class="plan-list">
    <HostCredentialBar :system="props.system" :busy="loading" @cancel="cancelAll" />
    <header class="pl-head">
      <h2>実行計画</h2>
      <div role="group" aria-label="ソースの切替" class="pl-sources">
        <button type="button" class="seg-btn" :class="{ on: source === 'cache' }" @click="source = 'cache'">
          プランキャッシュ
        </button>
        <button type="button" class="seg-btn" :class="{ on: source === 'history' }" @click="source = 'history'">
          実行履歴（{{ historyItems.length }}）
        </button>
        <button type="button" class="seg-btn" :class="{ on: source === 'saved' }" @click="source = 'saved'">
          保存済み（{{ savedItems.length }}）
        </button>
      </div>
      <div class="pl-cache-controls" :class="{ hidden: source !== 'cache' }">
        <label class="pl-topn">
          件数
          <select v-model.number="topN" :disabled="source !== 'cache'">
            <option v-for="n in TOP_N_CHOICES" :key="n" :value="n">{{ n }}</option>
          </select>
        </label>
        <button type="button" class="btn-primary" :disabled="loading || source !== 'cache'" @click="reload()">
          {{ loading ? "取得中…" : "再読み込み" }}
        </button>
      </div>
      <span class="pl-spacer" />
      <button type="button" :disabled="!plan" @click="save()">この計画を保存</button>
      <button type="button" :disabled="savedItems.length === 0" @click="download()">
        JSON 書き出し
      </button>
      <label class="pl-file">
        JSON 読み込み
        <input type="file" accept="application/json" @change="upload" />
      </label>
    </header>

    <div v-if="notice || error" class="pl-banners">
      <p v-if="notice" class="app-banner ok">{{ notice }}</p>
      <p v-if="error" class="app-banner error">{{ error }}</p>
    </div>

    <div class="pl-body">
      <div class="pl-items">
        <!-- **権限が無いことを黙らない。理由を出して履歴へ逃がす** -->
        <div v-if="source === 'cache' && !available" class="pl-unavailable">
          <p class="pl-unavail-reason">{{ reason }}</p>
          <p class="pl-hint">{{ MSG_PLAN_CACHE_FALLBACK }}</p>
          <button type="button" class="btn-primary" @click="source = 'history'">実行履歴を見る</button>
        </div>
        <ul v-else-if="source === 'cache'" class="pl-list">
          <li v-if="items.length === 0 && !loading" class="pl-empty">計画がありません</li>
          <li v-for="it in items" :key="it.id">
            <button type="button" class="pl-item" @click="openFromCache(it.id)">
              <span class="pl-stmt">{{ it.statement }}</span>
              <small>{{ it.tables.join(", ") || "-" }} / 記録 {{ it.recordCount }} 件</small>
            </button>
          </li>
        </ul>
        <ul v-else class="pl-list">
          <li v-if="(source === 'history' ? historyItems : savedItems).length === 0" class="pl-empty">
            まだありません
          </li>
          <li v-for="entry in source === 'history' ? historyItems : savedItems" :key="entry.id">
            <button type="button" class="pl-item" :class="{ active: plan === entry.plan }" @click="plan = entry.plan">
              <span class="pl-stmt">{{ entry.name }}</span>
              <small>{{ entry.plan.at }}</small>
            </button>
            <button
              type="button"
              class="pl-mini"
              title="この計画を比較の相手にする"
              @click="compareWith = entry.plan"
            >
              比較
            </button>
            <button v-if="source === 'saved'" type="button" class="pl-mini danger" @click="removeSaved(entry.id)">
              削除
            </button>
          </li>
        </ul>
      </div>

      <div class="pl-viewer">
        <div v-if="!plan" class="pl-empty-box">
          <p class="pl-empty-title">実行計画を選択</p>
          <p class="pl-empty">左の一覧から計画を選ぶと、ここに実行計画グラフと詳細が表示されます。</p>
        </div>
        <template v-else>
          <div v-if="compareWith" class="pl-compare-head">
            <span class="app-badge accent">比較中</span>
            <button type="button" class="pl-mini" @click="compareWith = undefined">比較をやめる</button>
          </div>
          <PlanViewer :plan="plan" :compare-with="compareWith" />
        </template>
      </div>
    </div>
  </div>
</template>

<style scoped>
.plan-list {
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
  padding: 0;
  background: var(--paper);
  color: var(--ink);
  overflow: hidden;
}
.pl-head {
  display: flex;
  gap: 8px 10px;
  align-items: center;
  flex-wrap: wrap;
  min-height: 44px;
  box-sizing: border-box;
  padding: 8px 12px;
  background: var(--card);
  border-bottom: 1px solid var(--line);
  flex: none;
}
.pl-head h2 {
  margin: 0;
  font-size: 13px;
  font-family: var(--mono);
  font-weight: 700;
}
.pl-sources {
  display: inline-flex;
  border: 1px solid var(--line);
  border-radius: var(--radius-sm);
  overflow: hidden;
}
.seg-btn {
  border: none;
  border-radius: 0;
  background: transparent;
  color: var(--muted);
  font-size: 12px;
  padding: 4px 10px;
}
.seg-btn + .seg-btn {
  border-left: 1px solid var(--line);
}
.seg-btn.on {
  background: var(--accent-soft);
  color: var(--accent);
  font-weight: 600;
}
.pl-cache-controls {
  display: inline-flex;
  align-items: center;
  gap: 8px;
}
.pl-cache-controls.hidden {
  visibility: hidden;
  pointer-events: none;
}
.pl-spacer {
  margin-left: auto;
}
.pl-file {
  display: inline-flex;
  align-items: center;
  padding: 4px 10px;
  font-size: 0.82rem;
  border: 1px solid var(--line);
  border-radius: var(--radius-sm);
  background: var(--card);
  color: var(--ink);
  cursor: pointer;
}
.pl-file:hover {
  border-color: var(--accent);
  color: var(--accent);
  background: var(--surface-hover);
}
.pl-file input {
  display: none;
}
.pl-topn {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  font-size: 12px;
  color: var(--muted);
}
.pl-banners {
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding: 6px 12px 0;
  flex: none;
}
.pl-body {
  display: flex;
  flex: 1 1 auto;
  min-height: 0;
  overflow: hidden;
}
.pl-items {
  flex: 0 0 310px;
  overflow: auto;
  background: var(--surface-subtle);
  border-right: 1px solid var(--line);
  padding: 6px;
  box-sizing: border-box;
}
.pl-viewer {
  flex: 1 1 auto;
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  padding: 10px 12px;
  background: var(--card);
}
.pl-viewer :deep(.plan-viewer) {
  flex: 1 1 auto;
  min-height: 0;
}
.pl-viewer > .pl-compare-head,
.pl-viewer > .pl-empty-box {
  flex: none;
}
.pl-list {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 4px;
}
.pl-list li {
  display: flex;
  gap: 4px;
  align-items: center;
  border: 1px solid var(--line);
  border-radius: var(--radius-sm);
  background: var(--card);
  padding: 2px 6px 2px 2px;
}
.pl-list li:hover {
  border-color: var(--accent);
}
.pl-item {
  flex: 1 1 auto;
  min-width: 0;
  text-align: left;
  background: transparent;
  border: none;
  padding: 6px 8px;
  cursor: pointer;
  color: var(--ink);
}
.pl-item:hover {
  background: transparent;
  border-color: transparent;
  color: var(--ink);
}
.pl-item.active .pl-stmt {
  color: var(--accent);
  font-weight: 600;
}
.pl-stmt {
  display: block;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-family: var(--mono);
  font-size: 12px;
}
.pl-item small {
  color: var(--muted);
  font-size: 11px;
}
.pl-mini {
  font-size: 11px;
  padding: 2px 6px;
}
.pl-unavailable {
  border: 1px dashed var(--line);
  border-radius: var(--radius-md);
  background: var(--card);
  padding: 12px;
  font-size: 12px;
  display: flex;
  flex-direction: column;
  gap: 8px;
  align-items: flex-start;
}
.pl-unavail-reason {
  margin: 0;
  font-weight: 600;
  color: var(--ink);
}
.pl-hint,
.pl-empty {
  color: var(--muted);
  font-size: 12px;
  margin: 0;
}
.pl-empty-box {
  flex: 1 !important;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 6px;
  text-align: center;
  padding: 24px;
}
.pl-empty-title {
  margin: 0;
  font-weight: 600;
  font-size: 13.5px;
  color: var(--ink);
}
.pl-compare-head {
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: 12px;
  color: var(--muted);
  margin-bottom: 8px;
}
</style>
