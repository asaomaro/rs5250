import { reactive, watch } from "vue";
import { systemColorIndex } from "../composables/systemColor.js";
import { authStore } from "./auth.js";
import { NativeApi, NativeRequestError, type NativeScope, type NativeSettings } from "../native/api.js";
import { settingsForVue, parseSettingsRef, settingsRef, systemToNative, sessionToNative } from "../native/settings.js";
import type {
  PublicSystem,
  PublicSession,
  Watermark,
  IdleTimeout,
  SessionType,
  DtaqWatchSpec,
  MsgWatchSpec
} from "@ts5250/server";

const api = new NativeApi();
let refreshGeneration = 0;
const snapshots = new Map<NativeScope, NativeSettings>();
let writing: AbortController | undefined;

/** Write one captured scope/version. Authentication changes abort the request and discard late publication. */
async function changeSettings(scope: NativeScope, change: (configuration: NativeSettings['configuration']) => void): Promise<void> {
  const base = snapshots.get(scope), identity = authStore.identity;
  if (!base || !authStore.loaded || authStore.needsLogin) throw new NativeRequestError(0, 'INVALID_STATE');
  if (scope === 'shared' && authStore.enabled && !authStore.isAdmin) throw new NativeRequestError(403, 'FORBIDDEN');
  if (writing) throw new NativeRequestError(0, 'BUSY');
  const controller = new AbortController(); writing = controller;
  try {
    const next = structuredClone(base);
    change(next.configuration);
    await api.replaceSettings(scope, next, controller.signal);
    if (authStore.identity !== identity || controller.signal.aborted) throw new NativeRequestError(0, 'CLOSED');
    await systemsStore.refresh();
    if (authStore.identity !== identity) throw new NativeRequestError(0, 'CLOSED');
  } finally { if (writing === controller) writing = undefined; }
}

function selectedRef(reference: string) {
  const result = parseSettingsRef(reference);
  if (!result) throw new NativeRequestError(0, 'INVALID_SETTINGS_REFERENCE');
  return result;
}

/** Client-side pre-validation matching Rust PrinterPolicy::validate() so invalid values never persist into printer_options. */
function validatePrinterPolicyInput(autoPdfDir: string | undefined, autoPrintPrinter: string | undefined): void {
  if (autoPdfDir !== undefined) {
    if (
      autoPdfDir.length > 1024 ||
      !/^(\/|[A-Za-z]:[\\/])/.test(autoPdfDir) ||
      /[\u0000-\u001f\u007f-\u009f]/.test(autoPdfDir)
    ) {
      throw new NativeRequestError(400, 'INVALID_TRUSTED_SETTING', '自動PDF保存先は絶対パスで指定してください');
    }
  }
  if (autoPrintPrinter !== undefined) {
    if (
      autoPrintPrinter.length > 128 ||
      autoPrintPrinter.startsWith('-') ||
      !/^[A-Za-z0-9._@-]+$/.test(autoPrintPrinter)
    ) {
      throw new NativeRequestError(400, 'INVALID_TRUSTED_SETTING', '自動印刷プリンター名が不正です');
    }
  }
}

/**
 * システムとセッション設定（サーバー保存・単一の真実）。
 *
 * **システムが親、セッション設定が子。** 接続先と資格情報はシステムだけが持ち、
 * セッション設定は装置名・画面サイズなど「どう使うか」だけを持つ。
 * パスワードはサーバーへ送るだけで、返ってくるのは `autoSignon`（有無）と
 * `signonUser`（プレフィル用のユーザー名）まで。
 *
 * **選択中システムがこの UI の軸**——タブに並ぶもの、ランチャーに出るもの、
 * 一覧機能の実行対象は、すべてここで決まる。
 */

