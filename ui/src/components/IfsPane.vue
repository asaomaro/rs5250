<script setup lang="ts">
import { ref, computed, watch, onUnmounted } from "vue";
import HostCredentialBar from "./HostCredentialBar.vue";
import LoadingBar from "./LoadingBar.vue";
import { hostCredentialsStore } from "../stores/hostCredentials.js";
import { isHostApiCancelled } from "../native/host-api.js";
import { MSG_NATIVE_UNAVAILABLE } from "../composables/opMessages.js";
import PaneSplitter from "./PaneSplitter.vue";
import { usePaneSplit } from "../composables/usePaneSplit.js";
import { useDelayedLoading } from "../composables/useDelayedLoading.js";
import { useIfsTree } from "../composables/useIfsTree.js";
import {
  IFS_SORT_KEYS,
  entryTypeLabel,
  isIfsSortKey,
  sortEntries,
  type IfsSortDir,
  type IfsSortKey
} from "../composables/ifsSort.js";
import { usePreview } from "../composables/usePreview.js";
import {
  IfsRequestError,
  deleteFile,
  deletePlan,
  download,
  fetchLimits,
  formatBytes,
  makeDirectory,
  renamePath,
  uploadTree,
  writeFile,
  zipFolder,
  type IfsEntry,
  type IfsLimits,
  type IfsUploadEntry
} from "../ifsApi.js";
import { isFileDrag } from "../dnd.js";
import { systemsStore } from "../stores/systems.js";
// **`catalog` サブパス（表ゼロ）から直接取る。** バレル（`@ts5250/ebcdic`）に向けると
// 変換表 18,900 行が丸ごとバンドルに入る（`20260801-library-extraction-tn5250` で実測: 約 4 倍）。
import { TEXT_CCSIDS, ccsidLabel } from "@ts5250/ebcdic/catalog";

/**
 * IFS のファイルブラウザ。左に階層ツリー、中央に一覧、右にプレビュー。
 *
 * 見える範囲は IBM i の権限が決めるため、アプリ側で追加の制限は掛けない
 * （他のホスト API と同じ方針）。
 *
 * **サーバーの応答をそのまま解釈しない**——ページングの罠（空でも続きがある／
 * 辿れない場所がある）と、復号できないテキスト（エラーではない）は
 * composable が吸収済み。ここでは吸収後の状態だけを見る。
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
/**
 * 「フォルダ一覧｜ファイル一覧｜表示」の境界をドラッグで動かす（利用者の要望。
 * `20260924-vscode-extension` D18）。SQL／スプールの上下の境界と同じ`usePaneSplit`を
 * 左右向き（`axis: "x"`）で使う。表示は残りの幅を全部使う
 */
const treeSplit = usePaneSplit({ initial: 220, min: 120, max: 600, axis: "x" });
const listSplit = usePaneSplit({ initial: 380, min: 180, max: 1400, axis: "x" });
const props = defineProps<{ tabId: string; active?: boolean; system?: string; initialPath?: string }>();

const ROOT = "/";
const source = () => ({ system: props.system });

/**
 * **確認の文言に対象システムを入れる**（`20260802-tabs-own-system`）。
 *
 * 異なるシステムのタブを並べられるようになった以上、「どちらに対して実行するのか」が
 * 文言に無いと取り違える。色ではなく**名前を文字で**出すのが要点——
 * 確認ダイアログは OS が描くので、こちらの色は乗らない。
 */
function askOn(text: string): boolean {
  return window.confirm(`[${systemsStore.nameOf(props.system ?? "")}] ${text}`);
}

const tree = useIfsTree(source);
/**
 * サーバーの実効上限。**取れなくても機能は落とさない**——
 * 先回り判定（読む前に大きすぎると断る）が効かなくなるだけで、
 * サーバーの 413 が最後の砦として残る。付随機能の失敗で主機能を止めない。
 */
const limits = ref<IfsLimits | undefined>(undefined);
void fetchLimits().then(
  (l) => {
    limits.value = l;
  },
  () => {
    // 握る。エラー表示もしない（利用者に打つ手が無く、実害も無い）
  }
);
const preview = usePreview(source, () => limits.value);
const { visible: slowLoading, busy, run } = useDelayedLoading();
/** 通信中は操作を止める。zip は実機で分単位かかるので、連打・並行実行を許さない */
const disabled = computed(() => busy.value || uploading.value);

const currentPath = ref(ROOT);
const selected = ref<IfsEntry | undefined>(undefined);
const message = ref("");
const actionError = ref("");
let opController: AbortController | null = null;

function beginOp(): AbortController {
  opController?.abort();
  const controller = new AbortController();
  opController = controller;
  hostCredentialsStore.trackAbort(controller);
  return controller;
}

function endOp(controller: AbortController): void {
  hostCredentialsStore.untrackAbort(controller);
  if (opController === controller) opController = null;
}

const currentNode = computed(() => tree.nodeAt(currentPath.value));

/**
 * **並び順**（既定はサーバーが返した順＝従来どおり）。選びは**このブラウザの好み**なので `localStorage` に覚える
 * （壊れていても・使えなくても、既定で動く。サーバーや設定ファイルへは出さない）。
 * 並べ替えるのは読み込み済みの分だけ（`ifsSort.ts`）。続きを読むと並べ直される
 */
const SORT_STORAGE = "rs5250.ifs.sort";
const FILES_ONLY_STORAGE = "rs5250.ifs.filesOnly";
function loadSort(): { key: IfsSortKey; dir: IfsSortDir } {
  try {
    const v = JSON.parse(localStorage.getItem(SORT_STORAGE) ?? "null") as { key?: unknown; dir?: unknown } | null;
    if (v && isIfsSortKey(v.key)) return { key: v.key, dir: v.dir === "desc" ? "desc" : "asc" };
  } catch {
    /* 無い・壊れている・使えない（プライベートウィンドウ等）は既定へ */
  }
  return { key: "name", dir: "asc" };
}
function loadFilesOnly(): boolean {
  try {
    return localStorage.getItem(FILES_ONLY_STORAGE) === "1";
  } catch {
    return false;
  }
}
const sortKey = ref<IfsSortKey>(loadSort().key);
const sortDir = ref<IfsSortDir>(loadSort().dir);
const treeOpen = ref(true);
const filesOnly = ref(loadFilesOnly());
const nameFilter = ref("");
const editingPath = ref(false);
const pathDraft = ref(ROOT);
const copiedPath = ref(false);

watch([sortKey, sortDir], () => {
  try {
    localStorage.setItem(SORT_STORAGE, JSON.stringify({ key: sortKey.value, dir: sortDir.value }));
  } catch {
    /* 覚えられなくても動く */
  }
});
watch(filesOnly, (v) => {
  try {
    localStorage.setItem(FILES_ONLY_STORAGE, v ? "1" : "0");
  } catch {
    /* 覚えられなくても動く */
  }
});
function toggleSortDir(): void {
  sortDir.value = sortDir.value === "asc" ? "desc" : "asc";
}
function clickSortHeader(key: Exclude<IfsSortKey, "server">): void {
  if (sortKey.value === key) {
    toggleSortDir();
  } else {
    sortKey.value = key;
    sortDir.value = key === "size" || key === "modified" ? "desc" : "asc";
  }
}
function sortIndicator(key: Exclude<IfsSortKey, "server">): string {
  if (sortKey.value !== key) return "";
  return sortDir.value === "asc" ? "▲" : "▼";
}

function beginEditPath(): void {
  pathDraft.value = currentPath.value;
  editingPath.value = true;
}
function cancelEditPath(): void {
  editingPath.value = false;
}
async function commitEditPath(): Promise<void> {
  editingPath.value = false;
  const raw = pathDraft.value.trim();
  if (!raw) return;
  const normalized = raw === "/" ? "/" : `/${raw.replace(/^\/+|\/+$/g, "")}`;
  if (normalized !== currentPath.value) {
    await openPath(normalized);
  }
}
async function copyText(text: string): Promise<void> {
  try {
    await navigator.clipboard.writeText(text);
    copiedPath.value = true;
    window.setTimeout(() => {
      copiedPath.value = false;
    }, 1500);
  } catch {
    /* クリップボード権限が無い環境では黙って抜ける */
  }
}

