<script setup lang="ts">
/**
 * 単一アプリ専用の最小画面（`embed.html`のルート）。`.aidev/works/20260924-vscode-extension/
 * design.md`「設計方針4」・architecture.md「コンポーネント/モジュール」。
 *
 * 既存のワークスペースUI（`App.vue`）のタブ帯・システム切替・ランチャーは一切持たない。
 * `app`（emulator/printer/spool/sql/ifs）に応じて対象ペイン1つだけをマウントする。
 * 接続前の待機画面に`SettingsForm`を置き、「保存」ボタン（または「接続」「開く」）で設定ファイル（`.ts5250emu`等）へ書く（`decisions.md` D23/D33。
 * 以前はヘッダーの⚙からポップアップで開いていた——接続中に設定を変えても反映できないので廃止した）。
 *
 * **接続経路がapp種別で違う**（design.md「設計方針3」。tasks工程での訂正・`decisions.md` D3）:
 * - emulator/printer（セッション）: `ConnectPayload`の`host`/`port`/`user`/`password`等を直接
 *   `openSession()`/`openPrinterSession()`へ渡す（`WsOpen`の「ブラウザ直指定」モード）
 * - spool/sql/ifs: 拡張ホストが個人設定へ登録した`systemRef`
 *   （`own:<id>`）を、そのまま対象ペインの`system` propへ渡す（REST層がsystem参照を要求するため）
 */
import { computed, ref, watch } from "vue";
import EmulatorPane from "./components/EmulatorPane.vue";
import PrinterPane from "./components/PrinterPane.vue";
import SpoolPane from "./components/SpoolPane.vue";
import SqlPane from "./components/SqlPane.vue";
import IfsPane from "./components/IfsPane.vue";
import SettingsForm from "./components/SettingsForm.vue";
import ViewSettingsMenu from "./components/ViewSettingsMenu.vue";
import DesignMenu from "./components/DesignMenu.vue";
import SessionInfo from "./components/SessionInfo.vue";
import { embedStore, postToHost } from "./stores/embed.js";
import { closeSession } from "./session-controller.js";
import { openNativeSession, openNativePrinter } from "./native/vue-session.js";
import { NativeRequestError } from "./native/api.js";
import { makePaneTabId } from "./paneLabels.js";
import { sessionsStore, type SessionMeta } from "./stores/sessions.js";
import { systemsStore } from "./stores/systems.js";
import { featureOf } from "./features.js";
import { REPORT_VIEW_KEYS, type ViewKey } from "./stores/viewSettings.js";
import { EMBED_APP_EXTENSIONS, EMBED_CONNECTION_KEYS, type EmbedAppKind, type SettingsFormValues } from "./embed-protocol.js";
import { downloadScreenHtml } from "./screenExport.js";
import { settingsColumnsOf } from "./settingsLayout.js";

const props = defineProps<{ app: EmbedAppKind }>();

/**
 * 装置を掴むセッション（emulator・printer）か。**接続／切断・ヘッダーの名前とⓘはセッションだけ**
 * （`decisions.md` D19/D20）。spool/sql/ifsは操作ごとに接続するので「開く」だけ
 */
const isSession = computed(() => props.app === "emulator" || props.app === "printer");

const sessionId = ref<string | undefined>();
const connecting = ref(false);
const connectError = ref<string | undefined>();

/**
 * app種別ごとのペイン機能ID（`paneLabels.ts`の語彙）。**Recordのキーを`EmbedAppKind`から
 * 型で導出する**——三項演算子の連鎖（最後をelseで受ける書き方）だと、`EmbedAppKind`に
 * 種別が増えても既存のelse分岐にそのまま落ち、コンパイルエラーにならず気づけない
 * （taskcheck T6の指摘）。ここはRecordのキー網羅チェックに任せる
 */
const APP_FEATURES: Record<Exclude<EmbedAppKind, "emulator" | "printer">, string> = {
  spool: "spool:files",
  sql: "sql:query",
  ifs: "ifs:files"
};

/**
 * spool/sql/ifs用のタブIDとsystemRef。**両方揃って初めて意味を持つ**ので
 * 1つのcomputedにまとめる（`exactOptionalPropertyTypes`下で `system?: string` prop に
 * `string | undefined` を渡さずに済むよう、undefinedならペインごと出さない）
 */