/** 作成・更新でサーバーへ送るシステムの入力（password は平文で送り、サーバーが暗号化する） */
export interface SystemForm {
  /** 保管場所。サーバー設定は admin のみ。省略時は個人設定 */
  source?: "server" | "personal";
  name: string;
  host: string;
  port?: number;
  tls?: boolean;
  ccsid?: number;
  /** 930（Katakana 系）だけが持つキーボード配列の選択（`20260922-katakana-selector-merge`）。`ccsid` が 930 でなければ無視する（5026 は対象外） */
  katakanaVariant?: "katakana" | "katakana-ex";
  /** スプール（SCS）用 CCSID。5250 画面用の ccsid とは別物（spec 方針2） */
  spoolCcsid?: number;
  ifsPath?: string;
  sqlInitial?: string;
  /** システムカラー（パレット番号 1〜8）。未設定なら ref から自動で割り当てる */
  color?: number;
  autoSignon?: boolean;
  signonUser?: string;
  /**
   * 平文パスワード。**空文字や未指定で送ると既存が保たれる**
   * （一覧はパスワードを返さないので、編集フォームは空で送られてくる）。
   */
  password?: string;
}

/** セッション設定の入力。`system` は親システムの参照（`srv:` / `own:`） */
export interface SessionConfigForm {
  source?: "server" | "personal";
  name: string;
  system: string;
  sessionType: SessionType;
  /** 端末の種類（既定 5250）。`display` にだけ意味がある */
  terminal?: "5250" | "3270" | "vt";
  /** 3270 のモデル（既定 2）。2 / 3 / 4 / 5 */
  model3270?: 2 | 3 | 4 | 5;
  /** VT の文字符号化（`terminal: "vt"` のみ。既定 utf-8） */
  vtEncoding?: "utf-8" | "shift_jis" | "euc-jp";
  deviceName?: string;
  deviceNameRetry?: boolean;
  keepAlive?: boolean;
  keepAliveOptions?: { initialDelayMs?: number | undefined; intervalMs?: number | undefined; count?: number | undefined };
  connectionHold?: number | "never";
  /** 5250 の display のみ。関連付けプリンターの装置名（ホストへ IBMASSOCPRT として申告する） */
  associatedPrinter?: string;
  /** 5250 の display のみ。関連付けるプリンターセッションの設定の**参照**（`srv:` / `own:`。同じ保存先のプリンターの設定。装置名の方式とは排他） */
  associatedPrinterSession?: string;
  /** 関連付けるプリンターの装置名を待つ秒数（0＝待ち続ける。既定 5） */
  associatedPrinterTimeout?: number;
  /** 最後の表示と一緒にプリンターも閉じる */
  closeAssociatedPrinterWithLastSession?: boolean;
  screenSize?: "24x80" | "27x132";
  ccsid?: number;
  /** 930（Katakana 系）だけが持つキーボード配列の選択（`20260922-katakana-selector-merge`）。`ccsid` が 930 でなければ無視する（5026 は対象外） */
  katakanaVariant?: "katakana" | "katakana-ex";
  enhanced?: boolean;
  /**
   * display のみ。画面に重ねる透かし（表示だけの設定。ホストへは送らない）。
   * **省略して送ると消える**——更新はオブジェクトごと置き換えるため、
   * フォームは編集しない場合でも読み込んだ値を送り返す。
   */
  watermark?: Watermark;
  /**
   * printer のみ。書き出しできないスプールを取得したあとの扱い。
   * `hold`（既定）＝保留にして残す / `delete`＝削除する
   */
  rescueAction?: "hold" | "delete";
  /**
   * printer のみ。ホスト変換の機種（HPT。"*HP4" 等）。
   * 指定すると本来の印刷経路になる代わりに、画面表示と PDF が使えない。
   */
  transformTo?: string;
  /**
   * 無操作で切るまでの時間。`"never"`＝切らない / 数値＝分（1〜1440）。
   * **省略はサーバー既定に従う**（既定は切らない）。`0` は受け付けない
   */
  idleTimeout?: IdleTimeout;
  /**
   * `dtaqwatch` のみ。常駐監視するデータ待ち行列。
   * **種別との整合はサーバーが parse で強制する**（片方だけ送ると 400）。
   */
  dtaqWatch?: DtaqWatchSpec;
  /** `msgwatch` のみ。常駐で待ち受けるメッセージ待ち行列（同上） */
  msgWatch?: MsgWatchSpec;
  /**
   * サーバー設定の表示セッションのみ。個人設定に送るとサーバーが 400 を返す（信頼境界）。
   * ホストの `STRPCCMD` が届いたときにサーバー機でコマンドを実行する設定
   */
  pcCommand?: {
    enabled?: boolean;
    timeoutMs?: number;
    cwd?: string;
    allow?: string[];
  };
  /**
   * 開いた直後／サーバー起動直後に**待ち受けを開始するか**（既定 true）。
   * `printer` と `dtaqwatch` にだけ意味がある（`display` は画面なので常に開く）。
   * **信頼設定ではない**ので個人設定にも置ける。
   */
  autoStart?: boolean;
  /**
   * サーバー設定の待ち行列監視のみ。**信頼設定**（サーバーから外へ出ていくデータ経路）。
   * `secret` は**平文で送る**——サーバーが暗号化して保存する。
   * **空で送れば既存を保つ**（`SystemForm.password` と同じ約束）。
   */
  webhook?: {
    url: string;
    secret?: string;
    secretEnv?: string;
    secretHeader?: string;
    timeoutMs?: number;
    maxAttempts?: number;
  };
  /** サーバー設定のプリンターセッションのみ。個人設定に送るとサーバーが 400 を返す（信頼境界） */
  printer?: {
    /**
     * **サービスとして常駐するか。** 意図であって能力ではない——
     * 出力設定の有無から導出しない（「開いている間だけ PDF に落とす」と
     * 「常駐して溜めるだけ」は別物）。
     */
    service?: boolean;
    autoPdfDir?: string;
    autoPrint?: string;
    autoPrintPrinter?: string;
    pdfFontPath?: string;
    pdfFontName?: string;
    pageSize?: string;
    fontSize?: number;
  };
}