const allSortedEntries = computed(() => sortEntries(currentNode.value.entries, sortKey.value, sortDir.value));
const entries = computed(() => {
  const q = nameFilter.value.trim().toLowerCase();
  return allSortedEntries.value.filter((e) => {
    if (filesOnly.value && e.isDirectory) return false;
    if (q && !e.name.toLowerCase().includes(q)) return false;
    return true;
  });
});
const dirCount = computed(() => currentNode.value.entries.filter((e) => e.isDirectory).length);
const fileCount = computed(() => currentNode.value.entries.length - dirCount.value);
/** 続きはあるが辿れない場所（`/QSYS.LIB` など） */
const blocked = computed(() => currentNode.value.blocked === true);
const hasMore = computed(() => currentNode.value.state === "partial" && !blocked.value);

/** パンくず。ルートからのパスを分解する */
const crumbs = computed(() => {
  const parts = currentPath.value.split("/").filter(Boolean);
  const out = [{ label: "/", path: "/" }];
  let at = "";
  for (const p of parts) {
    at += `/${p}`;
    out.push({ label: p, path: at });
  }
  return out;
});

/**
 * ツリーを描画用の一次元の並びに直す。
 *
 * `nodes` は `Map<path, node>` で持っているので、**展開されている経路だけ**を辿って
 * 深さ付きの配列にする。入れ子のコンポーネントにしないのは、
 * 開閉のたびに再帰的な再描画を起こさないため。
 */
interface TreeRow {
  path: string;
  name: string;
  depth: number;
  expanded: boolean;
  loading: boolean;
}

function walk(path: string, depth: number, out: TreeRow[]): void {
  const node = tree.nodes.value.get(path);
  // ツリーも一覧と同じ並びにする（片方だけ違うと、同じフォルダが別の場所に見える）
  for (const e of sortEntries(node?.entries ?? [], sortKey.value, sortDir.value)) {
    if (!e.isDirectory) continue;
    const child = path === "/" ? `/${e.name}` : `${path}/${e.name}`;
    const childOpen = tree.expanded.value.has(child);
    out.push({
      path: child,
      name: e.name,
      depth,
      expanded: childOpen,
      loading: tree.nodes.value.get(child)?.state === "loading"
    });
    if (childOpen) walk(child, depth + 1, out);
  }
}

const treeRows = computed(() => {
  const out: TreeRow[] = [{ path: "/", name: "/", depth: 0, expanded: true, loading: false }];
  walk("/", 1, out);
  return out;
});

/** ツリーの行を開く。フォルダを開くと同時に一覧もそこへ移す */
/**
 * ツリーの行から移動する。
 *
 * **通信は必ず `run()` を通す。** `tree.toggle` の中で本番の往復が起きるので、
 * ここを外すと待機表示も操作禁止も効かない（`/QSYS.LIB` は実測 20 秒）。
 */
async function openFromTree(row: TreeRow): Promise<void> {
  await run(async () => {
    // 未展開なら開く。既に開いているものを畳まない——畳むと「移動する手段」が無くなる
    if (!tree.expanded.value.has(row.path)) await tree.toggle(row.path);
    await openPath(row.path);
  });
}

/** キャレットだけを押したときは開閉のみ（移動しない）。一般的なツリーの作法に合わせる */
async function toggleFromTree(row: TreeRow): Promise<void> {
  await run(async () => {
    await tree.toggle(row.path);
  });
}

const joined = (name: string): string =>
  currentPath.value === "/" ? `/${name}` : `${currentPath.value}/${name}`;

/**
 * 表示用のファイル名。
 * 実機の `/home` に端末エスケープを含む名前が実在したので、**そのまま流さない**。
 * 制御文字を可視の記号に置き換え、極端に長い名前は省略する。
 */
function displayName(name: string): string {
  // eslint-disable-next-line no-control-regex
  const cleaned = name.replace(/[\u0000-\u001f\u007f]/g, "\u2423");
  return cleaned.length > 120 ? `${cleaned.slice(0, 117)}…` : cleaned;
}

function sizeText(entry: IfsEntry): string {
  return entry.isDirectory ? "" : formatBytes(entry.size);
}

function whenText(entry: IfsEntry): string {
  if (!entry.modifiedAt) return "";
  return new Date(entry.modifiedAt).toLocaleString();
}

/** 現在地までの経路をツリーで開く（要求は増えない。読み込み済みなら再取得しない） */
async function revealInTree(path: string): Promise<void> {
  const parts = path.split("/").filter(Boolean);
  let at = "";
  for (const p of parts.slice(0, -1)) {
    at += `/${p}`;
    if (!tree.expanded.value.has(at)) await tree.toggle(at);
  }
}

async function openPath(path: string): Promise<void> {
  // 移動したら前の操作の結果は関係ない。出しっぱなしにしない
  message.value = "";
  actionError.value = "";
  currentPath.value = path;
  selected.value = undefined;
  preview.clear();
  await run(async () => {
    await tree.load(path);
    await revealInTree(path);
  });
}

/**
 * **いまのフォルダを取り直す**（利用者の指示）。
 *
 * `openPath` と違い**居場所も選択も変えない**——見ているものを更新するだけ。
 * ツリーは `refresh`（読み込み済みを捨てて取り直す）を使う。`load` は
 * 読み込み済みなら何もしないので、これでは「取り直す」にならない。
 */
async function reload(): Promise<void> {
  message.value = "";
  actionError.value = "";
  await run(() => tree.refresh(currentPath.value));
}

/**
 * 1 つ上のフォルダ。ルートでは `undefined`（＝一覧に「上位へ」を出さない）。
 *
 * ホストの一覧に来る `..` は core が落としている（`ifs-connection.ts` の `.`/`..` 除外）ので、
 * **ここで UI の行として足す**。追加の往復は発生しない。
 */
const parentPath = computed(() => {
  if (currentPath.value === ROOT) return undefined;
  const at = currentPath.value.lastIndexOf("/");
  return at <= 0 ? ROOT : currentPath.value.slice(0, at);
});

async function activate(entry: IfsEntry): Promise<void> {
  if (entry.isDirectory) {
    await openPath(joined(entry.name));
    return;
  }
  message.value = "";
  actionError.value = "";
  selected.value = entry;
  await run(async () => {
    await preview.show(joined(entry.name), entry.size);
  });
  // 表示できたテキストを編集の初期値にする。復号できなかったものは編集させない
  editText.value = preview.state.value?.kind === "text" ? (preview.state.value.text ?? "") : "";
}

/**
 * テキストの編集。
 *
 * **復号できたテキストだけ編集・保存できる。** 復号できないファイル（`undecodable`）は
 * 編集の土台が無い——中身を文字列として持てないものを書き戻すと元ファイルを壊す。
 * 復号できても**書き戻せない文字コード**（Shift_JIS 系。core decisions D2）も同じ扱いにする。
 *
 * 保存は**読んだときの文字コード・行末・BOM のまま**書き戻す（UTF-8 に化けさせない）。
 */
const editText = ref("");
/** 採用中の文字コードが保存に使えるか。候補に無いものはサーバーの判断に委ねる */
/**
 * 中身を見せられる状態のプレビューだけを返す。
 *
 * **上限超過で読みに行かなかったとき（`tooLarge`）は本文の枠を出さない**——
 * `kind` は保ってあるので、素直に描くと空の編集欄や `src=""` の iframe が出る。
 * 「大きすぎて読んでいない」と「読んだが空だった」を見た目で区別できなくなる。
 */
const body = computed(() =>
  preview.state.value && !preview.state.value.tooLarge ? preview.state.value : undefined
);

const writable = computed(() => {
  const ccsid = preview.state.value?.ccsid;
  if (ccsid === undefined) return true;
  return TEXT_CCSIDS.find((c) => c.ccsid === ccsid)?.writable ?? true;
});
const editable = computed(
  () => preview.state.value?.kind === "text" && !preview.state.value.undecodable && writable.value
);

/** 採用した文字コードと、その根拠の表示 */
const encodingNote = computed(() => {
  const st = preview.state.value;
  if (!st || st.kind !== "text") return "";
  if (st.ccsid === undefined) {
    return st.tagCcsid !== undefined
      ? `復号できません（タグは ${ccsidLabel(st.tagCcsid)}）`
      : "復号できません";
  }
  const why =
    st.detectedBy === "manual" ? "手動" : st.detectedBy === "tag" ? "タグ" : "内容から判定";
  const tag =
    st.tagCcsid !== undefined && st.tagCcsid !== st.ccsid ? `／タグ ${st.tagCcsid}` : "";
  return `${ccsidLabel(st.ccsid)}（${why}${tag}）`;
});

/** 選択中の文字コード。手動で変えると読み直す */
const chosenCcsid = ref<number | undefined>(undefined);
watch(
  () => preview.state.value,
  (st) => {
    chosenCcsid.value = st?.ccsid;
  }
);