const restTarget = computed(() => {
  const ref = embedStore.connect?.systemRef;
  if (!ref || props.app === "emulator" || props.app === "printer") return undefined;
  return { tabId: makePaneTabId(APP_FEATURES[props.app], ref), system: ref, ifsPath: embedStore.connect?.ifsPath || "/", sqlInitial: embedStore.connect?.sqlInitial ?? "" };
});

/**
 * `⚙ 表示`（`ViewSettingsMenu`）を出す対象。`App.vue`の`viewMenuTarget`と同じ判断
 * （emulatorは全項目、printer/spoolは帳票向けに絞った`REPORT_VIEW_KEYS`のみ。
 * sql/ifsは5250画面でも帳票でもないので出さない）を、この画面の状態から導く
 */
const viewMenuTarget = computed<{ sessionId: string; keys?: readonly ViewKey[] } | undefined>(() => {
  if (props.app === "emulator") return sessionId.value ? { sessionId: sessionId.value } : undefined;
  // プリンターセッションはセッションID、スプールはタブIDを鍵にする（`App.vue`と同じ）
  if (props.app === "printer") return sessionId.value ? { sessionId: sessionId.value, keys: REPORT_VIEW_KEYS } : undefined;
  if (props.app === "spool" && restTarget.value) return { sessionId: restTarget.value.tabId, keys: REPORT_VIEW_KEYS };
  return undefined;
});

watch(
  () => embedStore.connect,
  async (payload) => {
    if (!payload) return;
    if (payload.systemRef) {
      void systemsStore.refresh();
    }
    if (!isSession.value) return; // spool/sql/ifsはsystemRefをpropsへ渡すだけで済む
    // **二重発火を防ぐ**（`composables/openConfigured.ts`の`if (connecting.value) return;`と
    // 同じ理由）。`await openSession()`の最中にもう一度`connect`/`saved`が来ると、
    // 後から解決した方が`sessionId`を上書きし、先勝ちのセッションが孤児のまま残る
    // （taskcheck T6の指摘）
    if (connecting.value) return;
    // **再接続時（connectが再び来たとき）、前のセッションを畳んでから開き直す。** 畳まずに`sessionId`を
    // 上書きすると、サーバー側に古いセッションが孤児として残り続ける
    // （taskcheck cross: `01-embed-ui`の自己点検で発見）
    if (sessionId.value) closeSession(sessionId.value);
    sessionId.value = undefined;
    connecting.value = true;
    connectError.value = undefined;
    try {
      const printer = props.app === "printer";
      if (!payload.sessionRef) {
        throw new Error("保存済みのセッション設定が指定されていないため接続できません");
      }
      // ⓘ（`SessionInfo`）に出す情報。本来のアプリはセッション設定から同じものを載せる（D19）
      const meta: SessionMeta = { host: payload.host, ...(printer ? { sessionType: "printer" as const } : {}) };
      if (payload.port !== undefined) meta.port = payload.port;
      if (payload.tls !== undefined) meta.tls = payload.tls;
      if (payload.ccsid !== undefined) meta.ccsid = payload.ccsid;
      if (payload.screenSize !== undefined) meta.screenSize = payload.screenSize;
      if (payload.password !== undefined) meta.autoSignon = true;
      if (payload.terminal !== undefined) meta.terminal = payload.terminal;
      if (payload.deviceName !== undefined) meta.deviceName = payload.deviceName;
      if (payload.user !== undefined) meta.signonUser = payload.user;
      if (payload.katakanaVariant !== undefined) meta.katakanaVariant = payload.katakanaVariant;
      if (payload.watermark !== undefined) meta.watermark = payload.watermark;
      const label = payload.title ?? payload.host;
      sessionId.value = printer
        ? await openNativePrinter(payload.sessionRef, label, meta, payload.systemRef)
        : await openNativeSession(payload.sessionRef, label, meta, payload.systemRef);
    } catch (e) {
      connectError.value = formatConnectError(e);
    } finally {
      connecting.value = false;
    }
  },
  { immediate: true }
);

