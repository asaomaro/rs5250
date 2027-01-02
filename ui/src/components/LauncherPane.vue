<script setup lang="ts">
/**
 * ランチャー（設計案の画面 1・2）。
 *
 * - システム未選択 … システムのカード一覧だけを出す。**選ぶまで何も実行できない**ので他を見せない
 * - システム選択後 … そのシステムに属するセッションと、機能を並べる
 *
 * セッションを開くのも機能を開くのも「**このシステムに対してタブを 1 枚開く**」同じ操作なので、
 * 上下に分けず同じ場所に並べる。
 */
import { computed, onMounted, ref } from "vue";
import type { PublicSession } from "@ts5250/server";
import { systemsStore } from "../stores/systems.js";
import { workspaceStore } from "../stores/workspace.js";
import SystemDot from "./SystemDot.vue";
import { makePaneTabId } from "../paneLabels.js";
import { authStore } from "../stores/auth.js";
import { openedSession, useOpenConfigured } from "../composables/openConfigured.js";
import { MSG_NATIVE_UNAVAILABLE } from "../composables/opMessages.js";
import ConfigCard from "./ConfigCard.vue";
import { FEATURES } from "../features.js";

/** 開く処理は共有（ランチャーとサービス一覧で同じ判断を使う） */
const openConfigured = useOpenConfigured();

/** カード / 一覧の表示切り替え（端末ごとに新製品の localStorage へ保持） */
const VIEW_KEY = "rs5250.launcherView";
const viewMode = ref<"card" | "list">(
  typeof localStorage !== "undefined" && localStorage.getItem(VIEW_KEY) === "list" ? "list" : "card"
);
function setViewMode(m: "card" | "list"): void {
  viewMode.value = m;
  if (typeof localStorage !== "undefined") localStorage.setItem(VIEW_KEY, m);
}

const addingSystem = ref(false);
const addingSession = ref(false);
/** 接続中の設定 ref と直近の失敗。**共有**——同時に 2 本開かせないため（`openConfigured`） */
const { connecting, error } = openConfigured;

onMounted(() => {
  void systemsStore.refresh();
});


/**
 * このアプリ自身を扱う画面。IBM i のデータではないので機能とは段を分ける。
 * ヘッダーには置かない——「開くとタブが増える」点は機能と同じなので、入口も同じ場所に揃える。
 */
const APP_PANES = computed(() => {
  const out = [
    {
      id: "svc:services",
      name: "サービス",
      // **タブを開かなくても分かる**のがこのペインの値打ちなので、そこを説明に書く
      desc: "サーバーで動き続けるプリンター・待ち行列の一覧。開始・停止もできる。"
    },
    { id: "admin:sessions", name: "セッション管理", desc: "このアプリが開いている接続の一覧。切断もできる。" },
    { id: "admin:logs", name: "ログ", desc: "このアプリの操作記録。" }
  ];
  if (authStore.isAdmin) {
    out.push({ id: "admin:users", name: "ユーザー管理", desc: "このアプリのログインユーザーを管理する。" });
  }
  return out;
});

/**
 * すでにワークスペースで開かれているか（「開く」か「表示」かの出し分け）。
 * **判定は (機能, システム) の組**——A の SQL が開いていても B の SQL は「開く」。
 */
function isOpen(id: string, scoped = true): boolean {
  const tab = tabIdFor(id, scoped);
  return workspaceStore.groups().some((g) => g.tabs.includes(tab));
}

const selected = computed(() => systemsStore.current);

/** システムを選ぶ。選び終えたらメニューへ進む */
function selectSystem(ref: string): void {
  systemsStore.select(ref);
  workspaceStore.showSystemPicker = false;
  workspaceStore.showLauncher = true;
}

/**
 * そのタブ ID（`20260802-tabs-own-system`）。
 *
 * IBM i の機能は**システムごとに別のタブ**になる（`sql:query@own:a`）。
 * このアプリ自身の画面（`scoped: false`。サービス一覧・管理）はシステムに紐づかないので
 * ID をそのまま使う。
 */
function tabIdFor(id: string, scoped: boolean): string {
  const sys = scoped ? systemsStore.menuSystem : undefined;
  return sys ? makePaneTabId(id, sys) : id;
}

/**
 * 機能・管理画面を開く。**すでに開いていれば開き直さず、そこへ移動する**——
 * 「機能選択からアプリへ単純に移動したい」経路を、同じカードで兼ねるため。
 *
 * **開き直しでシステムを付け替えない**（`20260802-tabs-own-system`）。以前は
 * `assignSystem` で既存タブを今のシステムへ付け替えていたが、それは
 * **実行済みの結果が別システムのものに化ける**ということ。いまは (機能, システム) の
 * 組ごとに別のタブなので、付け替える必要そのものが無い。
 */
const NATIVE_HOST_FEATURES = new Set([
  "list:jobs",
  "list:objects",
  "list:users",
  "sql:query",
  "plan:explain",
  "transfer:data",
  "msg:queue",
  "ifs:files",
  "dtaq:entries",
  "spool:files",
  "cmd:prompt",
  "pgm:call",
  "pcml:call"
]);

