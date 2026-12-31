import { ref, watch, type Ref } from "vue";
import { authStore } from "../stores/auth.js";
import { systemsStore } from "../stores/systems.js";
import { sessionsStore } from "../stores/sessions.js";
import { workspaceStore } from "../stores/workspace.js";
import { watchesStore } from "../stores/watches.js";
import { makePaneTabId } from "../paneLabels.js";
import { openNativePrinter, openNativeSession } from "../native/vue-session.js";
import { NativeRequestError } from "../native/api.js";
import { parseSettingsRef } from "../native/settings.js";
import { MSG_NATIVE_UNAVAILABLE } from "./opMessages.js";

/**
 * **保存済みセッション設定を開く唯一の経路**（`20260802-printer-report-history`）。
 *
 * もとはランチャーの中だけにあった。サービス一覧からもプリンターを開けるようにするにあたって
 * 書き写すと、「開いていればタブへ戻す」「装置名の二重掴みを断る」「監視はセッションとして
 * 開かない」という**判断が 2 か所**になる。どれも実機で踏んだ失敗から入った規則なので、
 * 片方だけ直る形にはしない。
 */

/**
 * その設定で既に開いているセッション（あれば）。
 *
 * **システムを切り替えて戻ってきたときの誤操作を防ぐのが目的。** 戻るとメニューに出るのは
 * この設定カードだけで、タブが生きていることが見えない。そこで「接続」を押すと 2 本目が開き、
 * 装置名を固定していればホストが「使用中」としてネゴシエーション中にソケットを切る
 * （`SESSION_CLOSED: closed during negotiation`）。開いているならタブへ戻す。
 */
export function openedSession(ref: string): string | undefined {
  return sessionsStore.all.find((x) => x.configRef === ref && x.connected)?.sessionId;
}

/** 同じ装置名で既に開いているセッション（別設定でも衝突する）。 */
function deviceNameInUse(deviceName: string | undefined): string | undefined {
  if (deviceName === undefined) return undefined;
  return sessionsStore.all.find((x) => x.connected && x.meta?.deviceName === deviceName)?.label;
}

/** 既存タブを前面に出してワークスペースへ移る */
export function focusSession(sessionId: string): void {
  const g = workspaceStore.groups().find((x) => x.tabs.includes(sessionId));
  if (g) {
    workspaceStore.setActiveTab(g.id, sessionId);
    workspaceStore.focus(g.id);
  }
  workspaceStore.showLauncher = false;
}

/**
 * 開いている最中の設定 ref と、直近の失敗。
 *
 * **モジュール共有にしてある。** 呼び出しごとに新しい ref を作ると、
 * ランチャーとサービス一覧から同時に押せてしまい、装置名の二重掴みを止められない
 * ——「いま 1 本開いている最中」はアプリに 1 つしかない状態。
 */
const connecting = ref("");
const openError = ref("");
let openGen = 0;

watch(
  () => authStore.identity,
  () => {
    openGen++;
    connecting.value = "";
    openError.value = "";
  },
  { flush: "sync" }
);

export function useOpenConfigured(): {
  connecting: Ref<string>;
  error: Ref<string>;
  open: (ref: string, force?: boolean) => Promise<void>;
} {
  return { connecting, error: openError, open };
}