export const systemsStore = reactive({
  systems: [] as PublicSystem[],
  sessions: [] as PublicSession[],
  /**
   * **メニューの対象＝新規タブの既定**（`20260802-tabs-own-system`）。
   *
   * 以前の名前は `selected`（選択中システム）で、**表示の絞り込み**と
   * **要求の宛先**を兼ねていた。宛先はタブが持つようになり、絞り込みはやめたので、
   * 残る役割はこれだけ——`selected` のままだと「絞り込み」の記憶で読み違える。
   *
   * 未設定なら undefined（システム選択画面が出る）。
   */
  menuSystem: undefined as string | undefined,
  /** サーバー設定を編集できるか（認証オフ or admin かつ永続化可） */
  editable: false,
  loaded: false,

  /** 選択中システムの実体 */
  get current(): PublicSystem | undefined {
    return this.systems.find((s) => s.ref === this.menuSystem);
  },

  /** 選択中システムに属するセッション設定 */
  get currentSessions(): PublicSession[] {
    return this.menuSystem ? this.sessions.filter((s) => s.system === this.menuSystem) : [];
  },

  /** 指定システムに属するセッション設定の数（カードの表示用） */
  sessionCount(ref: string): number {
    return this.sessions.filter((s) => s.system === ref).length;
  },

  select(ref: string | undefined): void {
    this.menuSystem = ref;
  },

  /**
   * そのシステムのパレット番号（`20260802-tabs-own-system`）。
   * 設定が無ければ ref から自動——**登録しただけで区別が付く**ようにするため。
   */
  colorOf(ref: string): number {
    return systemColorIndex(ref, this.systems.find((s) => s.ref === ref)?.color);
  },

  /** 表示名（一覧に無ければ ref をそのまま。消えたシステムでも名前欄が空にならない） */
  nameOf(ref: string): string {
    return this.systems.find((s) => s.ref === ref)?.name ?? ref;
  },

  async refresh(): Promise<void> {
    const generation = ++refreshGeneration;
    const account = authStore.user;
    const enabled = authStore.enabled;
    try {
      if (!authStore.loaded || authStore.needsLogin) {
        snapshots.clear();
        this.systems = [];
        this.sessions = [];
        this.editable = false;
        return;
      }
      const scopes: NativeScope[] = !enabled || authStore.isAdmin ? ["personal", "shared"] : ["personal"];
      const resources = await Promise.all(scopes.map(async scope => ({scope, settings: await api.settings(scope)})));
      const values = resources.map(({scope, settings}) => settingsForVue(settings, scope));
      // ログアウト・別利用者への切替・新しい取得の後に、古い設定一覧を適用しない。
      if (generation !== refreshGeneration) return;
      if (authStore.user !== account || authStore.enabled !== enabled) {
        this.systems = [];
        this.sessions = [];
        this.editable = false;
        return;
      }
      snapshots.clear();
      for (const {scope, settings} of resources) snapshots.set(scope, settings);
      this.systems = values.flatMap(value => value.systems);
      this.sessions = values.flatMap(value => value.sessions);
      this.editable = !enabled || authStore.isAdmin;
      this.loaded = true;
      // 選択が消えていたら外す（削除・権限変更のあと）
      if (this.menuSystem && !this.systems.some((s) => s.ref === this.menuSystem)) {
        this.menuSystem = undefined;
      }
      // 1 つしか無いなら選ぶ手間を省く
      if (!this.menuSystem && this.systems.length === 1) this.menuSystem = this.systems[0]!.ref;
    } catch {
      if (generation !== refreshGeneration) return;
      snapshots.clear();
      this.systems = [];
      this.sessions = [];
      this.editable = false;
    }
  },

  async createSystem(form: SystemForm): Promise<PublicSystem> {
    const scope = form.source === 'server' ? 'shared' : 'personal';
    const id = crypto.randomUUID();
    await changeSettings(scope, config => { config.systems.push(systemToNative(id, form)); });
    if (scope === 'shared' && form.password !== undefined && form.password.length > 0) {
      await api.setCredential(id, form.password);
    }
    const result = this.systems.find(row => row.ref === settingsRef(scope, id));
    if (!result) throw new NativeRequestError(0, 'SETTINGS_UNAVAILABLE');
    return result;
  },

  async updateSystem(ref: string, form: SystemForm): Promise<PublicSystem> {
    const {scope, id} = selectedRef(ref);
    await changeSettings(scope, config => {
      const index = config.systems.findIndex(row => row.id === id);
      if (index < 0) throw new NativeRequestError(0, 'STALE_SETTINGS');
      config.systems[index] = systemToNative(id, form, config.systems[index]);
    });
    if (scope === 'shared') {
      if (form.password !== undefined && form.password.length > 0) {
        await api.setCredential(id, form.password);
      } else if (form.autoSignon === false) {
        await api.removeCredential(id).catch(() => {});
      }
    }
    const result = this.systems.find(row => row.ref === ref);
    if (!result) throw new NativeRequestError(0, 'SETTINGS_UNAVAILABLE');
    return result;
  },

  async removeSystem(ref: string): Promise<void> {
    const {scope, id} = selectedRef(ref);
    const base = snapshots.get(scope);
    if (!base || !authStore.loaded || authStore.needsLogin) throw new NativeRequestError(0, 'INVALID_STATE');
    if (scope === 'shared' && authStore.enabled && !authStore.isAdmin) throw new NativeRequestError(403, 'FORBIDDEN');
    if (writing) throw new NativeRequestError(0, 'BUSY');
    if (base.configuration.sessions.some(row => row.system === id)) throw new NativeRequestError(0, 'SYSTEM_IN_USE');
    if (!base.configuration.systems.some(row => row.id === id)) throw new NativeRequestError(0, 'STALE_SETTINGS');
    if (scope === 'shared') {
      await api.removeCredential(id).catch((err) => {
        if (err instanceof NativeRequestError && err.status === 404) return;
        throw err;
      });
    }
    await changeSettings(scope, config => {
      if (config.sessions.some(row => row.system === id)) throw new NativeRequestError(0, 'SYSTEM_IN_USE');
      if (!config.systems.some(row => row.id === id)) throw new NativeRequestError(0, 'STALE_SETTINGS');
      config.systems = config.systems.filter(row => row.id !== id);
    });
  },

  async createSession(form: SessionConfigForm): Promise<PublicSession> {
    const {scope, id: parent} = selectedRef(form.system), id = crypto.randomUUID();
    const autoPdfDir = scope === 'shared' && form.sessionType === 'printer'
      ? form.printer?.autoPdfDir?.trim() || undefined
      : undefined;
    const autoPrintPrinter = scope === 'shared' && form.sessionType === 'printer'
      ? (form.printer?.autoPrintPrinter ?? form.printer?.autoPrint)?.trim() || undefined
      : undefined;
    if (scope === 'shared' && form.sessionType === 'printer') {
      validatePrinterPolicyInput(autoPdfDir, autoPrintPrinter);
    }
    await changeSettings(scope, config => {
      if (!config.systems.some(row => row.id === parent)) throw new NativeRequestError(0, 'STALE_SETTINGS');
      config.sessions.push(sessionToNative(id, parent, scope, form));
    });
    if (scope === 'shared' && form.sessionType === 'printer') {
      if (autoPdfDir || autoPrintPrinter) {
        await api.setPrinterPolicy(id, {
          auto_pdf_directory: autoPdfDir ?? null,
          auto_print: Boolean(autoPrintPrinter),
          ...(autoPrintPrinter ? {auto_print_printer: autoPrintPrinter} : {}),
        });
      }
    }
    if (scope === 'shared' && (form.sessionType === 'dtaqwatch' || form.sessionType === 'msgwatch')) {
      if (form.webhook && form.webhook.secret !== undefined && form.webhook.secret.length > 0) {
        await api.putWebhookSecret(id, form.webhook.secret);
        await this.refresh();
      }
    }
    const result = this.sessions.find(row => row.ref === settingsRef(scope, id));
    if (!result) throw new NativeRequestError(0, 'SETTINGS_UNAVAILABLE');
    return result;
  },

  async updateSession(ref: string, form: SessionConfigForm): Promise<PublicSession> {
    const {scope, id} = selectedRef(ref), parent = selectedRef(form.system);
    if (parent.scope !== scope) throw new NativeRequestError(0, 'INVALID_SETTINGS_REFERENCE');
    const base = snapshots.get(scope);
    if (!base || !authStore.loaded || authStore.needsLogin) throw new NativeRequestError(0, 'INVALID_STATE');
    if (scope === 'shared' && authStore.enabled && !authStore.isAdmin) throw new NativeRequestError(403, 'FORBIDDEN');
    if (writing) throw new NativeRequestError(0, 'BUSY');
    const previousSession = base.configuration.sessions.find(row => row.id === id);
    if (!previousSession || !base.configuration.systems.some(row => row.id === parent.id)) {
      throw new NativeRequestError(0, 'STALE_SETTINGS');
    }
    const autoPdfDir = scope === 'shared' && form.sessionType === 'printer'
      ? form.printer?.autoPdfDir?.trim() || undefined
      : undefined;
    const autoPrintPrinter = scope === 'shared' && form.sessionType === 'printer'
      ? (form.printer?.autoPrintPrinter ?? form.printer?.autoPrint)?.trim() || undefined
      : undefined;
    if (scope === 'shared' && form.sessionType === 'printer') {
      validatePrinterPolicyInput(autoPdfDir, autoPrintPrinter);
    }
    sessionToNative(id, parent.id, scope, form, previousSession);
    if (
      scope === "shared" &&
      previousSession.webhook !== undefined &&
      !((form.sessionType === "dtaqwatch" || form.sessionType === "msgwatch") && form.webhook)
    ) {
      await api.deleteWebhookSecret(id).catch((err) => {
        if (err instanceof NativeRequestError && err.status === 404) return;
        throw err;
      });
    }
    await changeSettings(scope, config => {
      const index = config.sessions.findIndex(row => row.id === id);
      if (index < 0 || !config.systems.some(row => row.id === parent.id)) throw new NativeRequestError(0, 'STALE_SETTINGS');
      config.sessions[index] = sessionToNative(id, parent.id, scope, form, config.sessions[index]);
    });
    if (scope === 'shared' && form.sessionType === 'printer') {
      if (autoPdfDir || autoPrintPrinter) {
        await api.setPrinterPolicy(id, {
          auto_pdf_directory: autoPdfDir ?? null,
          auto_print: Boolean(autoPrintPrinter),
          ...(autoPrintPrinter ? {auto_print_printer: autoPrintPrinter} : {}),
        });
      } else {
        await api.removePrinterPolicy(id).catch((err) => {
          if (err instanceof NativeRequestError && err.status === 404) return;
          throw err;
        });
      }
    }
    if (scope === 'shared') {
      if ((form.sessionType === 'dtaqwatch' || form.sessionType === 'msgwatch') && form.webhook) {
        if (form.webhook.secret !== undefined && form.webhook.secret.length > 0) {
          await api.putWebhookSecret(id, form.webhook.secret);
          await this.refresh();
        }
      }
    }
    const result = this.sessions.find(row => row.ref === ref);
    if (!result) throw new NativeRequestError(0, 'SETTINGS_UNAVAILABLE');
    return result;
  },

  async removeSession(ref: string): Promise<void> {
    const {scope, id} = selectedRef(ref);
    const base = snapshots.get(scope);
    if (!base || !authStore.loaded || authStore.needsLogin) throw new NativeRequestError(0, 'INVALID_STATE');
    if (scope === 'shared' && authStore.enabled && !authStore.isAdmin) throw new NativeRequestError(403, 'FORBIDDEN');
    if (writing) throw new NativeRequestError(0, 'BUSY');
    const existing = base.configuration.sessions.find(row => row.id === id);
    if (!existing) throw new NativeRequestError(0, 'STALE_SETTINGS');
    if (scope === 'shared' && existing.kind === 'printer') {
      const referencedByDisplay = base.configuration.sessions.some(row => {
        if (row.kind !== 'display') return false;
        const assoc = row.display_options?.associated_printer;
        return (
          typeof assoc === 'object' &&
          assoc !== null &&
          (assoc as Record<string, unknown>).kind === 'session' &&
          (assoc as Record<string, unknown>).session === id
        );
      });
      if (referencedByDisplay) throw new NativeRequestError(409, 'SESSION_IN_USE');
      await api.removePrinterPolicy(id).catch((err) => {
        if (err instanceof NativeRequestError && err.status === 404) return;
        throw err;
      });
    }
    if (scope === "shared" && existing.webhook !== undefined) {
      await api.deleteWebhookSecret(id).catch((err) => {
        if (err instanceof NativeRequestError && err.status === 404) return;
        throw err;
      });
    }
    await changeSettings(scope, config => {
      if (!config.sessions.some(row => row.id === id)) throw new NativeRequestError(0, 'STALE_SETTINGS');
      config.sessions = config.sessions.filter(row => row.id !== id);
    });
  }

});

watch(() => authStore.identity, () => {
  refreshGeneration++;
  writing?.abort(); snapshots.clear();
  systemsStore.systems = []; systemsStore.sessions = [];
  systemsStore.editable = false; systemsStore.loaded = false;
  systemsStore.menuSystem = undefined;
}, {flush: "sync"});