/**
 * 文字コードを選び直して読み直す。
 *
 * 引数に `<select>` 要素そのものを取るのは、**取り消したときに表示を戻す**ため——
 * `chosenCcsid` が変わらないと再描画が起きず、選択肢の見た目だけが動いたまま残る。
 */
async function changeCcsid(el: HTMLSelectElement): Promise<void> {
  const ccsid = Number(el.value);
  if (!Number.isFinite(ccsid) || ccsid <= 0) return;
  // **編集中なら確認する。** 読み直すと本文が入れ替わる＝編集が消える。
  // 同じペインの削除・上書きアップロードと同じ作法に揃える
  if (dirty.value && !window.confirm("編集中の内容は破棄されます。文字コードを変更しますか？")) {
    el.value = String(preview.state.value?.ccsid ?? "");
    return;
  }
  await withAction("読み直し", async () => {
    await run(async () => {
      await preview.reload(ccsid);
      editText.value = preview.state.value?.text ?? "";
    });
  });
}
/** 編集されていて、保存する意味があるか */
const dirty = computed(
  () => editable.value && editText.value !== (preview.state.value?.text ?? "")
);

async function saveText(): Promise<void> {
  const entry = selected.value;
  // `editable` を直接見る——復号できないものは書き戻さない（`dirty` は editable を含むが、
  // 保存経路そのものにも防御を置く。UI を経由しない呼び出しでも壊さないため）
  if (!entry || !editable.value || !dirty.value) return;
  await withAction("保存", async () => {
    await run(async () => {
      const controller = beginOp();
      try {
        const st = preview.state.value;
        const written = await (writeFile as (...args: unknown[]) => ReturnType<typeof writeFile>)(
          source(),
          joined(entry.name),
          editText.value,
          "utf8",
          {
            ...(st?.ccsid !== undefined ? { ccsid: st.ccsid } : {}),
            ...(st?.newline !== undefined ? { newline: st.newline } : {}),
            ...(st?.bom !== undefined ? { bom: st.bom } : {}),
            signal: controller.signal
          },
          controller.signal
        );
        if (controller.signal.aborted) return;
        // **置換が起きたことを黙らせない**——選んだ文字コードで表せない文字が SUB に落ちている
        message.value =
          written.substituted !== undefined && written.substituted > 0
            ? `${entry.name} を保存しました（${written.substituted} 文字はこの文字コードで表せないため置換しました）`
            : `${entry.name} を保存しました`;
        // 保存後は「これが現在の中身」にする。**手動で選んだ文字コードは保ったまま**読み直す
        // （自動判定に戻すと、利用者が直した選択が保存のたびに巻き戻る）
        if (st?.detectedBy === "manual" && st.ccsid !== undefined) {
          await preview.reload(st.ccsid);
        } else {
          await preview.show(joined(entry.name), editText.value.length);
        }
        editText.value = preview.state.value?.text ?? editText.value;
        await tree.refresh(currentPath.value);
      } finally {
        endOp(controller);
      }
    });
  });
}

/** blob をダウンロードとして落とす。表示用の URL とは寿命が違うのでここで解放する */
function saveBlob(blob: Blob, name: string): void {
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = name;
  a.click();
  // ダウンロードは click 直後で問題ない（表示し続けるわけではない）
  URL.revokeObjectURL(url);
}

async function withAction(what: string, run2: () => Promise<void>): Promise<void> {
  actionError.value = "";
  message.value = "";
  try {
    await run2();
  } catch (e) {
    if (isHostApiCancelled(e)) return;
    actionError.value =
      e instanceof IfsRequestError ? e.message : e instanceof Error ? e.message : String(e);
    if (!actionError.value) actionError.value = `${what}に失敗しました`;
  }
}

async function downloadSelected(): Promise<void> {
  const entry = selected.value;
  if (!entry) return;
  await withAction("ダウンロード", async () => {
    await run(async () => {
      const controller = beginOp();
      try {
        const blob = await download(source(), joined(entry.name), controller.signal);
        if (controller.signal.aborted) return;
        saveBlob(blob, entry.name);
      } finally {
        endOp(controller);
      }
    });
  });
}

async function downloadFolder(): Promise<void> {
  await withAction("一括ダウンロード", async () => {
    await run(async () => {
      const controller = beginOp();
      try {
        const blob = await (zipFolder as (...args: unknown[]) => ReturnType<typeof zipFolder>)(
          source(),
          currentPath.value,
          controller.signal
        );
        if (controller.signal.aborted) return;
        const name = currentPath.value.split("/").filter(Boolean).pop() ?? "ifs";
        saveBlob(blob, `${name}.zip`);
      } finally {
        endOp(controller);
      }
    });
  });
}

async function createFolder(): Promise<void> {
  const name = window.prompt("新しいフォルダの名前");
  if (!name) return;
  const trimmed = name.trim();
  if (!trimmed || trimmed.includes("/")) {
    actionError.value = "フォルダ名にパス区切り（/）は使えません。";
    return;
  }
  await withAction("フォルダの作成", async () => {
    const controller = beginOp();
    try {
      await (makeDirectory as (...args: unknown[]) => ReturnType<typeof makeDirectory>)(
        source(),
        joined(trimmed),
        controller.signal
      );
      if (controller.signal.aborted) return;
      message.value = `${trimmed} を作成しました`;
      await tree.refresh(currentPath.value);
    } finally {
      endOp(controller);
    }
  });
}

async function createFile(): Promise<void> {
  const name = window.prompt("新しいファイルの名前（例: memo.txt）");
  if (!name) return;
  const trimmed = name.trim();
  if (!trimmed || trimmed.includes("/")) {
    actionError.value = "ファイル名にパス区切り（/）は使えません。";
    return;
  }
  await withAction("ファイルの作成", async () => {
    await run(async () => {
      const controller = beginOp();
      try {
        await (writeFile as (...args: unknown[]) => ReturnType<typeof writeFile>)(
          source(),
          joined(trimmed),
          "",
          "utf8",
          { ccsid: 1208, signal: controller.signal },
          controller.signal
        );
        if (controller.signal.aborted) return;
        message.value = `${trimmed} を作成しました`;
        await tree.refresh(currentPath.value);
        const created = currentNode.value.entries.find((e) => e.name === trimmed && !e.isDirectory);
        if (created) {
          await activate(created);
        }
      } finally {
        endOp(controller);
      }
    });
  });
}

function onEditorKeydown(ev: KeyboardEvent): void {
  if ((ev.ctrlKey || ev.metaKey) && ev.key.toLowerCase() === "s") {
    ev.preventDefault();
    if (dirty.value && !disabled.value) {
      void saveText();
    }
  }
}

async function downloadEntry(entry: IfsEntry): Promise<void> {
  selected.value = entry;
  await downloadSelected();
}

async function renameEntry(entry: IfsEntry): Promise<void> {
  selected.value = entry;
  await renameSelected();
}

async function removeEntry(entry: IfsEntry): Promise<void> {
  selected.value = entry;
  await removeSelected();
}

async function downloadFolderPath(targetPath: string): Promise<void> {
  await withAction("一括ダウンロード", async () => {
    await run(async () => {
      const controller = beginOp();
      try {
        const blob = await (zipFolder as (...args: unknown[]) => ReturnType<typeof zipFolder>)(
          source(),
          targetPath,
          controller.signal
        );
        if (controller.signal.aborted) return;
        const name = targetPath.split("/").filter(Boolean).pop() ?? "ifs";
        saveBlob(blob, `${name}.zip`);
      } finally {
        endOp(controller);
      }
    });
  });
}

/**
 * フォルダを**開かずに選ぶ**（行の「…」から）。
 *
 * クリック＝開く、は日常の移動で使うので変えない。一方でフォルダの削除・改名には
 * 「選択されたフォルダ」が要る——そこだけを別の入口（行末の小さなボタン）で満たす。
 */
function selectEntry(entry: IfsEntry): void {
  message.value = "";
  actionError.value = "";
  selected.value = entry;
  // フォルダの中身はプレビューの対象ではない。前のファイルの表示を残さない
  preview.clear();
}

/**
 * 削除。**フォルダも消せる**（種別の判定はサーバー側。research F4）。
 *
 * フォルダは**消える件数を先に数えてから**確認する——「中身ごと」を押す前に規模が分からないと、
 * 取り返しのつかない操作を目をつぶって押すことになる。上限超過・辿り切れない場合は
 * サーバーが 1 件も消さないので、ここでは案内だけ出す。
 */