/** セッション設定から接続する。**資格情報は送らない**——サーバーが参照から解決する */
async function open(ref: string, force = false): Promise<void> {
  const gen = openGen;
  // 二重クリックで同じ装置名のセッションを 2 本開くと、2 本目がホスト側で弾かれる
  if (connecting.value) return;
  // **選択中システムで絞らない**——サービス一覧には別システムのプリンターも並ぶ。
  // `systemsStore.sessions` は全システムぶんを持っている（`currentSessions` だけが絞る）
  const s = systemsStore.sessions.find((x) => x.ref === ref);
  if (!s) return;
  // 既に開いているならタブへ戻す（明示的に「新しいセッション」を選んだときだけ 2 本目を開く）
  const opened = openedSession(ref);
  if (opened !== undefined && !force) {
    focusSession(opened);
    return;
  }
  // **監視は装置名を持たない。** 重複判定を通すと、装置名 undefined 同士で
  // 誤って「使用中」に見えるうえ、そもそも 1 装置 1 接続の制約が無い（research F5）。
  // 監視はサーバーのレジストリが所有するので、セッションとしては開かない
  if (s.sessionType === "dtaqwatch" || s.sessionType === "msgwatch") {
    connecting.value = s.ref;
    openError.value = "";
    try {
      await watchesStore.connect();
      if (gen !== openGen) return;
      const existing = watchesStore.watches.find((w) => w.ref === s.ref);
      if (existing) {
        if (existing.state === "stopped" || existing.state === "error") {
          await watchesStore.resume(existing.id);
          if (gen !== openGen) return;
        }
      } else {
        await watchesStore.start(s.ref);
        if (gen !== openGen) return;
      }
      openWatchConsole(s.system);
    } finally {
      if (gen === openGen) connecting.value = "";
    }
    return;
  }
  const busyLabel = deviceNameInUse(s.deviceName);
  if (busyLabel !== undefined) {
    openError.value =
      `装置名 ${s.deviceName} は「${busyLabel}」が使用中です。` +
      `ホストは 1 つの装置に 1 接続しか許さないため、先に切断してください。`;
    return;
  }
  connecting.value = s.ref;
  openError.value = "";
  try {
    const sys = systemsStore.systems.find((x) => x.ref === s.system);
    const ccsid = s.ccsid ?? sys?.ccsid;
    const katakanaVariant = s.ccsid === undefined ? (s.katakanaVariant ?? sys?.katakanaVariant) : s.katakanaVariant;
    const meta = {
      // **そのセッション自身のシステムから引く**（選択中システムではない）。
      // サービス一覧は別システムのプリンターも並べるので、選択中を見ると別の機械の名前が付く
      host: sys?.host ?? "",
      ...(sys?.port !== undefined ? { port: sys.port } : {}),
      ...(sys?.tls !== undefined ? { tls: sys.tls } : {}),
      ...(sys?.autoSignon !== undefined ? { autoSignon: sys.autoSignon } : {}),
      ...(s.screenSize !== undefined ? { screenSize: s.screenSize } : {}),
      ...(ccsid !== undefined ? { ccsid } : {}),
      ...(katakanaVariant !== undefined ? { katakanaVariant } : {}),
      // **端末の種類は送信側が見る**（3270 は押せるキーが違う）
      ...(s.terminal !== undefined ? { terminal: s.terminal } : {}),
      ...(s.vtEncoding !== undefined ? { vtEncoding: s.vtEncoding } : {}),
      ...(s.deviceName !== undefined ? { deviceName: s.deviceName } : {}),
      // **`MessageQuickView` の既定の待ち行列に使う**（分かるときだけ。`20260924-vscode-extension` D13）。
      // 無いと defaultQueue が空になり、QSYSOPR という無関係な共有待ち行列にフォールバックしてしまう
      // ——実機（PUB400）で確認: MW 灯が点いた要因の実メッセージは自分の待ち行列（signonUser 名）に
      // あり、QSYSOPR には無関係な他ジョブのメッセージしか無かった
      ...(sys?.signonUser !== undefined ? { signonUser: sys.signonUser } : {})
    };
    if (!parseSettingsRef(s.ref)) throw new Error(MSG_NATIVE_UNAVAILABLE);
    if (s.sessionType === "printer") {
      await openNativePrinter(s.ref, s.name, meta, s.system);
    } else if (s.sessionType === "display") {
      await openNativeSession(s.ref, s.name, meta, s.system);
    } else {
      throw new Error(MSG_NATIVE_UNAVAILABLE);
    }
    if (gen !== openGen) return;
    workspaceStore.showLauncher = false;
  } catch (e) {
    if (gen !== openGen) return;
    if (e instanceof NativeRequestError) {
      const tag = e.status ? `HTTP ${e.status} ${e.code}` : e.code;
      if (e.code === "CONNECTION_FAILED_TLS") {
        openError.value = `TLS 接続に失敗しました（証明書・TLS設定・ポートを確認してください） [${tag}]`;
      } else if (e.code === "CONNECTION_FAILED_CONNECT") {
        openError.value = `ホストへ TCP 接続できませんでした（DNS・ホスト名・ポート・ファイアウォールを確認してください） [${tag}]`;
      } else if (e.code === "CONNECTION_FAILED_NEGOTIATION") {
        openError.value = `ホストとのネゴシエーションに失敗しました（装置名の重複等を確認してください） [${tag}]`;
      } else {
        openError.value = `${e.message} [${tag}]`;
      }
    } else {
      openError.value = e instanceof Error ? e.message : String(e);
    }
  } finally {
    if (gen === openGen) connecting.value = "";
  }
}

/**
 * 監視コンソールのタブを開く（開いていればそこへ移動）。
 *
 * **システムごとに 1 枚**（`watchScope.ts`）。以前は紐づけずに 1 枚で全部を出していたが、
 * それだとタブにシステムカラーの帯が付かない（利用者の指摘）。帯は「このタブはどの
 * システムを相手にしているか」を表すものなので、他のアプリ系タブと同じく
 * `watch:queues@own:a` の形にして、中身もそのシステムぶんに絞る。
 */
function openWatchConsole(system: string): void {
  const tab = makePaneTabId("watch:queues", system);
  const existing = workspaceStore.groups().find((g) => g.tabs.includes(tab));
  if (existing) {
    workspaceStore.setActiveTab(existing.id, tab);
    workspaceStore.focus(existing.id);
  } else {
    workspaceStore.addSession(tab, system);
  }
  workspaceStore.showLauncher = false;
}