const NATIVE_APP_PANES = new Set([
  "svc:services",
  "admin:sessions",
  "admin:logs",
  "admin:users"
]);

function openFeature(id: string, scoped = true): void {
  if (scoped && NATIVE_HOST_FEATURES.has(id) && systemsStore.menuSystem) {
    const tab = tabIdFor(id, true);
    const existing = workspaceStore.groupOf(tab);
    if (existing) {
      workspaceStore.setActiveTab(existing.id, tab);
      workspaceStore.focus(existing.id);
    } else {
      workspaceStore.addSession(tab, systemsStore.menuSystem);
    }
    workspaceStore.showLauncher = false;
    openConfigured.error.value = "";
    return;
  }
  if (!scoped && NATIVE_APP_PANES.has(id)) {
    const tab = tabIdFor(id, false);
    const existing = workspaceStore.groupOf(tab);
    if (existing) {
      workspaceStore.setActiveTab(existing.id, tab);
      workspaceStore.focus(existing.id);
    } else {
      workspaceStore.addSession(tab);
    }
    workspaceStore.showLauncher = false;
    openConfigured.error.value = "";
    return;
  }
  // Unwired host-service / admin panes remain in source without falling back to legacy APIs.
  openConfigured.error.value = MSG_NATIVE_UNAVAILABLE;
}

/**
 * セッション設定から接続する。**中身は `openConfigured` に出してある**
 * （`20260802-printer-report-history`）——サービス一覧からも同じ操作ができるようになり、
 * 「開いていればタブへ戻す」「装置名の二重掴みを断る」「監視はセッションとして開かない」
 * という判断を 2 か所に持ちたくないため。
 */
const connect = openConfigured.open;
</script>

<template>
  <div class="launcher" :class="'view-' + viewMode">
    <div class="view-toggle" role="group" aria-label="表示切り替え">
      <button :class="{ active: viewMode === 'card' }" title="カード表示" @click="setViewMode('card')">
        ▦ カード
      </button>
      <button :class="{ active: viewMode === 'list' }" title="一覧表示" @click="setViewMode('list')">
        ☰ 一覧
      </button>
    </div>
    <p v-if="error" class="err">{{ error }}</p>

    <!-- システム選択画面。未選択なら常にここ。選択済みでもパンくずから来られる -->
    <template v-if="!systemsStore.menuSystem || workspaceStore.showSystemPicker">
      <p class="sec">システム</p>
      <div class="cards">
        <ConfigCard
          v-for="s in systemsStore.systems"
          :key="s.ref"
          kind="system"
          :system="s"
          :dense="viewMode === 'list'"
          :selected="s.ref === systemsStore.menuSystem"
          @select="selectSystem"
          @done="systemsStore.refresh()"
        />
        <ConfigCard v-if="addingSystem" kind="system" creating @done="addingSystem = false" @cancel="addingSystem = false" />
        <button v-else class="add" @click="addingSystem = true">＋ システムを追加</button>
      </div>
      <p v-if="systemsStore.loaded && systemsStore.systems.length === 0" class="empty">
        システムがまだありません。接続先とユーザーを登録してください。
      </p>
    </template>

    <!-- 選択後: セッションと機能 -->
    <template v-else>
      <!-- **どのシステムのメニューを見ているか**を、タブと同じ色で示す -->
      <p class="sec">
        <SystemDot v-if="systemsStore.menuSystem" :system-ref="systemsStore.menuSystem" />
        のセッション
      </p>
      <div class="cards">
        <ConfigCard
          v-for="s in systemsStore.currentSessions"
          :key="s.ref"
          kind="session"
          :session="s"
          :dense="viewMode === 'list'"
          :connecting="connecting === s.ref"
          :opened="openedSession(s.ref) !== undefined"
          @open="connect($event)"
          @open-new="connect($event, true)"
          @done="systemsStore.refresh()"
        />
        <ConfigCard
          v-if="addingSession"
          kind="session"
          creating
          :parent-system="systemsStore.menuSystem"
          @done="addingSession = false"
          @cancel="addingSession = false"
        />
        <button v-else class="add" @click="addingSession = true">＋ {{ selected?.name }} にセッションを追加</button>
      </div>

      <p class="sec">このシステムの機能</p>
      <div class="cards">
        <div v-for="f in FEATURES" :key="f.id" class="fn">
          <div class="nm">{{ f.name }}</div>
          <div class="desc">{{ f.desc }}</div>
          <div class="foot">
            <button class="btn ghost" @click="openFeature(f.id)">{{ isOpen(f.id) ? "表示" : "開く" }}</button>
          </div>
        </div>
      </div>
      <p class="note">
        機能はセッションを開かなくても使えます。システムを選んだ時点で認証情報が揃っているためです。
      </p>
    </template>

    <!--
      アプリ自身の画面。**システムの選択に依存しない**——扱うのは IBM i のデータではなく
      このアプリだからである。

      以前は「選択後」の段の中にあったが、それだと**サーバー設定のシステムしか無い環境で、
      一般ユーザーがどの画面にも辿り着けない**（サーバー設定は admin にしか見えないので
      選べるシステムが 0 件になる）。サービス一覧を「見るだけは許す」と決めた以上、
      入口が閉じていては意味が無い。
    -->
    <p class="sec">アプリ</p>
    <div class="cards">
      <div v-for="a in APP_PANES" :key="a.id" class="fn app">
        <div class="nm">{{ a.name }}</div>
        <div class="desc">{{ a.desc }}</div>
        <div class="foot">
          <button class="btn ghost" @click="openFeature(a.id, false)">{{ isOpen(a.id, false) ? "表示" : "開く" }}</button>
        </div>
      </div>
    </div>
    <p class="note">これらは IBM i ではなく、このアプリ自身を扱います。</p>
  </div>