async function removeSelected(): Promise<void> {
  const entry = selected.value;
  if (!entry) return;
  const path = joined(entry.name);

  if (!entry.isDirectory) {
    if (!askOn(`${entry.name} を削除します。よろしいですか？`)) return;
    await withAction("削除", async () => {
      const controller = beginOp();
      try {
        await (deleteFile as (...args: unknown[]) => ReturnType<typeof deleteFile>)(
          source(),
          path,
          { signal: controller.signal },
          controller.signal
        );
        if (controller.signal.aborted) return;
        await afterDelete(entry.name);
      } finally {
        endOp(controller);
      }
    });
    return;
  }

  // フォルダ: まず数える（この呼び出しでは何も消えない）
  let plan;
  const planController = beginOp();
  try {
    plan = await run(async () =>
      await (deletePlan as (...args: unknown[]) => ReturnType<typeof deletePlan>)(
        source(),
        path,
        planController.signal
      )
    );
  } catch (e) {
    if (isHostApiCancelled(e)) return;
    actionError.value = e instanceof IfsRequestError ? e.message : `削除に失敗しました: ${String(e)}`;
    return;
  } finally {
    endOp(planController);
  }
  if (planController.signal.aborted) return;
  if (plan.blocked !== undefined) {
    actionError.value =
      plan.blocked === "too-many"
        ? `${entry.name} の中身が多すぎます（${plan.entries ?? "?"} 件以上 / 上限 ${plan.max ?? "?"} 件）。中を分けて削除してください。`
        : `${entry.name} のフォルダ数が多すぎます（上限 ${plan.max ?? "?"}）。中を分けて削除してください。`;
    return;
  }
  const inside = (plan.files ?? 0) + Math.max((plan.directories ?? 1) - 1, 0);
  const ask =
    inside === 0
      ? `${entry.name}（空のフォルダ）を削除します。よろしいですか？`
      : `${entry.name} を中身ごと削除します。ファイル ${plan.files ?? 0} 件・フォルダ ${Math.max((plan.directories ?? 1) - 1, 0)} 件が消えます。よろしいですか？`;
  if (!askOn(ask)) return;
  await withAction("削除", async () => {
    const controller = beginOp();
    try {
      const done = await (deleteFile as (...args: unknown[]) => ReturnType<typeof deleteFile>)(
        source(),
        path,
        { directory: true, recursive: inside > 0, signal: controller.signal },
        controller.signal
      );
      if (controller.signal.aborted) return;
      await afterDelete(entry.name, done);
    } finally {
      endOp(controller);
    }
  });
}

/** 消した後の後始末。選択・プレビュー・一覧・ツリーが消えたものを指したままにしない */
async function afterDelete(
  name: string,
  done?: { files: number; directories: number }
): Promise<void> {
  message.value =
    done && done.files + done.directories > 1
      ? `${name} を削除しました（ファイル ${done.files} 件・フォルダ ${done.directories} 件）`
      : `${name} を削除しました`;
  selected.value = undefined;
  preview.clear();
  await tree.refresh(currentPath.value);
}

/**
 * 改名。**同じフォルダ内の名前だけ**を変える（移動は対象外）。
 * `/` を含む入力はサーバーも 400 で断るが、往復させる前にここで弾く。
 */
async function renameSelected(): Promise<void> {
  const entry = selected.value;
  if (!entry) return;
  const input = window.prompt(`${entry.name} の新しい名前`, entry.name);
  if (input === null) return;
  const newName = input.trim();
  if (newName === "" || newName === entry.name) return;
  if (newName.includes("/")) {
    actionError.value = "名前にパス区切り（/）は使えません。";
    return;
  }
  await withAction("名前の変更", async () => {
    const controller = beginOp();
    try {
      await (renamePath as (...args: unknown[]) => ReturnType<typeof renamePath>)(
        source(),
        joined(entry.name),
        newName,
        controller.signal
      );
      if (controller.signal.aborted) return;
      message.value = `${entry.name} を ${newName} に変更しました`;
      // 表示中のものが指す先を新しい名前に付け替える（古い名前を選んだままにしない）
      selected.value = undefined;
      preview.clear();
      await tree.refresh(currentPath.value);
    } finally {
      endOp(controller);
    }
  });
}

const uploading = ref(false);
const fileInput = ref<HTMLInputElement | undefined>(undefined);
const folderInput = ref<HTMLInputElement | undefined>(undefined);

/**
 * `<input>` から拾ったら値を戻す。戻さないと同じファイルを続けて選んでも change が来ない。
 *
 * **先に配列へ写す。** `input.value = ""` は `FileList` をその場で空にするので、
 * 参照だけ持っていると空を渡すことになる（実際にこれで一度壊した）。
 */
function onPick(input: HTMLInputElement): void {
  const files = Array.from(input.files ?? []);
  input.value = "";
  void uploadFiles(files);
}

/**
 * フォルダを選んだとき。**ファイル用の `<input>` と共用できない**——
 * `webkitdirectory` を付けた入力はフォルダしか選べなくなるので、入口を 2 つ持つ。
 *
 * ブラウザは選んだフォルダ配下のファイルを平坦に渡し、階層は `webkitRelativePath`
 * （`TOPDIR/sub/a.txt`）で表す。**空のフォルダは 1 件も来ない**ので、この経路では作られない
 * （ドラッグ＆ドロップは `webkitGetAsEntry` で辿るため空でも作れる）。
 */
function onPickFolder(input: HTMLInputElement): void {
  const files = Array.from(input.files ?? []);
  input.value = "";
  void uploadPicked(
    files.map((file) => ({ path: file.webkitRelativePath || file.name, file })),
    []
  );
}

/**
 * バイト列を base64 に。
 *
 * `String.fromCharCode(...buf)` は spread がスタックを溢れさせるので 1 バイトずつ連結する。
 * ただしこの実装は**大きなファイルで時間とメモリを食う**（20MB なら 20MB の文字列 +
 * 約 27MB の base64 + JSON 本文が同時に載る）。サーバー側の読み書き上限に守られているが、
 * クライアント側にサイズ上限を設ける余地は残っている（decisions D11・backlog）。
 */
function toBase64(buf: Uint8Array): string {
  let binary = "";
  for (const b of buf) binary += String.fromCharCode(b);
  return btoa(binary);
}

/**
 * 一覧を最後まで読めているか。
 *
 * `entries` は**読み込み済みのページ**しか持たない。1000 件を超えるフォルダでは
 * 未取得ページに同名があっても気づけないので、上書き確認の判断に使えない。
 */
const listingComplete = computed(() => currentNode.value.state === "loaded");

/** 既に同名があるか。一覧が読み切れていないときは呼ばないこと（判断できない） */
function existsHere(name: string): boolean {
  return currentNode.value.entries.some((e) => e.name === name);
}

/** 置くもの 1 件。`path` は置き先からの相対（フォルダなら `TOP/sub/a.txt`） */
interface PickedFile {
  path: string;
  file: File;
}

/**
 * ファイルだけを現在地へ置く（従来の入口）。テストからも直接叩かれる。
 *
 * フォルダの階層は付かないので、相対パス＝ファイル名になる。
 */
async function uploadFiles(files: readonly File[] | FileList | null): Promise<void> {
  if (!files) return;
  await uploadPicked(
    Array.from(files).map((file) => ({ path: file.name, file })),
    []
  );
}

/**
 * まとめて置く。**ファイルもフォルダもここに集約する。**
 *
 * サーバーへは 1 要求で渡す（`uploadTree`）——IFS は要求ごとに接続・認証するので、
 * ファイルごとに投げると実機で 1 件 4.5 秒かかり、フォルダの投入が終わらない。
 *
 * @param picked 置くファイル（相対パス付き）
 * @param dirs 空でも作りたいフォルダの相対パス（ドロップで辿ったときだけ埋まる）
 */