function formatConnectError(e: unknown): string {
  if (e instanceof NativeRequestError) {
    const tag = e.status ? `HTTP ${e.status} ${e.code}` : e.code;
    if (e.code === "CONNECTION_FAILED_TLS") {
      return `TLS 接続に失敗しました（証明書または TLS 設定・ポート番号を確認してください） [${tag}]`;
    }
    if (e.code === "CONNECTION_FAILED_CONNECT") {
      return `ホストへ TCP 接続できませんでした（DNS・ホスト名・ポート・ファイアウォールを確認してください） [${tag}]`;
    }
    if (e.code === "CONNECTION_FAILED_NEGOTIATION") {
      return `ホストとのネゴシエーションに失敗しました（装置名の重複や接続制限を確認してください） [${tag}]`;
    }
    if (e.code === "CONNECTION_ENDED" || e.code.startsWith("CONNECTION_FAILED_")) {
      return `ホストへの接続が終了しました（ホスト名・ポート・TLS設定・装置名の重複を確認してください） [${tag}]`;
    }
    if (e.code === "CONNECT_TIMEOUT") {
      return `ホストへの接続がタイムアウトしました [${tag}]`;
    }
    if (e.code === "CONFLICT") {
      return `接続設定または証明書・装置状態が競合しています [${tag}]`;
    }
    if (e.code === "NOT_FOUND") {
      return `保存済みセッション設定が見つかりません [${tag}]`;
    }
    return `${e.message} [${tag}]`;
  }
  return e instanceof Error ? e.message : String(e);
}

/**
 * **接続を持つのはセッション（emulator・printer）だけ**（`decisions.md` D19/D20。サーバーの実装で確かめた）——
 * スプール・IFSは操作ごとに接続して閉じ、SQLはサーバーのプールが接続を持つ（タブ単位の接続が無い）。
 * だからセッションは「接続／切断」、それ以外は「開く」だけ（切断は無い）。「開く」を残すのは、
 * 開いた瞬間にペインがホストへ一覧を取りに行くため——設定だけ直したいときに取得を走らせない
 */
const openLabel = computed(() => (isSession.value ? "接続" : "開く"));

/**
 * 「接続」「開く」ボタン押下。拡張ホストへ要求を送るだけ——実際に開くのは`embedStore.connect`の変化を見る上の watch。
 * **未保存の変更があれば先に保存を送る**（利用者の指定。D33）——拡張ホストはメッセージを順に処理するので、
 * `save`→`connect`の順に届けば保存し終えたファイルで接続する（D23）
 */
function requestConnect(): void {
  save();
  postToHost({ type: "connect" });
}

/**
 * 設定フォームの入力中の値。**「接続」ボタンの可否と種類の表示はこちらを見る**——`embedStore.loaded`は
 * 保存するまで古い。ファイルが外で書き換えられたら（`loadedRev`が進む）捨てる
 */
const draft = ref<SettingsFormValues | undefined>();
/** フォームに打ちかけの不正な値（ポート等）がある間は保存も接続もさせない（保存すると値が消える） */
const draftInvalid = ref(false);
/**
 * 保存の状態。**保存は「保存」ボタン（または「接続」「開く」）を押したときだけ**（利用者の指定。D33。
 * 以前は入力のたびに間引いて自動保存していた——1文字ごとに保存が走るのを嫌われた）
 */
const saveState = ref<"clean" | "dirty" | "saving" | "saved">("clean");
const saveStateLabel = computed(
  () => ({ clean: "", dirty: "未保存の変更があります", saving: "保存しています…", saved: "保存しました" })[saveState.value]
);
watch(
  () => embedStore.loadedRev,
  () => {
    draft.value = undefined;
    draftInvalid.value = false;
    saveState.value = "clean";
  }
);
watch(
  () => embedStore.savedRev,
  () => {
    // 応答を待つ間に次の入力が来ていたら（dirty）、そちらの表示を残す
    if (saveState.value === "saving") saveState.value = "saved";
  }
);
watch(
  () => embedStore.error,
  (e) => {
    if (e !== undefined && saveState.value === "saving") saveState.value = "dirty"; // 失敗はエラー欄が出す。変更は残っている
  }
);

/** フォームの値が変わった（`undefined`＝打ちかけの不正な値がある）。ここでは書かない */
function onFormChange(v: SettingsFormValues | undefined): void {
  draftInvalid.value = v === undefined;
  if (v) draft.value = v;
  saveState.value = "dirty";
}
/** 未保存の変更をファイルへ書く（拡張ホストの`handleSave`がディスクまで保存する） */
function save(): void {
  if (saveState.value !== "dirty" || draftInvalid.value || !draft.value) return;
  saveState.value = "saving";
  postToHost({ type: "save", payload: draft.value });
}

