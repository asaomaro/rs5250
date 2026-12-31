/**
 * Custom Editor provider binding `.rs5250*` documents to the native Rust
 * `rs5250-server` and single-app Vue UI (`ui/dist/embed.html`) inside a VS Code Webview.
 * Each `.rs5250*` file opens exactly one dedicated app (emulator / printer / spool / sql / ifs),
 * matching the TypeScript version's `embed.html` + `postMessage` contract.
 */

import { basename, extname } from "node:path";
import {
  NativeHttpError,
  NativeServerClient,
  type SettingsConfiguration,
  type SettingsSession,
  type SettingsSystem,
} from "./nativeClient.js";
import {
  EMBED_CONNECTION_KEYS,
  embedConnectionError,
  type ConnectPayload,
  type EmbedAppKind,
  type HostToWebviewMessage,
  type SettingsFormValues,
  type WebviewToHostMessage,
} from "./protocol.js";
import {
  appKindFromDocumentKind,
  kindFromFilename,
  parseDocument,
  serializeDocument,
  type Rs5250Document,
  type Rs5250DocumentKind,
  type Rs5250Security,
} from "./schema.js";
import type { ExtensionSecretCrypto } from "./secretCrypto.js";
import { buildErrorWebviewHtml, buildWebviewHtml } from "./webviewHtml.js";

export type SettingsScope = "personal" | "shared";

export interface SyncDocumentResult {
  systemId: string;
  sessionId?: string;
  scope?: SettingsScope;
}

export interface DisposableLike {
  dispose(): void;
}

export interface TextDocumentLike {
  uri: { fsPath: string };
  getText(): string;
}

export interface WebviewPanelLike {
  title: string;
  webview: {
    options: { enableScripts?: boolean };
    html: string;
    onDidReceiveMessage?: (listener: (message: unknown) => void) => DisposableLike;
    postMessage?: (message: unknown) => PromiseLike<boolean> | boolean;
  };
  onDidDispose(listener: () => void): void;
}

export interface EditorProviderDeps {
  secretCrypto: ExtensionSecretCrypto;
  acquireService: () => Promise<{ port: number }>;
  releaseService: () => Promise<void>;
  log: (message: string) => void;
  /** Optional URI resolver (wraps `vscode.env.asExternalUri` for Remote VS Code). */
  asExternalUri?: (targetUrl: string) => Promise<string>;
  /** Optional external URL opener (wraps `vscode.env.openExternal`). */
  openExternal?: (url: string) => Promise<void>;
  /** Optional listener registration for external edits to open `.rs5250*` documents. */
  onDidChangeTextDocument?: (
    listener: (event: { document: TextDocumentLike }) => void
  ) => DisposableLike;
  /** Optional callback to persist updated document content when `SettingsForm` saves. */
  writeDocument?: (document: TextDocumentLike, content: string) => Promise<void>;
  /** Optional override for syncing document settings/credentials to `rs5250-server`. */
  syncDocument?: (
    port: number,
    doc: Rs5250Document,
    decryptedPassword?: string
  ) => Promise<SyncDocumentResult | void>;
}

/** Pure reference-counted wrapper ensuring failed acquire never leaks count and unmatched release is ignored. */
export function createRefCountedService(
  acquireRaw: () => Promise<{ port: number }>,
  releaseRaw: () => Promise<void>
): {
  acquire: () => Promise<{ port: number }>;
  release: () => Promise<void>;
  count: () => number;
} {
  let localCount = 0;
  return {
    async acquire() {
      localCount += 1;
      try {
        return await acquireRaw();
      } catch (err) {
        localCount -= 1;
        throw err;
      }
    },
    async release() {
      if (localCount === 0) return;
      localCount -= 1;
      if (localCount === 0) {
        await releaseRaw();
      }
    },
    count: () => localCount,
  };
}