async function uploadPicked(picked: readonly PickedFile[], dirs: readonly string[]): Promise<void> {
  if (picked.length === 0 && dirs.length === 0) return;
  if (uploading.value) return; // 二重起動を入口で止める（ドロップの連打）
  // **開始時のコンテキストを固定する。** 送信中にシステムを切り替えられても、
  // 結果を今の画面へ反映しないため。watch は「見えているものを捨てる」だけで操作は止めない
  const src = source();
  const dir = currentPath.value;
  uploading.value = true;
  actionError.value = "";
  message.value = "";
  try {
    // フォルダを含むか。含むなら**まとめて 1 回だけ確認する**——
    // 木の中の同名ファイルを 1 つずつ聞くと、深い木で確認が止まらなくなる
    const tree1 = dirs.length > 0 || picked.some((p) => p.path.includes("/"));
    let files = [...picked];
    if (tree1) {
      const tops = new Set(
        [...picked.map((p) => p.path), ...dirs].map((p) => p.split("/")[0] ?? p)
      );
      const ok = window.confirm(
        `${[...tops].join("・")} を ${files.length} ファイル置きます。同じ名前のファイルは上書きされます。よろしいですか？`
      );
      if (!ok) return;
    } else if (!listingComplete.value) {
      // 一覧が読み切れていないときは、ファイルごとではなく **1 回だけ**まとめて聞く
      const ok = window.confirm(
        `このフォルダは一覧を最後まで読めていません。既存の同名ファイルを上書きする可能性があります。${files.length} 件を置きますか？`
      );
      if (!ok) return;
    } else {
      // 一覧が読めているときだけ、個別に上書き確認する
      files = files.filter(
        (p) => !existsHere(p.path) || window.confirm(`${p.path} は既にあります。上書きしますか？`)
      );
      if (files.length === 0) return;
    }

    // フォルダは**中間も含めて**作る。`a/b/c.txt` は a と a/b が要る
    const needDirs = new Set<string>(dirs);
    for (const p of files) {
      const parts = p.path.split("/");
      for (let i = 1; i < parts.length; i++) needDirs.add(parts.slice(0, i).join("/"));
    }

    const entries: IfsUploadEntry[] = [...needDirs].map((path) => ({ kind: "directory", path }));
    for (const p of files) {
      const buf = new Uint8Array(await p.file.arrayBuffer());
      entries.push({ kind: "file", path: p.path, content: toBase64(buf) });
    }

    const controller = beginOp();
    let result;
    try {
      result = await (uploadTree as (...args: unknown[]) => ReturnType<typeof uploadTree>)(
        src,
        dir,
        entries,
        controller.signal
      );
    } finally {
      endOp(controller);
    }
    if (controller.signal.aborted) return;
    // 切り替えられていたら、その旨を伝えて今の画面は触らない
    if (source().system !== src.system) {
      actionError.value = "システムを切り替えたため、アップロードの結果は反映していません";
      return;
    }
    if (result.files > 0 || result.directories > 0) {
      message.value =
        result.directories > 0
          ? `${result.files} 件置きました（フォルダ ${result.directories} 件）`
          : `${result.files} 件置きました: ${files.map((p) => p.path).join(", ")}`;
    }
    // **1 件の失敗を全体の成功で消さない。** どれが落ちたかまで伝える
    if (result.failed.length > 0) {
      actionError.value = `${result.failed.length} 件失敗: ${result.failed
        .map((f) => `${f.path}（${f.error}）`)
        .join(" / ")}`;
    }
    await tree.refresh(dir);
  } catch (e) {
    if (isHostApiCancelled(e)) return;
    actionError.value =
      e instanceof IfsRequestError ? e.message : `アップロードに失敗しました: ${String(e)}`;
  } finally {
    uploading.value = false;
  }
}

/**
 * ドロップされた項目を辿って、ファイルと（空も含む）フォルダを集める。
 *
 * **`readEntries` は一度に最大 100 件しか返さない**（仕様）。空が返るまで繰り返さないと、
 * 100 件を超えるフォルダが静かに途中までしか上がらない。
 */
async function walkEntry(
  entry: FileSystemEntry,
  prefix: string,
  out: { files: PickedFile[]; dirs: string[] }
): Promise<void> {
  const path = `${prefix}${entry.name}`;
  if (entry.isFile) {
    const file = await new Promise<File>((resolve, reject) => {
      (entry as FileSystemFileEntry).file(resolve, reject);
    }).catch(() => undefined);
    if (file) out.files.push({ path, file });
    return;
  }
  if (!entry.isDirectory) return;
  out.dirs.push(path);
  const reader = (entry as FileSystemDirectoryEntry).createReader();
  for (;;) {
    const batch = await new Promise<FileSystemEntry[]>((resolve, reject) => {
      reader.readEntries(resolve, reject);
    }).catch(() => [] as FileSystemEntry[]);
    if (batch.length === 0) break;
    for (const child of batch) await walkEntry(child, `${path}/`, out);
  }
}

const dragging = ref(false);
function onDragOver(ev: DragEvent): void {
  if (!isFileDrag(ev)) return;
  ev.preventDefault();
  dragging.value = true;
}
function onDrop(ev: DragEvent): void {
  if (!isFileDrag(ev)) return;
  ev.preventDefault();
  dragging.value = false;
  if (disabled.value) return; // 通信中は受け付けない（uploadPicked 側でも二重起動は止まる）
  // **`items` は同期で読み切る。** await を挟むと DataTransfer が無効化され、
  // `webkitGetAsEntry()` が null を返す（フォルダのドロップが静かにファイル 0 件になる）
  const roots = Array.from(ev.dataTransfer?.items ?? [])
    .filter((i) => i.kind === "file")
    .map((i) => i.webkitGetAsEntry())
    .filter((e): e is FileSystemEntry => e !== null);
  const plain = Array.from(ev.dataTransfer?.files ?? []);
  if (roots.length === 0) {
    // `webkitGetAsEntry` が無い環境。**フォルダかどうか見分けられない**ので、
    // 従来どおり size 0 / 種別なしを「フォルダ」として断る（空ファイルも巻き込むが、
    // 中身の無い木を黙って作るよりまし）
    const files = plain.filter((f) => !(f.size === 0 && f.type === ""));
    if (files.length < plain.length) {
      actionError.value = "この環境ではフォルダをドロップできません。「フォルダ」から選んでください";
    }
    void uploadFiles(files);
    return;
  }
  void (async () => {
    const out: { files: PickedFile[]; dirs: string[] } = { files: [], dirs: [] };
    for (const root of roots) await walkEntry(root, "", out);
    await uploadPicked(out.files, out.dirs);
  })();
}

/**
 * システムを切り替えたら、いま見えているものを捨てる。
 *
 * 捨てないと、ヘッダーは新しいシステムを指しているのに並んでいるのは前のシステムの一覧、
 * という状態になる。**次の削除や上書きが別システムのファイルに飛ぶ**（HostListPane と同じ理由だが、
 * こちらは対象がファイルなので取り返しがつかない）。
 * 自動で取り直さないのは、切り替えただけで意図しない問い合わせを飛ばさないため。
 */
/**
 * **このタブのシステムは生涯変わらない**（`20260802-tabs-own-system`）。
 * 以前はアプリ全体の選択値を見ていたため「切り替わったら中身を捨てる」監視が要ったが、
 * いまは切り替わりようがない——捨てるのではなく、**そもそも変わらない**。
 */

/**
 * テストから直接叩くための口。
 *
 * `<input>` 経由だと、jsdom が `input.value = ""` で `FileList` が空になる挙動を再現せず、
 * **符号化の検証ができない**（実際、その退行を単体テストで捕まえられなかった）。
 */
defineExpose({ uploadFiles, uploadPicked });

function cancelIfs(): void {
  tree.cancel();
  preview.cancel();
  opController?.abort();
  opController = null;
}

onUnmounted(() => {
  cancelIfs();
});

void (async () => {
  if (!hostCredentialsStore.isReady(props.system)) return;
  await openPath(props.initialPath?.replace(/\/+$/, "") || ROOT);
  if (!tree.expanded.value.has(ROOT)) await tree.toggle(ROOT);
})();
</script>

