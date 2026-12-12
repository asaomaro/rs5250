import { ref, watch } from "vue";
import { authStore } from "../stores/auth.js";

export type ThemeMode = "system" | "light" | "dark";

const STORAGE_KEY = "rs5250.theme";
const mode = ref<ThemeMode>("system");
let themeWatchStarted = false;
let themeSyncGen = 0;

function systemPrefersDark(): boolean {
  return typeof window !== "undefined" && window.matchMedia?.("(prefers-color-scheme: dark)").matches;
}

function effective(m: ThemeMode): "light" | "dark" {
  if (m === "system") return systemPrefersDark() ? "dark" : "light";
  return m;
}

function apply(m: ThemeMode): void {
  if (typeof document === "undefined") return;
  document.documentElement.setAttribute("data-theme", effective(m));
}

function isThemeMode(value: unknown): value is ThemeMode {
  return value === "light" || value === "dark" || value === "system";
}

/** サーバー保存済みの個人外観（theme）を読み込み、適用する。 */
export async function syncThemeFromServer(): Promise<void> {
  if (typeof fetch === "undefined") return;
  const gen = ++themeSyncGen;
  const identity = authStore.identity;
  if (identity === "unverified" || identity === "guest") return;
  try {
    const res = await fetch("/api/settings/appearance", { credentials: "same-origin" });
    if (!res.ok || gen !== themeSyncGen || authStore.identity !== identity) return;
    const body = (await res.json()) as { theme?: unknown };
    if (isThemeMode(body.theme)) {
      mode.value = body.theme;
      if (typeof localStorage !== "undefined") localStorage.setItem(STORAGE_KEY, body.theme);
      apply(body.theme);
    }
  } catch {
    /* サーバー未接続・失敗時は localStorage の値を維持 */
  }
}

/** 起動時に呼ぶ: localStorage の選択を読み、data-theme を適用し、system 変更とサーバー外観に追従する */
export function initTheme(): void {
  const saved = typeof localStorage !== "undefined" ? localStorage.getItem(STORAGE_KEY) : null;
  mode.value = isThemeMode(saved) ? saved : "system";
  apply(mode.value);
  if (typeof window !== "undefined") {
    window.matchMedia?.("(prefers-color-scheme: dark)").addEventListener("change", () => {
      if (mode.value === "system") apply("system");
    });
  }
  if (!themeWatchStarted) {
    themeWatchStarted = true;
    watch(
      () => authStore.identity,
      (identity) => {
        if (identity !== "unverified" && identity !== "guest") void syncThemeFromServer();
      },
      { immediate: true }
    );
  }
}

export function useTheme() {
  function setMode(m: ThemeMode): void {
    mode.value = m;
    if (typeof localStorage !== "undefined") localStorage.setItem(STORAGE_KEY, m);
    apply(m);
    const identity = authStore.identity;
    if (typeof fetch !== "undefined" && identity !== "unverified" && identity !== "guest") {
      ++themeSyncGen;
      void fetch("/api/settings/appearance", {
        method: "PUT",
        credentials: "same-origin",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ theme: m }),
      }).catch(() => {
        /* 保存失敗時もローカル反映は維持 */
      });
    }
  }
  /** 通常 ⇄ ダークのトグル（system のときは現在の実効テーマの反対へ） */
  function toggle(): void {
    setMode(effective(mode.value) === "dark" ? "light" : "dark");
  }
  return { mode, effective: () => effective(mode.value), setMode, toggle };
}