/**
 * 設定の列数（`SettingsForm`と同じ表`settingsLayout.ts`を読む）。カードの幅はこれで決める——親（`.status.idle`）は
 * 中身の幅に縮むので%が効かず、固定幅でないとカードも縮む（D22/D23で踏んだ）。狭い画面は`max-width`で縮み、
 * フォームの`grid`が1列へ折り返す（D24）
 */
const settingsColumns = computed(() => settingsColumnsOf(props.app).length);
const cardWidth = computed(() => `${settingsColumns.value * 300 + 48}px`);

/** 接続先のホストが決まっているか（入力中の値を優先） */
const hasHost = computed(() => ((draft.value ?? embedStore.loaded)?.host ?? "").trim() !== "");

/**
 * 「切断」（セッション）／「閉じる」（spool/sql/ifs）ボタン押下。どちらも待機画面（設定）へ戻る。
 * spool/sql/ifsは接続を持たないが、戻らないと設定を変えられない（D23で設定は待機画面にだけ置いた）。
 * セッションでは`{type:"close"}`を送ってセッションを閉じる——ファイルを閉じる
 * だけだとサーバーは再接続の猶予（90秒）の間セッション＝装置を保持する（D17で実測）。
 * **ファイルの内容は変えない**——`embedStore.loaded`は触らないので、次に「接続」を押せば同じ設定で開ける
 */
function disconnect(): void {
  if (sessionId.value) closeSession(sessionId.value);
  sessionId.value = undefined;
  showInfo.value = false;
  embedStore.connect = undefined;
  connectError.value = undefined;
}

/** ヘッダー左の名前（本来のアプリのタブ名と同じく、セッションの`label`） */
const sessionLabel = computed(() => (sessionId.value ? sessionsStore.get(sessionId.value)?.label : undefined));
/** ヘッダー左のⓘ（本来のアプリのタブと同じ`SessionInfo`を出す） */
const showInfo = ref(false);

/**
 * 待機表示に出す「これは何か」（利用者の要望。D19）。ボタンだけだとエミュレータなのか
 * スプールなのか分からない。種類と一行説明はランチャーのカードと同じ文言（`features.ts`）
 */
const idleInfo = computed(() => {
  const c = draft.value ?? embedStore.loaded;
  let kind: string;
  let desc: string;
  if (props.app === "emulator") {
    const is3270 = c?.terminal === "3270";
    kind = is3270 ? "3270端末" : "5250端末";
    desc = is3270 ? "メインフレームの3270画面に接続して操作する。" : "IBM i の5250画面に接続して操作する。";
  } else if (props.app === "printer") {
    kind = "プリンター";
    desc = "ホストのプリンター装置として待ち受け、届いた帳票を表示する。";
  } else {
    const f = featureOf(APP_FEATURES[props.app]);
    kind = f?.name ?? props.app;
    desc = f?.desc ?? "";
  }
  return { kind, desc };
});
const idleError = computed(() => connectError.value ?? embedStore.error);

/** 設定フォームの初期値。**ファイルの現在値だけを見る**（以前は接続時の値を優先しており、保存後も古い値が出た。D23） */
const settingsInitial = computed<SettingsFormValues>(() => {
  const c = embedStore.loaded;
  const v: SettingsFormValues = { host: c?.host ?? "" };
  if (c?.port !== undefined) v.port = c.port;
  if (c?.tls !== undefined) v.tls = c.tls;
  if (c?.ccsid !== undefined) v.ccsid = c.ccsid;
  if (c?.spoolCcsid !== undefined) v.spoolCcsid = c.spoolCcsid;
  if (c?.katakanaVariant !== undefined) v.katakanaVariant = c.katakanaVariant;
  if (c?.terminal !== undefined) v.terminal = c.terminal;
  if (c?.screenSize !== undefined) v.screenSize = c.screenSize;
  if (c?.watermark !== undefined) v.watermark = c.watermark;
  if (c) for (const key of EMBED_CONNECTION_KEYS) if (c[key] !== undefined) Object.assign(v, { [key]: c[key] });
  if (c?.deviceName !== undefined) v.deviceName = c.deviceName;
  if (c?.user !== undefined) v.user = c.user;
  return v;
});