<template>
  <div class="ifs admin" @dragover="onDragOver" @dragleave="dragging = false" @drop="onDrop">
    <HostCredentialBar :system="props.system" :busy="busy || preview.loading.value || uploading" @cancel="cancelIfs" />

    <!-- 上段: ナビゲーション（ツリー開閉・上位・アドレスバー・更新）＋操作ボタン -->
    <header class="ifs-header">
      <div class="ifs-nav-row">
        <button
          class="icon-btn"
          :title="treeOpen ? 'フォルダツリーを隠す' : 'フォルダツリーを表示'"
          :aria-pressed="treeOpen"
          @click="treeOpen = !treeOpen"
        >
          {{ treeOpen ? "«" : "»" }}
        </button>
        <h2 class="ifs-title">IFS</h2>
        <button
          class="icon-btn"
          :disabled="disabled || parentPath === undefined"
          title="1 つ上のフォルダへ"
          @click="parentPath !== undefined && openPath(parentPath)"
        >
          ↑
        </button>

        <div class="path-box" @dblclick="beginEditPath">
          <form v-if="editingPath" class="path-form" @submit.prevent="commitEditPath">
            <input
              v-model="pathDraft"
              type="text"
              class="path-input"
              aria-label="IFS パスを直接入力"
              autofocus
              @keydown.esc.prevent="cancelEditPath"
              @blur="cancelEditPath"
            />
          </form>
          <template v-else>
            <nav class="crumbs" aria-label="現在位置">
              <template v-for="(c, idx) in crumbs" :key="c.path">
                <span v-if="idx > 1" class="crumb-sep">/</span>
                <button
                  class="crumb"
                  :class="{ current: idx === crumbs.length - 1 }"
                  :disabled="disabled"
                  @click="openPath(c.path)"
                >
                  {{ c.label }}
                </button>
              </template>
            </nav>
            <button class="path-tool" title="パスを直接入力して移動" :disabled="disabled" @click="beginEditPath">
              ✎
            </button>
            <button class="path-tool" title="現在のパスをコピー" @click="copyText(currentPath)">
              {{ copiedPath ? "✓" : "⧉" }}
            </button>
          </template>
        </div>

        <button :disabled="disabled" title="いまのフォルダを取り直す" @click="reload">再読み込み</button>
      </div>

      <div class="ifs-action-row">
        <input
          v-model="nameFilter"
          type="search"
          class="filter-input"
          placeholder="名前で絞り込み…"
          aria-label="名前で絞り込み"
        />
        <label class="toggle-chip" title="左のツリーでフォルダを操作するとき、一覧をファイルだけに絞れます">
          <input v-model="filesOnly" type="checkbox" />
          <span>ファイルのみ</span>
        </label>

        <span class="action-spacer"></span>

        <button :disabled="disabled" @click="createFile">新規ファイル</button>
        <button :disabled="disabled" @click="createFolder">新規フォルダ</button>
        <!-- label ではなく button から input を叩く。hidden な input はキーボードで到達できない -->
        <button class="btn-primary" :disabled="disabled || uploading" @click="fileInput?.click()">アップロード</button>
        <input
          ref="fileInput"
          type="file"
          multiple
          class="hidden-input"
          @change="onPick(($event.target as HTMLInputElement))"
        />
        <button :disabled="disabled || uploading" @click="folderInput?.click()">フォルダ送信</button>
        <input
          ref="folderInput"
          type="file"
          webkitdirectory
          multiple
          class="hidden-input"
          aria-label="フォルダを選ぶ"
          @change="onPickFolder(($event.target as HTMLInputElement))"
        />
        <button :disabled="disabled" title="このフォルダを ZIP でダウンロード" @click="downloadFolder">ZIP 保存</button>
      </div>
    </header>

    <LoadingBar v-if="slowLoading || uploading" label="IFS と通信しています" />
    <div v-if="actionError || message || currentNode.state === 'error'" class="ifs-banners">
      <p v-if="actionError" class="app-banner error">{{ actionError }}</p>
      <p v-if="message" class="app-banner ok">{{ message }}</p>
      <p v-if="currentNode.state === 'error'" class="app-banner error">{{ currentNode.error }}</p>
    </div>

    <div class="body" :class="{ dragging }">
      <!-- 左: フォルダ階層ナビゲーション専用ツリー -->
      <template v-if="treeOpen">
        <aside class="tree-pane" :style="{ width: `${treeSplit.size.value}px` }">
          <div class="pane-subhead">
            <span>フォルダ</span>
            <button class="btn-ghost mini" :disabled="disabled" title="ルート (/) へ移動" @click="openPath(ROOT)">/</button>
          </div>
          <nav class="tree" aria-label="フォルダ">
            <div
              v-for="r in treeRows"
              :key="r.path"
              class="tree-row"
              :data-path="r.path"
              :class="{ sel: r.path === currentPath }"
              :style="{ paddingLeft: `${6 + r.depth * 14}px` }"
            >
              <button
                class="caret"
                :disabled="disabled || r.path === '/'"
                :aria-expanded="r.path === '/' ? undefined : r.expanded"
                :aria-label="`${r.name} を開閉`"
                @click="toggleFromTree(r)"
              >
                {{ r.loading ? "…" : r.expanded ? "▾" : "▸" }}
              </button>
              <button class="tree-name" :disabled="disabled" @click="openFromTree(r)">
                <span class="tree-icon">{{ r.expanded ? "📂" : "📁" }}</span>
                <span class="tree-label">{{ displayName(r.name) }}</span>
              </button>
            </div>
          </nav>
        </aside>
        <PaneSplitter vertical :split="treeSplit" label="フォルダ一覧の幅" />
      </template>

      <!-- 中央: ソート可能な詳細ファイル一覧 -->
      <div class="list-pane" :style="{ width: `${listSplit.size.value}px` }">
        <div class="entries-head" role="row">
          <button
            class="col-head col-name"
            :class="{ active: sortKey === 'name' }"
            @click="clickSortHeader('name')"
          >
            名前 <span class="sort-mark">{{ sortIndicator("name") }}</span>
          </button>
          <button
            class="col-head col-type"
            :class="{ active: sortKey === 'type' }"
            @click="clickSortHeader('type')"
          >
            種別 <span class="sort-mark">{{ sortIndicator("type") }}</span>
          </button>
          <button
            class="col-head col-size"
            :class="{ active: sortKey === 'size' }"
            @click="clickSortHeader('size')"
          >
            サイズ <span class="sort-mark">{{ sortIndicator("size") }}</span>
          </button>
          <button
            class="col-head col-when"
            :class="{ active: sortKey === 'modified' }"
            @click="clickSortHeader('modified')"
          >
            更新日時 <span class="sort-mark">{{ sortIndicator("modified") }}</span>
          </button>
          <span class="col-head col-ops">操作</span>
        </div>

        <ul class="entries" role="list">
          <li
            v-if="parentPath !== undefined && !filesOnly"
            class="up"
            role="listitem"
            tabindex="0"
            @click="openPath(parentPath)"
            @keydown.enter.prevent="openPath(parentPath)"
            @keydown.space.prevent="openPath(parentPath)"
          >
            <span class="cell-name">
              <span class="icon">↩</span>
              <span class="name">.. 上位フォルダへ</span>
            </span>
            <span class="cell-type"></span>
            <span class="cell-size"></span>
            <span class="cell-when"></span>
            <span class="cell-ops"></span>
          </li>
          <li
            v-for="e in entries"
            :key="e.name"
            role="listitem"
            tabindex="0"
            :aria-current="selected?.name === e.name ? 'true' : undefined"
            :class="{ dir: e.isDirectory, sel: selected?.name === e.name }"
            @click="e.isDirectory ? selectEntry(e) : activate(e)"
            @dblclick="e.isDirectory && openPath(joined(e.name))"
            @keydown.enter.prevent="activate(e)"
            @keydown.space.prevent="e.isDirectory ? selectEntry(e) : activate(e)"
          >
            <span class="cell-name" :title="e.name">
              <span class="icon">{{ e.isDirectory ? "📁" : e.isSymlink ? "🔗" : "📄" }}</span>
              <span class="name">{{ displayName(e.name) }}</span>
            </span>
            <span class="cell-type">
              <span class="type-pill" :class="{ dir: e.isDirectory }">{{ entryTypeLabel(e) }}</span>
            </span>
            <span class="cell-size">{{ sizeText(e) }}</span>
            <span class="cell-when">{{ whenText(e) }}</span>
            <span class="cell-ops" @click.stop>
              <button
                v-if="e.isDirectory"
                class="row-btn"
                :disabled="disabled"
                title="このフォルダを開く"
                @click="openPath(joined(e.name))"
              >
                開く
              </button>
              <button
                v-else
                class="row-btn"
                :disabled="disabled"
                title="ダウンロード"
                @click="downloadEntry(e)"
              >
                DL
              </button>
              <button
                class="row-btn"
                :disabled="disabled"
                title="名前の変更"
                @click="renameEntry(e)"
              >
                改名
              </button>
              <button
                class="row-btn danger"
                :disabled="disabled"
                title="削除"
                @click="removeEntry(e)"
              >
                削除
              </button>
            </span>
          </li>
          <li v-if="entries.length === 0 && currentNode.state === 'loaded'" class="empty">
            {{ nameFilter.trim() ? `「${nameFilter.trim()}」に一致する項目はありません` : filesOnly && dirCount > 0 ? `ファイルはありません（フォルダ ${dirCount} 件は左のツリーに表示）` : "（空のフォルダ）" }}
          </li>
        </ul>

        <div class="list-footer">
          <span class="count-text">
            表示 {{ entries.length }} 件
            <span v-if="currentNode.entries.length > 0" class="muted-sub">
              （フォルダ {{ dirCount }}・ファイル {{ fileCount }}）
            </span>
          </span>
          <span class="footer-spacer"></span>
          <button v-if="hasMore" class="mini" :disabled="disabled" @click="tree.loadMore(currentPath)">
            続きを読み込む
          </button>
          <span v-else-if="blocked" class="muted-sub">
            先頭 {{ currentNode.entries.length }} 件まで
          </span>
          <label class="sort-fallback" title="並び順（列見出しのクリックでも変更できます）">
            <select v-model="sortKey" aria-label="並び順">
              <option v-for="k in IFS_SORT_KEYS" :key="k.key" :value="k.key">{{ k.label }}</option>
            </select>
          </label>
        </div>
      </div>

      <PaneSplitter vertical :split="listSplit" label="ファイル一覧の幅" />

      <!-- 右: インスペクタ／プレビュー／テキスト編集 -->
      <section class="preview">
        <template v-if="selected">
          <div class="preview-head">
            <div class="preview-title-row">
              <span class="preview-icon">{{ selected.isDirectory ? "📁" : selected.isSymlink ? "🔗" : "📄" }}</span>
              <div class="preview-titles">
                <strong class="preview-name">{{ displayName(selected.name) }}</strong>
                <span class="preview-path">{{ displayName(joined(selected.name)) }}</span>
              </div>
              <button class="btn-ghost mini" title="フルパスをコピー" @click="copyText(joined(selected.name))">
                {{ copiedPath ? "コピー済" : "パスコピー" }}
              </button>
            </div>

            <div class="preview-meta-row">
              <span class="app-badge">{{ entryTypeLabel(selected) }}</span>
              <span v-if="!selected.isDirectory" class="app-badge">{{ formatBytes(selected.size) }}</span>
              <span v-if="selected.modifiedAt" class="muted-sub">{{ whenText(selected) }}</span>
              <span v-if="body?.kind === 'text' && dirty" class="app-badge warn">未保存</span>
            </div>

            <div class="preview-actions">
              <button
                v-if="dirty"
                class="btn-primary"
                :disabled="disabled"
                title="保存 (Ctrl+S)"
                @click="saveText"
              >
                保存
              </button>
              <button
                v-if="selected.isDirectory"
                class="btn-primary"
                :disabled="disabled"
                @click="openPath(joined(selected.name))"
              >
                このフォルダを開く
              </button>
              <button
                v-if="selected.isDirectory"
                :disabled="disabled"
                @click="downloadFolderPath(joined(selected.name))"
              >
                ZIP 保存
              </button>
              <button v-else :disabled="disabled" @click="downloadSelected">
                ダウンロード
              </button>
              <button :disabled="disabled" @click="renameSelected">名前の変更</button>
              <button class="danger" :disabled="disabled" @click="removeSelected">削除</button>
            </div>
          </div>

          <div class="preview-body">
            <template v-if="preview.state.value">
              <p v-if="preview.state.value.tooLarge" class="app-banner warn">
                大きすぎるため表示していません（{{ formatBytes(preview.state.value.bytes) }} / 上限
                {{ formatBytes(preview.state.value.maxBytes ?? 0) }}）。ダウンロードして開いてください。
              </p>

              <div v-if="body?.kind === 'text'" class="encoding-bar">
                <span class="tv">{{ encodingNote }}</span>
                <select
                  :value="chosenCcsid ?? ''"
                  :disabled="disabled"
                  aria-label="文字コード"
                  @change="changeCcsid($event.target as HTMLSelectElement)"
                >
                  <option value="" disabled>文字コードを選ぶ</option>
                  <option v-for="c in TEXT_CCSIDS" :key="c.ccsid" :value="c.ccsid">
                    {{ c.label }}{{ c.writable ? "" : "（読み取りのみ）" }}
                  </option>
                </select>
              </div>

              <p v-if="preview.error.value" class="app-banner error">{{ preview.error.value }}</p>

              <p v-if="body?.undecodable" class="app-banner warn">
                この文字コードでは読めませんでした。上の一覧から選び直すか、ダウンロードして開いてください。
              </p>
              <p v-else-if="body && !writable" class="app-banner">
                この文字コードは読み取り専用です（保存はできません）。
              </p>
              <p v-if="body?.binaryContent" class="app-banner warn">
                テキストとして開きましたが、中身にバイナリが含まれています。ダウンロードして開いてください。
              </p>

              <textarea
                v-if="body?.kind === 'text' && !body.undecodable"
                v-model="editText"
                class="editor"
                spellcheck="false"
                :readonly="!writable"
                :aria-label="`${selected?.name ?? 'ファイル'} の内容`"
                @keydown="onEditorKeydown"
              />
              <iframe v-if="body?.kind === 'pdf'" :src="body.url" title="PDF プレビュー" />
              <img v-else-if="body?.kind === 'image'" :src="body.url" alt="画像プレビュー" />
              <div v-else-if="body?.kind === 'binary'" class="preview-empty">
                <p>この形式はプレビューできません。</p>
                <p class="muted-sub">上の「ダウンロード」から保存して開いてください。</p>
              </div>
            </template>
            <p v-else-if="preview.error.value" class="app-banner error">{{ preview.error.value }}</p>
            <div v-else-if="selected.isDirectory" class="preview-empty">
              <p>フォルダを選択中です。</p>
              <p class="muted-sub">ダブルクリックまたは「このフォルダを開く」で中へ移動できます。</p>
            </div>
          </div>
        </template>

        <div v-else class="preview-empty">
          <p class="preview-empty-title">ファイルまたはフォルダを選択</p>
          <p class="muted-sub">
            左のツリーでフォルダを移動し、中央の一覧からファイルを選ぶと内容の表示・編集ができます。<br />
            ファイルやフォルダをここにドラッグ＆ドロップしてアップロードすることもできます。
          </p>
        </div>
      </section>
    </div>
  </div>
