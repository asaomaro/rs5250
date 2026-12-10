import { reactive } from "vue";
import type { AidKey } from "@ts5250/tn5250";
import type { LocalEditAction } from "../composables/useKeymap.js";

/** キーコンボ文字列（例 "ctrl+3", "shift+F1", "Enter"）を正規化して作る */
export function comboOf(ev: { key: string; ctrlKey: boolean; shiftKey: boolean; altKey: boolean }): string {
  const parts: string[] = [];
  if (ev.ctrlKey) parts.push("ctrl");
  if (ev.altKey) parts.push("alt");
  if (ev.shiftKey) parts.push("shift");
  parts.push(ev.key.length === 1 ? ev.key.toLowerCase() : ev.key);
  return parts.join("+");
}

const KEY = "rs5250.keybindings";

/**
 * 割当先。AID キー（ホストへ送る）のほか、`view:<項目>` で**表示設定の順送り**、
 * `macro:<id>` で**マクロの再生**、`local:<操作>` で**ローカル編集キー**（Field Exit 等）も
 * 割り当てられる（例 "view:surface" / "macro:m-1" / "local:field-exit"）。
 *
 * `view:` / `macro:` / `local:` はいずれも**ホストへ送らない**ローカル処理
 * （`useKeymap.ts` で分岐する）。
 */
export type BindingTarget = AidKey | `view:${string}` | `macro:${string}` | `local:${LocalEditAction}` | `char:${string}`;
/** 表示設定の順送り割当か。 */
export function isViewBinding(t: string): t is `view:${string}` {
  return t.startsWith("view:");
}
/** `view:surface` → `surface` */
export function viewKeyOf(t: string): string {
  return t.slice("view:".length);
}
/** マクロ再生の割当か（ACS の「マクロをキーに割り当てる」相当。spec D10）。 */
export function isMacroBinding(t: string): t is `macro:${string}` {
  return t.startsWith("macro:");
}
/** `macro:m-1` → `m-1` */
export function macroIdOf(t: string): string {
  return t.slice("macro:".length);
}
/** ローカル編集キー（Field Exit / Erase EOF / Erase Input）の割当か。ホストへは送らない。 */
export function isLocalBinding(t: string): t is `local:${LocalEditAction}` {
  return t.startsWith("local:");
}
/** `local:field-exit` → `field-exit` */
export function localActionOf(t: string): LocalEditAction {
  return t.slice("local:".length) as LocalEditAction;
}
/**
 * **文字を打つ割当か**（ACS の既定の `A512 = ¢`・`A92 = ¬`・`A45 = £` のように、キーに文字を割り当てる形。`20260927-key-edit-rest`）。
 * 欄では普通の打鍵と同じ経路で打たれる（型・挿入・DBCS の検査も同じ）。ホストへは送らない
 */
export function isCharBinding(t: string): t is `char:${string}` {
  return t.startsWith("char:");
}
/** `char:¢` → `¢` */
export function charOf(t: string): string {
  return t.slice("char:".length);
}

/** 出荷時の操作割当。元Vueの現在の既定を保持し、過去版の補正・混ぜ込みは行わない。 */
export const DEFAULT_BINDINGS: Record<string, BindingTarget> = {
  "ctrl+F1": "view:sosi",
  "ctrl+F3": "view:kana",
  "ctrl+Enter": "local:field-exit",
  "ctrl+Delete": "local:delete-word",
  "ctrl+-": "local:field-minus",
  "ctrl++": "local:field-plus",
  "ctrl+shift++": "local:field-plus",
  "ctrl+d": "local:dup",
  Escape: "Attn",
  "shift+Escape": "SysReq",
  "alt+End": "local:erase-input",
  "shift+Insert": "local:dup",
  Pause: "Clear",
  "ctrl+Pause": "Print",
  "ctrl+Cancel": "Print",
  "alt+F1": "Help",
  "ctrl+Home": "view:ruleLine",
  "ctrl+F11": "view:cursorShape",
  "alt+@": "char:¢",
  "alt+\\": "char:¬",
  "alt+-": "char:£",
  "alt+Pause": "TestRequest"
};

/** 保存済みの現行割当を読む。空の割当も利用者の選択として保ち、既定を復活させない。 */
function load(): Record<string, BindingTarget> {
  if (typeof localStorage === "undefined") return { ...DEFAULT_BINDINGS };
  try {
    const raw = localStorage.getItem(KEY);
    if (raw === null) return { ...DEFAULT_BINDINGS };
    const saved: unknown = JSON.parse(raw);
    if (!saved || typeof saved !== "object" || Array.isArray(saved) ||
        Object.values(saved).some(value => typeof value !== "string")) return { ...DEFAULT_BINDINGS };
    return saved as Record<string, BindingTarget>;
  } catch {
    return { ...DEFAULT_BINDINGS };
  }
}

export const keybindingsStore = reactive({
  /** カスタムキーコンボ → 割当先（AID キー or 表示設定の順送り）。既定マッピングより優先 */
  bindings: load() as Record<string, BindingTarget>,

  set(combo: string, target: BindingTarget): void {
    this.bindings[combo] = target;
    this.persist();
  },
  remove(combo: string): void {
    delete this.bindings[combo];
    this.persist();
  },
  /** 保存値から読み直す（= 次回起動時と同じ状態にする）。既定の自動追加は行わない。 */
  reload(): void {
    const next = load();
    for (const k of Object.keys(this.bindings)) delete this.bindings[k];
    Object.assign(this.bindings, next);
  },
  /** カスタム分を捨てて**出荷時の既定バインドへ戻す**（空にはしない） */
  reset(): void {
    for (const k of Object.keys(this.bindings)) delete this.bindings[k];
    Object.assign(this.bindings, DEFAULT_BINDINGS);
    this.persist();
  },
  /** イベントに対応するカスタム割当先を返す（無ければ undefined） */
  resolve(ev: { key: string; ctrlKey: boolean; shiftKey: boolean; altKey: boolean }): BindingTarget | undefined {
    return this.bindings[comboOf(ev)];
  },
  persist(): void {
    if (typeof localStorage === "undefined") return;
    localStorage.setItem(KEY, JSON.stringify(this.bindings));
  }
});