/**
 * 今の画面をHTMLで保存する（`App.vue`の`saveScreenHtml`と同じ機能をVSCode拡張側にも出す。
 * 利用者の要望）。**サーバーへ往復しない**——`downloadScreenHtml`はブラウザ側のスナップショットを
 * その場でHTML化しBlob URL経由でダウンロードさせる。VSCodeのWebView内でこれを動かすには、
 * shellの`<iframe>`（`webviewHtml.ts`）に`allow-downloads`のsandboxトークンが要る
 * （Playwrightで実際に再現して確認済み——無いとダウンロードが黙ってブロックされる）
 */
function saveScreenHtml(): void {
  if (sessionId.value) downloadScreenHtml(sessionId.value);
}
</script>

<template>
  <div class="embed-root">
    <header class="embed-header">
      <!-- 左: 名前とⓘ（本来のアプリのタブと同じ。D19）。接続中のセッション（emulator・printer）だけ——ⓘはセッションの情報なので -->
      <div v-if="isSession && sessionId" class="title-group">
        <span class="title">{{ sessionLabel }}</span>
        <span class="info-wrap">
          <button class="info" title="セッション情報" @click="showInfo = !showInfo">ⓘ</button>
          <SessionInfo v-if="showInfo" :session-id="sessionId" @close="showInfo = false" />
        </span>
      </div>
      <!-- 今の画面を自己完結HTMLで保存（`App.vue`の`⬇ HTML`と同じ機能） -->
      <button
        v-if="app === 'emulator' && sessionId"
        class="settings-btn"
        title="今の画面を HTML で保存する（見えているとおり・単体で開ける）"
        @click="saveScreenHtml"
      >
        ⬇ HTML
      </button>
      <!-- 切断（D17）。**セッション（emulator・printer）だけ**——他は接続を持たない（D19）。
           spool/sql/ifsは「閉じる」で待機画面（設定）へ戻る（D23） -->
      <button v-if="isSession && sessionId" class="settings-btn" title="切断する" @click="disconnect">切断</button>
      <button v-if="!isSession && restTarget" class="settings-btn" title="閉じて設定に戻る" @click="disconnect">閉じる</button>
      <ViewSettingsMenu
        v-if="viewMenuTarget"
        :key="viewMenuTarget.sessionId"
        :session-id="viewMenuTarget.sessionId"
        :keys="viewMenuTarget.keys"
      />
      <DesignMenu />
    </header>
    <div class="embed-body">
      <EmulatorPane v-if="app === 'emulator' && sessionId" :session-id="sessionId" :focused="true" />
      <PrinterPane v-else-if="app === 'printer' && sessionId" :session-id="sessionId" :focused="true" />
      <template v-else-if="!isSession && restTarget">
        <SpoolPane v-if="app === 'spool'" :tab-id="restTarget.tabId" :active="true" :system="restTarget.system" />
        <SqlPane v-else-if="app === 'sql'" :tab-id="restTarget.tabId" :active="true" :system="restTarget.system" :initial-sql="restTarget.sqlInitial" />
        <IfsPane v-else :tab-id="restTarget.tabId" :active="true" :system="restTarget.system" :initial-path="restTarget.ifsPath" />
      </template>
      <p v-else-if="connecting" class="status">接続中…</p>
      <!-- 待機表示: 何の機能か・どこへ繋ぐかを出す（D19）。エラーもここに出す——ボタンと別分岐にすると
           失敗後に押し直せない（D17） -->
      <div v-else class="status idle">
        <div class="idle-card" :style="{ width: cardWidth }">
          <div class="kind">{{ idleInfo.kind }}</div>
          <p class="desc">{{ idleInfo.desc }}</p>
          <p v-if="embedStore.loaded?.title" class="file">
            {{ embedStore.loaded.title }}{{ EMBED_APP_EXTENSIONS[app] }}
            <span class="save-state" role="status">{{ saveStateLabel }}</span>
          </p>
          <!-- ボタンは設定の上——設定済みなら押すだけのことが多く、欄（透かし等）が多いと下はスクロールしないと見えない -->
          <p v-if="idleError" class="error">{{ idleError }}</p>
          <div class="actions">
            <!-- 保存は押したときだけ（D33）。「接続」「開く」は未保存の変更を保存してから繋ぐ -->
            <button class="save-btn" :disabled="saveState !== 'dirty' || draftInvalid" @click="save">保存</button>
            <button
              class="connect-btn"
              :disabled="!hasHost || draftInvalid"
              :title="draftInvalid ? '入力に誤りがあります' : hasHost ? '' : 'ホストを入力してください'"
              @click="requestConnect"
            >
              {{ openLabel }}
            </button>
          </div>
          <!-- 設定はここで編集する。ファイルが読めないとき（loaded無し）は出さない——壊れたファイルを上書きしないため -->
          <SettingsForm v-if="embedStore.loaded" :key="embedStore.loadedRev" :initial="settingsInitial" :app="app" @change="onFormChange" />
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.embed-root {
  display: flex;
  flex-direction: column;
  height: 100vh;
  width: 100vw;
  background: var(--paper);
  color: var(--ink);
}
.embed-header {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 8px;
  min-height: 36px;
  box-sizing: border-box;
  padding: 0 12px;
  background: var(--card);
  border-bottom: 1px solid var(--line);
  flex: none;
}
.settings-btn {
  font-size: 12.5px;
  padding: 3px 10px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--line);
  background: var(--paper);
  color: var(--ink);
  cursor: pointer;
}
.settings-btn:hover {
  border-color: var(--accent);
  color: var(--accent);
  background: var(--surface-hover);
}
.embed-body {
  flex: 1;
  min-height: 0;
  display: flex;
}
.embed-body > * {
  flex: 1 1 auto;
  min-width: 0;
  min-height: 0;
}
.status {
  flex: 0 1 auto;
  margin: auto;
  font-family: var(--mono);
  font-size: 13px;
  color: var(--muted);
}
.status .error {
  color: var(--danger);
  background: var(--danger-soft);
  border: 1px solid color-mix(in srgb, var(--danger) 40%, var(--line));
  border-radius: var(--radius-sm);
  padding: 7px 12px;
  font-size: 12.5px;
}
.idle-card {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 12px;
  max-width: 100%;
  box-sizing: border-box;
  padding: 22px 26px;
  background: var(--card);
  border: 1px solid var(--line);
  border-radius: 12px;
  box-shadow: 0 8px 24px rgba(0, 0, 0, 0.12);
}
.idle-card .kind {
  font-size: 17px;
  font-weight: 700;
  color: var(--ink);
}
.idle-card .desc {
  margin: 0;
  text-align: center;
  color: var(--muted);
  font-family: var(--sans);
  font-size: 12.5px;
}
.idle-card .file {
  margin: 0;
  font-size: 12px;
  display: flex;
  flex-wrap: wrap;
  justify-content: center;
  align-items: center;
  gap: 6px 10px;
  color: var(--ink);
}
.idle-card .save-state {
  padding: 1px 8px;
  border-radius: 999px;
  font-size: 11px;
  background: var(--surface-subtle);
  border: 1px solid var(--line);
  color: var(--muted);
}
.idle-card .error {
  margin: 0;
  width: 100%;
  box-sizing: border-box;
}
.title-group {
  display: flex;
  align-items: center;
  gap: 6px;
  margin-right: auto;
  min-width: 0;
}
.title-group .title {
  font-family: var(--mono);
  font-size: 13px;
  font-weight: 600;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.info-wrap {
  position: relative;
}
.info-wrap .info {
  border: none;
  background: transparent;
  color: var(--muted);
  cursor: pointer;
  padding: 2px 4px;
  font-size: 13px;
}
.info-wrap .info:hover {
  color: var(--accent);
  background: transparent;
}
.status.idle {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 10px;
  max-height: 100%;
  max-width: 100%;
  overflow-y: auto;
  padding: 16px;
  box-sizing: border-box;
}
.idle-card .actions {
  display: flex;
  gap: 10px;
}
.save-btn {
  font-family: var(--mono);
  font-size: 12.5px;
  padding: 6px 20px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--line);
  background: var(--paper);
  color: var(--ink);
  cursor: pointer;
}
.save-btn:disabled {
  color: var(--muted);
  cursor: default;
}
.connect-btn {
  font-family: var(--mono);
  font-size: 12.5px;
  font-weight: 600;
  padding: 6px 22px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--accent);
  background: var(--accent);
  color: #ffffff;
  cursor: pointer;
}
.connect-btn:hover:not(:disabled) {
  background: color-mix(in srgb, var(--accent) 88%, #000);
  border-color: color-mix(in srgb, var(--accent) 88%, #000);
  color: #ffffff;
}
.connect-btn:disabled {
  border-color: var(--line);
  background: var(--surface-subtle);
  color: var(--muted);
  cursor: default;
}
</style>
