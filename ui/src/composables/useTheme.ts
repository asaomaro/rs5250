import { ref, watch } from "vue";
import { authStore } from "../stores/auth.js";

export type ThemeMode = "system" | "light" | "dark";

const STORAGE_KEY = "rs5250.theme";
const FONT_STORAGE_KEY = "rs5250.fontPoints";
const mode = ref<ThemeMode>("system");
const fontPoints = ref<number | undefined>(undefined);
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

function isValidFontPoints(value: unknown): value is number {
  return typeof value === "number" && Number.isInteger(value) && value >= 8 && value <= 48;
}

function applyFontPoints(points: number | undefined): void {
  if (typeof document === "undefined") return;
  if (points !== undefined) {
    document.documentElement.style.setProperty("--font-points", `${points}pt`);
  } else {
    document.documentElement.style.removeProperty("--font-points");
  }
}

/** サーバー保存済みの個人外観（theme / font_points）を読み込み、適用する。 */
export async function syncThemeFromServer(): Promise<void> {
  if (typeof fetch === "undefined") return;
  const gen = ++themeSyncGen;
  const identity = authStore.identity;
  if (identity === "unverified" || identity === "guest") return;
  try {
    const res = await fetch("/api/settings/appearance", { credentials: "same-origin" });
    if (!res.ok || gen !== themeSyncGen || authStore.identity !== identity) return;
    const body = (await res.json()) as { theme?: unknown; font_points?: unknown };
    if (gen !== themeSyncGen || authStore.identity !== identity) return;
    if (isThemeMode(body.theme)) {
      mode.value = body.theme;
      if (typeof localStorage !== "undefined") localStorage.setItem(STORAGE_KEY, body.theme);
      apply(body.theme);
    }
    if (isValidFontPoints(body.font_points)) {
      fontPoints.value = body.font_points;
      if (typeof localStorage !== "undefined") localStorage.setItem(FONT_STORAGE_KEY, String(body.font_points));
      applyFontPoints(body.font_points);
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
  const savedFont = typeof localStorage !== "undefined" ? localStorage.getItem(FONT_STORAGE_KEY) : null;
  if (savedFont !== null) {
    const parsed = Number(savedFont);
    if (isValidFontPoints(parsed)) {
      fontPoints.value = parsed;
      applyFontPoints(parsed);
    }
  }
  if (typeof window !== "undefined") {
    window.matchMedia?.("(prefers-color-scheme: dark)").addEventListener("change", () => {
      if (mode.value === "system") apply("system");
    });
  }
  if (!themeWatchStarted) {
    themeWatchStarted = true;
    watch(
      () => authStore.identity,
      (identity, prev) => {
        ++themeSyncGen;
        if (prev !== undefined && prev !== "unverified" && prev !== identity) {
          mode.value = "system";
          fontPoints.value = undefined;
          if (typeof localStorage !== "undefined") {
            localStorage.removeItem(STORAGE_KEY);
            localStorage.removeItem(FONT_STORAGE_KEY);
          }
          apply("system");
          applyFontPoints(undefined);
        }
        if (identity !== "unverified" && identity !== "guest") void syncThemeFromServer();
      },
      { immediate: true, flush: "sync" }
    );
  }
}

function persistAppearance(m: ThemeMode, points: number | undefined): void {
  const identity = authStore.identity;
  if (typeof fetch !== "undefined" && identity !== "unverified" && identity !== "guest") {
    ++themeSyncGen;
    const payload: { theme: ThemeMode; font_points?: number } = { theme: m };
    if (points !== undefined) payload.font_points = points;
    void fetch("/api/settings/appearance", {
      method: "PUT",
      credentials: "same-origin",
      headers: { "content-type": "application/json" },
      body: JSON.stringify(payload),
    }).catch(() => {
      /* 保存失敗時もローカル反映は維持 */
    });
  }
}

export function useTheme() {
  function setMode(m: ThemeMode): void {
    mode.value = m;
    if (typeof localStorage !== "undefined") localStorage.setItem(STORAGE_KEY, m);
    apply(m);
    persistAppearance(m, fontPoints.value);
  }
  function setFontPoints(points: number): void {
    if (!isValidFontPoints(points)) return;
    fontPoints.value = points;
    if (typeof localStorage !== "undefined") localStorage.setItem(FONT_STORAGE_KEY, String(points));
    applyFontPoints(points);
    persistAppearance(mode.value, points);
  }
  /** 通常 ⇄ ダークのトグル（system のときは現在の実効テーマの反対へ） */
  function toggle(): void {
    setMode(effective(mode.value) === "dark" ? "light" : "dark");
  }
  return { mode, fontPoints, effective: () => effective(mode.value), setMode, setFontPoints, toggle };
}