</template>

<style scoped>
.launcher {
  padding: 18px 22px 28px;
  overflow: auto;
  height: 100%;
  box-sizing: border-box;
  background: var(--paper);
  color: var(--ink);
}
.sec {
  font-size: 0.74rem;
  font-weight: 600;
  color: var(--muted);
  letter-spacing: 0.04em;
  margin: 0 0 10px;
  display: flex;
  align-items: center;
  gap: 10px;
}
.sec:not(:first-child) {
  margin-top: 24px;
}
.sec::after {
  content: "";
  flex: 1;
  height: 1px;
  background: var(--line);
}
.cards {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(225px, 1fr));
  gap: 12px;
}

/* 表示切り替え。端末ごとの好みなので localStorage に持つ */
.view-toggle {
  display: inline-flex;
  margin-bottom: 14px;
  border: 1px solid var(--line);
  border-radius: var(--radius-sm);
  overflow: hidden;
  background: var(--card);
}
.view-toggle button {
  border: none;
  border-radius: 0;
  font-size: 0.78rem;
  padding: 4px 12px;
  background: transparent;
  color: var(--muted);
}
.view-toggle button + button {
  border-left: 1px solid var(--line);
}
.view-toggle button.active {
  background: var(--accent-soft);
  color: var(--accent);
  font-weight: 600;
}

/* 一覧表示: 1 列にして、各カードを横並びのコンパクト行にする（件数が多いとき用） */
.view-list .cards {
  grid-template-columns: 1fr;
  gap: 6px;
}
.view-list .fn,
.view-list .add {
  min-height: 0;
}
.view-list .fn {
  flex-direction: row;
  align-items: center;
  gap: 12px;
  padding: 8px 14px;
}
.view-list .fn .desc {
  flex: 1;
}
.view-list .fn .foot {
  margin-top: 0;
  padding-top: 0;
}
.view-list .add {
  padding: 8px 14px;
}
.add {
  border: 1px dashed var(--line);
  border-radius: var(--radius-md);
  background: var(--surface-subtle);
  color: var(--muted);
  font: inherit;
  font-size: 0.82rem;
  font-weight: 500;
  min-height: 92px;
  cursor: pointer;
  transition: border-color 0.12s ease, color 0.12s ease, background-color 0.12s ease;
}
.add:hover {
  border-color: var(--accent);
  color: var(--accent);
  background: var(--accent-soft);
}
.fn {
  border: 1px solid var(--line);
  border-radius: var(--radius-md);
  padding: 13px 14px;
  background: var(--card);
  display: flex;
  flex-direction: column;
  transition: border-color 0.12s ease, box-shadow 0.12s ease, transform 0.12s ease;
}
.fn:hover {
  border-color: color-mix(in srgb, var(--accent) 60%, var(--line));
  box-shadow: 0 4px 14px rgba(0, 0, 0, 0.08);
}
.fn .nm {
  font-weight: 700;
  font-size: 0.88rem;
  margin-bottom: 4px;
  color: var(--ink);
}
.fn .desc {
  font-size: 0.76rem;
  color: var(--muted);
  line-height: 1.55;
}
.fn .foot {
  margin-top: auto;
  padding-top: 12px;
  display: flex;
  justify-content: flex-end;
}
/* アプリ自身の画面は、IBM i の機能と視覚的に分ける */
.fn.app {
  background: var(--surface-subtle);
}
.btn {
  border: 1px solid var(--accent);
  background: var(--accent);
  color: #ffffff;
  border-radius: var(--radius-sm);
  padding: 4px 12px;
  font: inherit;
  font-size: 0.78rem;
  font-weight: 600;
  cursor: pointer;
}
.btn.ghost {
  background: var(--accent-soft);
  border-color: color-mix(in srgb, var(--accent) 35%, transparent);
  color: var(--accent);
}
.btn.ghost:hover {
  background: var(--accent);
  border-color: var(--accent);
  color: #ffffff;
}
.note,
.empty {
  margin-top: 12px;
  font-size: 0.8rem;
  color: var(--muted);
}
.err {
  color: var(--danger);
  background: var(--danger-soft);
  border: 1px solid color-mix(in srgb, var(--danger) 40%, var(--line));
  border-radius: var(--radius-sm);
  padding: 8px 12px;
  font-size: 0.82rem;
  margin: 0 0 12px;
}
</style>