</template>

<style scoped>
.ifs {
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
  background: var(--paper);
  color: var(--ink);
  overflow: hidden;
}

.ifs-header {
  display: flex;
  flex-direction: column;
  gap: 6px;
  padding: 8px 12px;
  background: var(--card);
  border-bottom: 1px solid var(--line);
  flex: none;
}

.ifs-nav-row,
.ifs-action-row {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
}

.ifs-title {
  margin: 0;
  font-size: 13px;
  font-family: var(--mono);
  font-weight: 700;
  letter-spacing: 0.02em;
}

.icon-btn {
  padding: 3px 8px;
  min-width: 28px;
  font-family: var(--mono);
  line-height: 1.3;
}

.path-box {
  flex: 1 1 240px;
  min-width: 160px;
  display: flex;
  align-items: center;
  gap: 4px;
  padding: 2px 6px;
  border: 1px solid var(--line);
  border-radius: var(--radius-sm);
  background: var(--paper);
  min-height: 28px;
  box-sizing: border-box;
}
.path-form {
  flex: 1;
  display: flex;
}
.path-input {
  width: 100%;
  border: none !important;
  background: transparent !important;
  padding: 1px 4px !important;
  font-family: var(--mono) !important;
  font-size: 12px !important;
  outline: none;
}

.crumbs {
  display: flex;
  align-items: center;
  gap: 2px;
  flex: 1;
  overflow-x: auto;
  scrollbar-width: none;
}
.crumb-sep {
  color: var(--muted);
  font-size: 11px;
  user-select: none;
}
.crumb {
  border: none;
  background: transparent;
  color: var(--muted);
  cursor: pointer;
  padding: 2px 5px;
  border-radius: 4px;
  font-family: var(--mono);
  font-size: 12px;
  white-space: nowrap;
}
.crumb:hover:not(:disabled) {
  background: var(--surface-hover);
  color: var(--accent);
}
.crumb.current {
  color: var(--ink);
  font-weight: 600;
}
.path-tool {
  border: none;
  background: transparent;
  color: var(--muted);
  padding: 2px 5px;
  font-size: 12px;
  border-radius: 4px;
  flex: none;
}
.path-tool:hover:not(:disabled) {
  background: var(--surface-hover);
  color: var(--accent);
}

.filter-input {
  width: 190px;
  padding: 3px 8px;
  font-size: 12px;
  background: var(--paper);
}
.toggle-chip {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  font-size: 12px;
  color: var(--muted);
  cursor: pointer;
  user-select: none;
}
.action-spacer {
  flex: 1 1 auto;
}
.hidden-input {
  position: absolute;
  width: 1px;
  height: 1px;
  opacity: 0;
  pointer-events: none;
}

