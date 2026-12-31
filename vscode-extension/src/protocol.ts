/**
 * `embed.html`（単一アプリ専用の最小 WebView）と VS Code 拡張機能の間で交わす
 * `postMessage` の型定義と共通バリデーション。
 * `ui/src/embed-protocol.ts` と同じ契約を保つ。
 */

export const EMBED_APP_KINDS = ["emulator", "printer", "spool", "sql", "ifs"] as const;
export type EmbedAppKind = (typeof EMBED_APP_KINDS)[number];

export const EMBED_APP_EXTENSIONS: Record<EmbedAppKind, string> = {
  emulator: ".rs5250emu",
  printer: ".rs5250prt",
  spool: ".rs5250spl",
  sql: ".rs5250sql",
  ifs: ".rs5250ifs",
};

export interface WatermarkValue {
  text: string;
  enabled?: boolean;
  opacity?: number;
  size?: number;
  layout?: "tile" | "center";
  angle?: number;
  color?: string;
}

export interface EmbedConnectionOptions {
  enhanced?: boolean;
  allowPcCommand?: boolean;
  pcCommand?: { allow?: string[]; timeoutMs?: number };
  printer?: { autoPdfDir?: string; autoPrint?: string };
  associatedPrinter?: string;
  deviceNameRetry?: boolean;
  keepAlive?: boolean;
  keepAliveOptions?: {
    initialDelayMs?: number | undefined;
    intervalMs?: number | undefined;
    count?: number | undefined;
  };
  connectionHold?: number | "never";
  ifsPath?: string;
  sqlInitial?: string;
}

const EMBED_CONNECTION_FIELDS: Record<keyof EmbedConnectionOptions, true> = {
  enhanced: true,
  allowPcCommand: true,
  pcCommand: true,
  printer: true,
  associatedPrinter: true,
  deviceNameRetry: true,
  keepAlive: true,
  keepAliveOptions: true,
  connectionHold: true,
  ifsPath: true,
  sqlInitial: true,
};
export const EMBED_CONNECTION_KEYS = Object.keys(
  EMBED_CONNECTION_FIELDS
) as (keyof EmbedConnectionOptions)[];