function sanitizeIdPart(value: string): string {
  return value
    .toLowerCase()
    .replace(/[^a-z0-9_-]+/g, "-")
    .replace(/-+/g, "-")
    .replace(/^-|-$/g, "");
}

function deriveIdentifier(prefix: string, parts: string[], usedIds: Set<string>): string {
  const joined = [prefix, ...parts.map(sanitizeIdPart).filter((p) => p.length > 0)].join("-");
  const base = (joined || prefix).slice(0, 64);
  if (!usedIds.has(base)) return base;
  for (let i = 2; i < 10_000; i += 1) {
    const suffix = `-${i}`;
    const candidate = `${base.slice(0, 64 - suffix.length)}${suffix}`;
    if (!usedIds.has(candidate)) return candidate;
  }
  return base;
}

function sessionKindForDocument(
  doc: Rs5250Document
): "display" | "tn3270" | "vt" | "printer" | undefined {
  if (doc.kind === "printer") return "printer";
  if (doc.kind === "display") {
    if (doc.protocol === "tn3270") return "tn3270";
    if (doc.protocol === "vt") return "vt";
    return "display";
  }
  return undefined;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function jsonValuesEqual(a: unknown, b: unknown): boolean {
  if (a === b) return true;
  if (Array.isArray(a) && Array.isArray(b)) {
    return a.length === b.length && a.every((item, idx) => jsonValuesEqual(item, b[idx]));
  }
  if (isRecord(a) && isRecord(b)) {
    const aKeys = Object.keys(a).filter((k) => a[k] !== undefined);
    const bKeys = Object.keys(b).filter((k) => b[k] !== undefined);
    if (aKeys.length !== bKeys.length) return false;
    return aKeys.every(
      (k) => Object.prototype.hasOwnProperty.call(b, k) && jsonValuesEqual(a[k], b[k])
    );
  }
  return false;
}

function asSession(value: unknown): SettingsSession | null {
  if (!isRecord(value)) return null;
  if (
    typeof value.id !== "string" ||
    typeof value.label !== "string" ||
    typeof value.system !== "string" ||
    typeof value.kind !== "string"
  ) {
    return null;
  }
  return value as unknown as SettingsSession;
}

function defaultPortForKind(kind: Rs5250DocumentKind, security: Rs5250Security): number {
  if (kind === "spool" || kind === "sql" || kind === "ifs") {
    return security === "tls" ? 9476 : 9470;
  }
  return security === "tls" ? 992 : 23;
}

function isSessionApp(app: EmbedAppKind): boolean {
  return app === "emulator" || app === "printer";
}

function isSettingsFormValues(v: unknown): v is SettingsFormValues {
  if (!isRecord(v)) return false;
  return typeof v.host === "string" && embedConnectionError(v) === undefined;
}

function titleFromFilename(fsPath: string): string {
  const name = basename(fsPath);
  const ext = extname(name);
  const stem = ext ? name.slice(0, -ext.length) : name;
  return stem.trim() || "rs5250";
}

function normalizeEol(text: string): string {
  return text.replace(/\r\n/g, "\n");
}

export interface UpsertOptions {
  autoSignon?: boolean;
}

/**
 * Idempotently upsert a `.rs5250*` document's system and session into a settings configuration
 * while preserving all unrelated optional fields on existing systems and sessions.
 */
export function upsertSystemAndSession(
  config: SettingsConfiguration,
  doc: Rs5250Document,
  options?: UpsertOptions
): {
  configuration: SettingsConfiguration;
  system: SettingsSystem;
  sessionId?: string;
  changed: boolean;
} {
  const systems: SettingsSystem[] = config.systems.map((s) => ({
    ...s,
    endpoint: { ...s.endpoint },
  }));
  const sessions: unknown[] = [...config.sessions];
  let changed = false;

  let systemIndex = -1;
  if (doc.systemId !== undefined) {
    systemIndex = systems.findIndex((s) => s.id === doc.systemId);
  }
  if (systemIndex < 0) {
    const lowerHost = doc.host.toLowerCase();
    systemIndex = systems.findIndex(
      (s) =>
        s.endpoint.host.toLowerCase() === lowerHost &&
        s.endpoint.port === doc.port &&
        s.endpoint.security === doc.security
    );
  }

  let system: SettingsSystem;
  if (systemIndex >= 0) {
    const existing = systems[systemIndex]!;
    const updated: SettingsSystem = {
      ...existing,
      id: existing.id,
      label: doc.label,
      endpoint: {
        ...existing.endpoint,
        host: doc.host,
        port: doc.port,
        security: doc.security,
      },
    };
    if (doc.user !== undefined) updated.signon_user = doc.user;
    if (options?.autoSignon === true) updated.auto_signon = true;
    if (doc.ccsid !== undefined) updated.ccsid = doc.ccsid;
    if (doc.spoolCcsid !== undefined) updated.spool_ccsid = doc.spoolCcsid;
    if (doc.katakanaVariant !== undefined) updated.katakana_variant = doc.katakanaVariant;
    if (doc.ifsPath !== undefined) updated.ifs_path = doc.ifsPath;
    if (doc.sqlInitial !== undefined) updated.sql_initial = doc.sqlInitial;

    if (!jsonValuesEqual(existing, updated)) {
      systems[systemIndex] = updated;
      changed = true;
    }
    system = systems[systemIndex]!;
  } else {
    const usedIds = new Set(systems.map((s) => s.id));
    const id =
      doc.systemId ?? deriveIdentifier("vscode", [doc.host, String(doc.port), doc.security], usedIds);
    system = {
      id,
      label: doc.label,
      endpoint: {
        host: doc.host,
        port: doc.port,
        security: doc.security,
      },
      ...(doc.user !== undefined ? { signon_user: doc.user } : {}),
      ...(options?.autoSignon === true ? { auto_signon: true } : {}),
      ...(doc.ccsid !== undefined ? { ccsid: doc.ccsid } : {}),
      ...(doc.spoolCcsid !== undefined ? { spool_ccsid: doc.spoolCcsid } : {}),
      ...(doc.katakanaVariant !== undefined ? { katakana_variant: doc.katakanaVariant } : {}),
      ...(doc.ifsPath !== undefined ? { ifs_path: doc.ifsPath } : {}),
      ...(doc.sqlInitial !== undefined ? { sql_initial: doc.sqlInitial } : {}),
    };
    systems.push(system);
    changed = true;
  }

  let sessionId: string | undefined = doc.sessionId;
  const sessionKind = sessionKindForDocument(doc);
  if (sessionKind !== undefined) {
    const targetCcsid = doc.ccsid ?? null;
    const targetDevice = doc.deviceName ?? null;
    const parsedSessions = sessions.map(asSession);

    let sessionIndex = -1;
    if (doc.sessionId !== undefined) {
      sessionIndex = parsedSessions.findIndex((s) => s !== null && s.id === doc.sessionId);
    }
    if (sessionIndex < 0) {
      sessionIndex = parsedSessions.findIndex(
        (s) =>
          s !== null &&
          s.system === system.id &&
          s.kind === sessionKind &&
          (s.device ?? null) === targetDevice &&
          (s.ccsid ?? null) === targetCcsid
      );
    }

    const applyDisplayOptions = (
      base: Record<string, unknown> | undefined
    ): Record<string, unknown> | undefined => {
      if (sessionKind === "vt") {
        if (targetCcsid !== null || targetDevice !== null) {
          return {
            ...(isRecord(base) ? base : {}),
            protocol: "vt",
            host_profile: "ibm_i",
          };
        }
        return base;
      }
      if (sessionKind === "display") {
        const hasAny =
          doc.screenSize !== undefined ||
          doc.enhanced !== undefined ||
          doc.katakanaVariant !== undefined ||
          doc.deviceNameRetry !== undefined ||
          doc.associatedPrinter !== undefined;
        if (!hasAny) {
          return base;
        }
        const next: Record<string, unknown> =
          isRecord(base) && base.protocol === "tn5250" ? { ...base } : { protocol: "tn5250" };
        if (doc.screenSize !== undefined) {
          next.screen_size = doc.screenSize;
        }
        if (doc.enhanced !== undefined) {
          next.enhanced = doc.enhanced;
        }
        if (doc.katakanaVariant !== undefined) {
          next.katakana_variant = doc.katakanaVariant;
        }
        if (doc.deviceNameRetry !== undefined) {
          next.device_name_retry = doc.deviceNameRetry;
        }
        if (doc.associatedPrinter !== undefined && doc.associatedPrinter.trim() !== "") {
          next.associated_printer = { kind: "device", name: doc.associatedPrinter.trim() };
        }
        return next;
      }
      return base;
    };

    if (sessionIndex >= 0) {
      const existing = parsedSessions[sessionIndex]!;
      const updated: SettingsSession = {
        ...existing,
        id: existing.id,
        label: doc.label,
        system: system.id,
        kind: sessionKind,
        ccsid: targetCcsid,
        device: targetDevice,
      };
      if (existing.kind !== sessionKind) {
        delete updated.display_options;
        delete updated.printer_options;
      }
      const nextDisplayOpts = applyDisplayOptions(updated.display_options);
      if (nextDisplayOpts !== undefined) {
        updated.display_options = nextDisplayOpts;
      }
      if (doc.watermark !== undefined) {
        updated.watermark = doc.watermark;
      }
      if (
        existing.label !== updated.label ||
        existing.system !== updated.system ||
        existing.kind !== updated.kind ||
        (existing.ccsid ?? null) !== updated.ccsid ||
        (existing.device ?? null) !== updated.device ||
        !jsonValuesEqual(existing.display_options, updated.display_options) ||
        !jsonValuesEqual(existing.printer_options, updated.printer_options) ||
        !jsonValuesEqual(existing.watermark, updated.watermark)
      ) {
        sessions[sessionIndex] = updated;
        changed = true;
      }
      sessionId = updated.id;
    } else {
      const usedSessionIds = new Set(
        parsedSessions.filter((s): s is SettingsSession => s !== null).map((s) => s.id)
      );
      const id =
        doc.sessionId ??
        deriveIdentifier(
          "vscode",
          [system.id, sessionKind, doc.deviceName ?? "", doc.ccsid ? String(doc.ccsid) : ""],
          usedSessionIds
        );
      const nextDisplayOpts = applyDisplayOptions(undefined);
      const created: SettingsSession = {
        id,
        label: doc.label,
        system: system.id,
        kind: sessionKind,
        ccsid: targetCcsid,
        device: targetDevice,
        ...(nextDisplayOpts !== undefined ? { display_options: nextDisplayOpts } : {}),
        ...(doc.watermark !== undefined ? { watermark: doc.watermark } : {}),
      };
      sessions.push(created);
      sessionId = created.id;
      changed = true;
    }
  }

  return {
    configuration: { ...config, systems, sessions },
    system,
    sessionId,
    changed,
  };
}

/**
 * Idempotently sync a `.rs5250*` document's system/session into `rs5250-server`.
 * - When `decryptedPassword` is present: upserts both system and session in `shared` scope
 *   (with `signon_user` and `auto_signon: true`) and stores the credential via
 *   `PUT /api/settings/credentials/{id}`, without duplicating into `personal` scope.
 * - When `encryptedPassword` is absent: upserts in `personal` scope and deletes any previously
 *   stored credential via `DELETE /api/settings/credentials/{id}` (ignoring 404).
 * Never logs plaintext secrets.
 */
export async function syncDocumentToServer(
  port: number,
  doc: Rs5250Document,
  decryptedPassword?: string,
  log?: (message: string) => void
): Promise<SyncDocumentResult> {
  const client = new NativeServerClient(port, 5_000);
  const hasPassword = Boolean(decryptedPassword);
  const scope: SettingsScope = hasPassword ? "shared" : "personal";
  let result: { system: SettingsSystem; sessionId?: string } | undefined;

  for (let attempt = 0; attempt < 2; attempt += 1) {
    const current = await client.getSettings(scope);
    const merged = upsertSystemAndSession(current.configuration, doc, {
      autoSignon: hasPassword,
    });
    if (merged.changed) {
      try {
        await client.putSettings(current.version, merged.configuration, scope);
      } catch (err) {
        if (err instanceof NativeHttpError && err.status === 409 && attempt === 0) {
          continue;
        }
        throw err;
      }
    }
    result = { system: merged.system, sessionId: merged.sessionId };
    break;
  }

  const synced = result!;
  if (hasPassword) {
    try {
      await client.putCredential(synced.system.id, decryptedPassword!);
    } catch (err) {
      const status = err instanceof NativeHttpError ? `HTTP ${err.status}` : String(err);
      log?.(
        `Could not store decrypted credential for system ${synced.system.id} (${status})`
      );
    }
  } else if (!doc.encryptedPassword) {
    try {
      await client.deleteCredential(synced.system.id);
    } catch (err) {
      if (!(err instanceof NativeHttpError && err.status === 404)) {
        const status = err instanceof NativeHttpError ? `HTTP ${err.status}` : String(err);
        log?.(
          `Could not delete stored credential for system ${synced.system.id} (${status})`
        );
      }
    }
  }

  return {
    systemId: synced.system.id,
    sessionId: synced.sessionId,
    scope,
  };
}

/**
 * Build the loopback iframe initial path for legacy/inspection helpers.
 * Raw or encrypted passwords are NEVER placed in the URL query string.
 */
export function buildInitialPath(doc: Rs5250Document, scope?: SettingsScope): string {
  const params = new URLSearchParams();
  params.set("kind", doc.kind);
  if (doc.systemId !== undefined) params.set("systemId", doc.systemId);
  if (doc.sessionId !== undefined) params.set("sessionId", doc.sessionId);
  params.set("host", doc.host);
  params.set("port", String(doc.port));
  params.set("security", doc.security);
  params.set("label", doc.label);
  const protocol = doc.kind === "printer" ? "printer" : doc.protocol;
  if (protocol !== undefined) params.set("protocol", protocol);
  if (doc.deviceName !== undefined) params.set("deviceName", doc.deviceName);
  if (doc.ccsid !== undefined) params.set("ccsid", String(doc.ccsid));
  if (doc.user !== undefined) params.set("user", doc.user);
  if (scope === "shared") params.set("scope", "shared");
  return `/?${params.toString()}`;
}

/** Convert a native v1 `.rs5250*` document into a `ConnectPayload` for `embed.html`. */
function buildPayloadFromDocument(
  doc: Rs5250Document,
  title: string,
  secretCrypto: ExtensionSecretCrypto,
  includeSessionSecrets: boolean
): ConnectPayload {
  const app = appKindFromDocumentKind(doc.kind);
  const payload: ConnectPayload = {
    app,
    host: doc.host,
    title: doc.label || title,
    port: doc.port,
    tls: doc.security === "tls",
  };
  if (doc.ccsid !== undefined) payload.ccsid = doc.ccsid;
  if (doc.spoolCcsid !== undefined) payload.spoolCcsid = doc.spoolCcsid;
  if (doc.katakanaVariant !== undefined) payload.katakanaVariant = doc.katakanaVariant;
  if (doc.kind === "display") {
    payload.terminal = doc.protocol === "tn3270" ? "3270" : "5250";
  }
  if (doc.deviceName !== undefined) payload.deviceName = doc.deviceName;
  if (doc.screenSize !== undefined) payload.screenSize = doc.screenSize;
  if (doc.watermark !== undefined) payload.watermark = doc.watermark;
  for (const key of EMBED_CONNECTION_KEYS) {
    if (doc[key] !== undefined) Object.assign(payload, { [key]: doc[key] });
  }
  if (doc.user !== undefined && (includeSessionSecrets || isSessionApp(app))) {
    payload.user = doc.user;
  }
  if (includeSessionSecrets && isSessionApp(app) && doc.encryptedPassword) {
    try {
      payload.password = secretCrypto.decrypt(doc.encryptedPassword);
    } catch {
      // Keep payload usable for manual sign-on if stored ciphertext cannot be decrypted.
    }
  }
  return payload;
}

/** Build a new validated v1 `Rs5250Document` by merging `SettingsFormValues` onto an optional existing doc. */
function buildDocumentFromSettings(
  kind: Rs5250DocumentKind,
  title: string,
  values: SettingsFormValues,
  existing: Rs5250Document | undefined,
  secretCrypto: ExtensionSecretCrypto
): Rs5250Document {
  const host = values.host.trim();
  const security: Rs5250Security = values.tls ? "tls" : "plaintext";
  const port = values.port ?? defaultPortForKind(kind, security);
  const next: Rs5250Document = {
    version: 1,
    kind,
    label: existing?.label || title,
    host,
    port,
    security,
  };
  if (kind === "display") {
    next.protocol =
      values.terminal === "3270"
        ? "tn3270"
        : existing?.protocol === "vt"
          ? "vt"
          : "tn5250";
  }
  if (values.ccsid !== undefined) next.ccsid = values.ccsid;
  if (values.spoolCcsid !== undefined) next.spoolCcsid = values.spoolCcsid;
  if (values.katakanaVariant !== undefined) next.katakanaVariant = values.katakanaVariant;
  if (values.deviceName !== undefined && values.deviceName.trim() !== "") {
    next.deviceName = values.deviceName.trim();
  }
  if (values.screenSize !== undefined && kind === "display" && values.terminal !== "3270") {
    next.screenSize = values.screenSize;
  }
  if (values.watermark !== undefined) next.watermark = values.watermark;
  for (const key of EMBED_CONNECTION_KEYS) {
    if (values[key] !== undefined) {
      Object.assign(next, { [key]: values[key] });
    }
  }
  if (values.user !== undefined && values.user.trim() !== "") {
    next.user = values.user.trim();
  }
  if (values.password !== undefined && values.password.length > 0) {
    next.encryptedPassword = secretCrypto.encrypt(values.password);
  } else if (existing?.encryptedPassword) {
    next.encryptedPassword = existing.encryptedPassword;
  }
  if (existing?.systemId !== undefined) next.systemId = existing.systemId;
  if (existing?.sessionId !== undefined) next.sessionId = existing.sessionId;
  return parseDocument(JSON.stringify(next));
}

export class Rs5250EditorProvider {
  static readonly viewType = "rs5250.editor";

  constructor(private readonly deps: EditorProviderDeps) {}

  /** Open a `.rs5250*` document in a single-app `embed.html` Webview backed by `rs5250-server`. */
  async resolveCustomTextEditor(
    document: TextDocumentLike,
    webviewPanel: WebviewPanelLike
  ): Promise<Rs5250Document | undefined> {
    let docKind: Rs5250DocumentKind;
    try {
      docKind = kindFromFilename(document.uri.fsPath);
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      this.deps.log(`Unsupported rs5250 document (${document.uri.fsPath}): ${message}`);
      webviewPanel.webview.options = { enableScripts: false };
      webviewPanel.title = "Invalid rs5250 Document";
      webviewPanel.webview.html = buildErrorWebviewHtml(message);
      return undefined;
    }

    const appKind = appKindFromDocumentKind(docKind);
    const title = titleFromFilename(document.uri.fsPath);

    let disposed = false;
    let acquired = false;
    let released = false;
    let messageSub: DisposableLike | undefined;
    let changeSub: DisposableLike | undefined;
    let lastWritten: string | undefined;
    let queue: Promise<void> = Promise.resolve();

    const releaseOnce = () => {
      if (released) return;
      released = true;
      void this.deps.releaseService();
    };

    webviewPanel.onDidDispose(() => {
      disposed = true;
      messageSub?.dispose();
      messageSub = undefined;
      changeSub?.dispose();
      changeSub = undefined;
      if (acquired) {
        releaseOnce();
      }
    });

    let port: number;
    try {
      ({ port } = await this.deps.acquireService());
      acquired = true;
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      this.deps.log(`Failed to start rs5250-server: ${message}`);
      if (!disposed) {
        webviewPanel.webview.options = { enableScripts: false };
        webviewPanel.title = "rs5250 Error";
        webviewPanel.webview.html = buildErrorWebviewHtml(message, "Failed to start rs5250-server");
      }
      return undefined;
    }

    if (disposed) {
      releaseOnce();
      return undefined;
    }

    const embedPath = `/embed.html?app=${encodeURIComponent(appKind)}`;
    const localUrl = `http://127.0.0.1:${port}${embedPath}`;
    let externalUrl: string | undefined;
    if (this.deps.asExternalUri) {
      try {
        externalUrl = await this.deps.asExternalUri(localUrl);
      } catch (err) {
        const message = err instanceof Error ? err.message : String(err);
        this.deps.log(`asExternalUri fallback to loopback: ${message}`);
      }
    }

    if (disposed) {
      releaseOnce();
      return undefined;
    }

    const post = (msg: HostToWebviewMessage): void => {
      if (!disposed) {
        void webviewPanel.webview.postMessage?.(msg);
      }
    };

    const sendLoaded = (): void => {
      const raw = document.getText();
      if (raw.trim().length === 0) {
        post({ type: "loaded", payload: { app: appKind, host: "", title } });
        return;
      }
      try {
        const parsed = parseDocument(raw);
        post({
          type: "loaded",
          payload: buildPayloadFromDocument(parsed, title, this.deps.secretCrypto, false),
        });
      } catch (err) {
        const message = err instanceof Error ? err.message : String(err);
        this.deps.log(`Invalid rs5250 document (${document.uri.fsPath}): ${message}`);
        post({ type: "fileInvalid", message });
      }
    };

    const handleSave = async (values: SettingsFormValues): Promise<void> => {
      const raw = document.getText();
      let existing: Rs5250Document | undefined;
      if (raw.trim().length > 0) {
        try {
          existing = parseDocument(raw);
        } catch {
          existing = undefined;
        }
      }
      try {
        const nextDoc = buildDocumentFromSettings(
          docKind,
          title,
          values,
          existing,
          this.deps.secretCrypto
        );
        const serialized = serializeDocument(nextDoc);
        lastWritten = normalizeEol(serialized);
        if (this.deps.writeDocument) {
          await this.deps.writeDocument(document, serialized);
        }
        post({
          type: "saved",
          payload: buildPayloadFromDocument(nextDoc, title, this.deps.secretCrypto, false),
        });
      } catch (err) {
        lastWritten = undefined;
        const message = err instanceof Error ? err.message : String(err);
        this.deps.log(`Failed to save rs5250 document (${document.uri.fsPath}): ${message}`);
        post({ type: "saveError", message });
      }
    };

    const handleConnect = async (): Promise<void> => {
      const raw = document.getText();
      if (raw.trim().length === 0) {
        post({ type: "saveError", message: "ホストを入力して保存してください。" });
        return;
      }
      let parsed: Rs5250Document;
      try {
        parsed = parseDocument(raw);
      } catch (err) {
        const message = err instanceof Error ? err.message : String(err);
        post({ type: "fileInvalid", message });
        return;
      }

      let decryptedPassword: string | undefined;
      if (parsed.encryptedPassword) {
        try {
          decryptedPassword = this.deps.secretCrypto.decrypt(parsed.encryptedPassword);
        } catch (err) {
          const message = err instanceof Error ? err.message : String(err);
          this.deps.log(`Failed to decrypt password for ${parsed.label}: ${message}`);
        }
      }

      let synced: SyncDocumentResult | void;
      try {
        synced = this.deps.syncDocument
          ? await this.deps.syncDocument(port, parsed, decryptedPassword)
          : await syncDocumentToServer(port, parsed, decryptedPassword, this.deps.log);
      } catch (err) {
        const message = err instanceof Error ? err.message : String(err);
        this.deps.log(`Failed to sync rs5250 document to server: ${message}`);
        post({ type: "saveError", message: `接続設定を反映できません: ${message}` });
        return;
      }

      if (disposed) return;

      const scope: SettingsScope = synced?.scope ?? (decryptedPassword ? "shared" : "personal");
      const systemId = synced?.systemId ?? parsed.systemId;
      const sessionId = synced?.sessionId ?? parsed.sessionId;
      const payload = buildPayloadFromDocument(parsed, title, this.deps.secretCrypto, true);
      if (systemId) {
        payload.systemRef = `${scope}:${systemId}`;
      }
      if (isSessionApp(appKind) && sessionId) {
        payload.sessionRef = `${scope}:${sessionId}`;
      }
      post({ type: "connect", payload });
    };

    const handleMessage = async (msg: WebviewToHostMessage): Promise<void> => {
      if (disposed) return;
      if (msg.type === "ready") {
        sendLoaded();
      } else if (msg.type === "save") {
        if (!isSettingsFormValues(msg.payload)) {
          post({ type: "saveError", message: "保存内容の形式が不正です。" });
        } else {
          await handleSave(msg.payload);
        }
      } else if (msg.type === "connect") {
        await handleConnect();
      } else if (msg.type === "openExternal" && typeof msg.url === "string") {
        try {
          await this.deps.openExternal?.(msg.url);
        } catch {
          // Ignore invalid external URLs.
        }
      }
    };

    if (webviewPanel.webview.onDidReceiveMessage) {
      messageSub = webviewPanel.webview.onDidReceiveMessage((raw) => {
        if (!isRecord(raw) || typeof raw.type !== "string") return;
        const msg = raw as unknown as WebviewToHostMessage;
        queue = queue
          .then(() => handleMessage(msg))
          .catch((err) => {
            const message = err instanceof Error ? err.message : String(err);
            this.deps.log(`メッセージ処理に失敗: ${message}`);
          });
      });
    }

    if (this.deps.onDidChangeTextDocument) {
      changeSub = this.deps.onDidChangeTextDocument((event) => {
        if (disposed) return;
        if (event.document.uri.fsPath !== document.uri.fsPath) return;
        queue = queue
          .then(() => {
            if (disposed) return;
            const currentText = normalizeEol(event.document.getText());
            if (currentText === lastWritten) return;
            sendLoaded();
          })
          .catch(() => {});
      });
    }

    webviewPanel.webview.options = { enableScripts: true };
    webviewPanel.title = title;
    webviewPanel.webview.html = buildWebviewHtml({
      port,
      appKind,
      title,
      initialPath: embedPath,
      externalUrl,
    });
    this.deps.log(`Opened rs5250 single-app panel (${appKind}) on loopback port ${port}`);

    const initialRaw = document.getText();
    if (initialRaw.trim().length === 0) {
      return undefined;
    }
    try {
      return parseDocument(initialRaw);
    } catch {
      return undefined;
    }
  }

  /** Encrypt a plaintext password and return an updated serialized native document. */
  updateEncryptedPassword(doc: Rs5250Document, plaintextPassword: string): string {
    const encryptedPassword = this.deps.secretCrypto.encrypt(plaintextPassword);
    return serializeDocument({ ...doc, encryptedPassword });
  }
}