.ifs-banners {
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding: 6px 12px 0;
  flex: none;
}

.body {
  display: flex;
  flex: 1;
  min-height: 0;
  overflow: hidden;
}
.body.dragging {
  outline: 2px dashed var(--accent);
  outline-offset: -4px;
  background: var(--accent-soft);
}

/* 左: フォルダツリーペイン */
.tree-pane {
  flex: 0 1 auto;
  min-width: 120px;
  display: flex;
  flex-direction: column;
  min-height: 0;
  background: var(--surface-subtle);
}
.pane-subhead {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 6px 10px;
  font-size: 11px;
  font-weight: 600;
  color: var(--muted);
  letter-spacing: 0.04em;
  border-bottom: 1px solid var(--line);
  flex: none;
}
.tree {
  flex: 1;
  overflow: auto;
  display: flex;
  flex-direction: column;
  padding: 4px 0;
}
.tree-row {
  display: flex;
  gap: 2px;
  align-items: center;
  padding-top: 3px;
  padding-bottom: 3px;
  padding-right: 6px;
  white-space: nowrap;
  border-radius: 4px;
  margin: 0 4px;
}
.tree-row .caret,
.tree-row .tree-name {
  border: none;
  background: transparent;
  color: var(--ink);
  text-align: left;
  cursor: pointer;
  padding: 0;
  font-size: 12px;
}
.tree-row .caret:hover,
.tree-row .tree-name:hover {
  background: transparent;
  border-color: transparent;
  color: var(--accent);
}
.tree-row .caret:disabled {
  cursor: default;
  opacity: 0.4;
}
.tree-row .tree-name {
  display: flex;
  align-items: center;
  gap: 5px;
  min-width: 0;
  flex: 1;
}
.tree-icon {
  font-size: 12px;
  flex: none;
}
.tree-label {
  overflow: hidden;
  text-overflow: ellipsis;
}
.tree-row:hover {
  background: var(--surface-hover);
}
.tree-row.sel {
  background: var(--accent-soft);
  color: var(--accent);
  font-weight: 600;
}
.tree-row.sel .tree-name {
  color: var(--accent);
}
.tree-row .caret {
  color: var(--muted);
  width: 16px;
  text-align: center;
  flex: none;
}

/* 中央: 詳細一覧ペイン */
.list-pane {
  flex: 0 1 auto;
  min-width: 240px;
  display: flex;
  flex-direction: column;
  min-height: 0;
  background: var(--card);
}
.entries-head {
  display: grid;
  grid-template-columns: minmax(140px, 1fr) 72px 84px 136px 124px;
  align-items: center;
  gap: 8px;
  padding: 0 10px;
  height: 30px;
  background: var(--surface-subtle);
  border-bottom: 1px solid var(--line);
  flex: none;
}
.col-head {
  border: none;
  background: transparent;
  color: var(--muted);
  font-size: 11px;
  font-weight: 600;
  padding: 4px 2px;
  text-align: left;
  display: inline-flex;
  align-items: center;
  gap: 4px;
  border-radius: 4px;
  white-space: nowrap;
}
button.col-head:hover {
  color: var(--ink);
  background: var(--surface-hover);
  border-color: transparent;
}
.col-head.active {
  color: var(--accent);
}
.col-size {
  justify-content: flex-end;
  text-align: right;
}
.col-ops {
  justify-content: flex-end;
  text-align: right;
}
.sort-mark {
  font-size: 10px;
}

.entries {
  flex: 1;
  min-height: 0;
  margin: 0;
  padding: 0;
  list-style: none;
  overflow: auto;
}
.entries li {
  display: grid;
  grid-template-columns: minmax(140px, 1fr) 72px 84px 136px 124px;
  gap: 8px;
  align-items: center;
  padding: 5px 10px;
  cursor: pointer;
  border-bottom: 1px solid color-mix(in srgb, var(--line) 60%, transparent);
  font-size: 12.5px;
  transition: background-color 0.08s ease;
}
.entries li:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: -2px;
}
.entries li:hover {
  background: var(--surface-hover);
}
.entries li.sel {
  background: var(--accent-soft);
}
.entries li.up {
  color: var(--muted);
  background: color-mix(in srgb, var(--surface-subtle) 65%, transparent);
}
.cell-name {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
}
.cell-name .icon {
  flex: none;
  font-size: 13px;
}
.cell-name .name {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-family: var(--mono);
}
.entries li.dir .cell-name .name {
  font-weight: 600;
}
.cell-type {
  display: flex;
  align-items: center;
  min-width: 0;
}
.type-pill {
  font-size: 10.5px;
  padding: 1px 6px;
  border-radius: 999px;
  background: var(--surface-subtle);
  border: 1px solid var(--line);
  color: var(--muted);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  max-width: 100%;
}
.type-pill.dir {
  background: var(--accent-soft);
  color: var(--accent);
  border-color: color-mix(in srgb, var(--accent) 30%, transparent);
}
.cell-size {
  text-align: right;
  color: var(--muted);
  font-family: var(--mono);
  font-size: 11.5px;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}
.cell-when {
  color: var(--muted);
  font-size: 11.5px;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.cell-ops {
  display: flex;
  justify-content: flex-end;
  gap: 4px;
  opacity: 0;
  transition: opacity 0.1s ease;
}
.entries li:hover .cell-ops,
.entries li.sel .cell-ops,
.entries li:focus-within .cell-ops {
  opacity: 1;
}
.row-btn {
  padding: 1px 6px;
  font-size: 11px;
  line-height: 1.4;
  border-radius: 4px;
}
.entries li.empty {
  display: block;
  padding: 28px 16px;
  text-align: center;
  color: var(--muted);
  cursor: default;
  border-bottom: none;
}
.entries li.empty:hover {
  background: transparent;
}

.list-footer {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 5px 10px;
  border-top: 1px solid var(--line);
  background: var(--surface-subtle);
  font-size: 11.5px;
  color: var(--muted);
  flex: none;
}
.footer-spacer {
  flex: 1;
}
.sort-fallback select {
  font-size: 11.5px;
  padding: 2px 20px 2px 6px;
}
.mini {
  padding: 2px 7px;
  font-size: 11.5px;
}
.muted-sub {
  color: var(--muted);
  font-size: 11.5px;
}

/* 右: プレビュー／インスペクタペイン */
.preview {
  flex: 1;
  min-width: 200px;
  display: flex;
  flex-direction: column;
  min-height: 0;
  background: var(--paper);
  overflow: hidden;
}
.preview-head {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 10px 12px;
  background: var(--card);
  border-bottom: 1px solid var(--line);
  flex: none;
}
.preview-title-row {
  display: flex;
  align-items: flex-start;
  gap: 8px;
}
.preview-icon {
  font-size: 18px;
  line-height: 1.2;
  flex: none;
}
.preview-titles {
  display: flex;
  flex-direction: column;
  min-width: 0;
  flex: 1;
}
.preview-name {
  font-size: 13.5px;
  font-family: var(--mono);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.preview-path {
  font-size: 11px;
  font-family: var(--mono);
  color: var(--muted);
  word-break: break-all;
}
.preview-meta-row {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-wrap: wrap;
}
.preview-actions {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-wrap: wrap;
}
.preview-body {
  flex: 1;
  min-height: 0;
  padding: 10px 12px;
  display: flex;
  flex-direction: column;
  gap: 8px;
  overflow: auto;
}
.encoding-bar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  flex-wrap: wrap;
  font-size: 12px;
  color: var(--muted);
}
.preview .editor {
  flex: 1;
  margin: 0;
  min-height: 220px;
  resize: none;
  border: 1px solid var(--line);
  border-radius: var(--radius-sm);
  background: var(--card);
  color: var(--ink);
  font-family: var(--mono);
  font-size: 13px;
  line-height: 1.5;
  padding: 10px;
  white-space: pre;
  overflow: auto;
}
.preview .editor:focus {
  outline: 2px solid var(--accent);
  outline-offset: -1px;
}
.preview iframe,
.preview img {
  flex: 1;
  width: 100%;
  border: 1px solid var(--line);
  border-radius: var(--radius-sm);
  background: var(--card);
  object-fit: contain;
}
.preview-empty {
  flex: 1;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  text-align: center;
  padding: 24px;
  color: var(--muted);
  gap: 6px;
}
.preview-empty p {
  margin: 0;
}
.preview-empty-title {
  font-weight: 600;
  color: var(--ink);
  font-size: 13.5px;
}
</style>