/** Validate optional embed connection fields identically to `ui/src/embed-protocol.ts`. */
export function embedConnectionError(value: unknown): string | undefined {
  if (!value || typeof value !== "object" || Array.isArray(value)) {
    return "設定の形式が不正です";
  }
  const v = value as Record<string, unknown>;
  for (const key of ["enhanced", "allowPcCommand", "deviceNameRetry", "keepAlive"] as const) {
    if (v[key] !== undefined && typeof v[key] !== "boolean") {
      return `${key} は true または false で指定してください`;
    }
  }
  for (const key of ["associatedPrinter", "ifsPath", "sqlInitial"] as const) {
    if (v[key] !== undefined && typeof v[key] !== "string") {
      return `${key} は文字列で指定してください`;
    }
  }
  if (typeof v.ifsPath === "string" && v.ifsPath !== "" && !v.ifsPath.startsWith("/")) {
    return "IFS の初期フォルダーは / から始まるパスで指定してください";
  }
  if (
    v.connectionHold !== undefined &&
    v.connectionHold !== "never" &&
    (typeof v.connectionHold !== "number" ||
      !Number.isInteger(v.connectionHold) ||
      v.connectionHold < 0 ||
      v.connectionHold > 1440)
  ) {
    return "接続保持時間は 0〜1440 の整数（分）または無期限で指定してください";
  }
  if (v.keepAliveOptions !== undefined) {
    if (
      !v.keepAliveOptions ||
      typeof v.keepAliveOptions !== "object" ||
      Array.isArray(v.keepAliveOptions)
    ) {
      return "TCP キープアライブの詳細設定はオブジェクトで指定してください";
    }
    const options = v.keepAliveOptions as Record<string, unknown>;
    if (Object.keys(options).some((k) => !["initialDelayMs", "intervalMs", "count"].includes(k))) {
      return "TCP キープアライブに未対応の項目があります";
    }
    for (const key of ["initialDelayMs", "intervalMs", "count"] as const) {
      const n = options[key];
      if (n === undefined) continue;
      if (
        typeof n !== "number" ||
        !Number.isInteger(n) ||
        (key === "count" ? n < 1 || n > 127 : n < 1000 || n > 32767000 || n % 1000 !== 0)
      ) {
        return "TCP キープアライブの時間は 1〜32767 の整数（秒）、回数は 1〜127 で指定してください";
      }
    }
  }
  const pc = v.pcCommand;
  if (pc !== undefined) {
    if (!pc || typeof pc !== "object" || Array.isArray(pc)) {
      return "PC コマンドの詳細設定はオブジェクトで指定してください";
    }
    const p = pc as Record<string, unknown>;
    if (Object.keys(p).some((k) => k !== "allow" && k !== "timeoutMs")) {
      return "PC コマンドの詳細設定に未対応の項目があります";
    }
    if (
      p.timeoutMs !== undefined &&
      (typeof p.timeoutMs !== "number" ||
        !Number.isInteger(p.timeoutMs) ||
        p.timeoutMs <= 0 ||
        p.timeoutMs > 3_600_000)
    ) {
      return "PC コマンドの待ち時間上限は 0 秒より大きく 3600 秒以下で指定してください";
    }
    if (p.allow !== undefined) {
      if (
        !Array.isArray(p.allow) ||
        p.allow.length === 0 ||
        p.allow.some((x) => typeof x !== "string" || x.length === 0)
      ) {
        return "許可パターンは空でない文字列の配列で指定してください";
      }
      for (const pattern of p.allow as string[]) {
        if (pattern.startsWith("prog:")) {
          if (pattern.length === 5) return "prog: の後にプログラム名を指定してください";
        } else {
          try {
            new RegExp(`^(?:${pattern})$`);
          } catch {
            return "許可パターンの正規表現が不正です";
          }
        }
      }
    }
  }
  if (v.printer !== undefined) {
    if (!v.printer || typeof v.printer !== "object" || Array.isArray(v.printer)) {
      return "プリンターの出力設定はオブジェクトで指定してください";
    }
    const printer = v.printer as Record<string, unknown>;
    if (Object.keys(printer).some((k) => k !== "autoPdfDir" && k !== "autoPrint")) {
      return "プリンターの出力設定に未対応の項目があります";
    }
    for (const key of ["autoPdfDir", "autoPrint"] as const) {
      if (printer[key] !== undefined && typeof printer[key] !== "string") {
        return `${key} は文字列で指定してください`;
      }
    }
  }
  return undefined;
}

export type HostToWebviewMessage =
  | { type: "loaded"; payload: ConnectPayload }
  | { type: "connect"; payload: ConnectPayload }
  | { type: "saved"; payload: ConnectPayload }
  | { type: "saveError"; message: string }
  | { type: "fileInvalid"; message: string };

export type WebviewToHostMessage =
  | { type: "ready" }
  | { type: "connect" }
  | { type: "save"; payload: SettingsFormValues }
  | { type: "openExternal"; url: string };

export interface ConnectPayload extends EmbedConnectionOptions {
  app: EmbedAppKind;
  host: string;
  title?: string;
  port?: number;
  tls?: boolean;
  ccsid?: number;
  katakanaVariant?: "katakana" | "katakana-ex";
  spoolCcsid?: number;
  terminal?: "5250" | "3270";
  deviceName?: string;
  screenSize?: "24x80" | "27x132";
  watermark?: WatermarkValue;
  user?: string;
  password?: string;
  systemRef?: string;
  sessionRef?: string;
}

export interface SettingsFormValues extends EmbedConnectionOptions {
  host: string;
  port?: number;
  tls?: boolean;
  ccsid?: number;
  katakanaVariant?: "katakana" | "katakana-ex";
  spoolCcsid?: number;
  terminal?: "5250" | "3270";
  deviceName?: string;
  screenSize?: "24x80" | "27x132";
  watermark?: WatermarkValue;
  user?: string;
  password?: string;
}
