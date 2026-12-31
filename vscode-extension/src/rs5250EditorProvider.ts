/**
 * Custom Editor provider binding `.rs5250*` documents to the native Rust
 * `rs5250-server` and existing Vue UI (`ui/dist`) inside a VS Code Webview.
 */

import { basename, extname } from "node:path";
import {
  NativeHttpError,
  NativeServerClient,
  type SettingsConfiguration,
  type SettingsSession,
  type SettingsSystem,
} from "./nativeClient.js";
import { kindFromFilename, parseDocument, serializeDocument, type Rs5250Document, type Rs5250DocumentKind } from "./schema.js";
import type { ExtensionSecretCrypto } from "./secretCrypto.js";
import { buildErrorWebviewHtml, buildSetupWebviewHtml, buildWebviewHtml } from "./webviewHtml.js";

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
  /** Optional listener registration for external edits to open `.rs5250*` documents. */
  onDidChangeTextDocument?: (
    listener: (event: { document: TextDocumentLike }) => void
  ) => DisposableLike;
  /** Optional callback to persist updated document content (used by empty-file setup form). */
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
    if (doc.user !== undefined) {
      updated.signon_user = doc.user;
    }
    if (options?.autoSignon === true) {
      updated.auto_signon = true;
    }
    if (
      existing.label !== updated.label ||
      existing.endpoint.host !== updated.endpoint.host ||
      existing.endpoint.port !== updated.endpoint.port ||
      existing.endpoint.security !== updated.endpoint.security ||
      existing.signon_user !== updated.signon_user ||
      existing.auto_signon !== updated.auto_signon
    ) {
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
      if (sessionKind === "vt" && (targetCcsid !== null || targetDevice !== null)) {
        const existingVtOptions = isRecord(updated.display_options) ? updated.display_options : {};
        updated.display_options = {
          ...existingVtOptions,
          protocol: "vt",
          host_profile: "ibm_i",
        };
      }
      if (
        existing.label !== updated.label ||
        existing.system !== updated.system ||
        existing.kind !== updated.kind ||
        (existing.ccsid ?? null) !== updated.ccsid ||
        (existing.device ?? null) !== updated.device ||
        !jsonValuesEqual(existing.display_options, updated.display_options) ||
        !jsonValuesEqual(existing.printer_options, updated.printer_options)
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
      const created: SettingsSession = {
        id,
        label: doc.label,
        system: system.id,
        kind: sessionKind,
        ccsid: targetCcsid,
        device: targetDevice,
        ...(sessionKind === "vt" && (targetCcsid !== null || targetDevice !== null)
          ? { display_options: { protocol: "vt", host_profile: "ibm_i" } }
          : {}),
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
 * Build the loopback iframe initial path with parsed `.rs5250*` document parameters.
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

export class Rs5250EditorProvider {
  static readonly viewType = "rs5250.editor";

  constructor(private readonly deps: EditorProviderDeps) {}

  /** Open a `.rs5250*` document in a strict-CSP Webview backed by `rs5250-server` + `ui/dist`. */
  async resolveCustomTextEditor(
    document: TextDocumentLike,
    webviewPanel: WebviewPanelLike
  ): Promise<Rs5250Document | undefined> {
    const initialText = document.getText();
    const isInitiallyEmpty = initialText.trim().length === 0;
    let initialParsed: Rs5250Document | undefined;
    let setupKind: Rs5250DocumentKind | undefined;

    if (isInitiallyEmpty) {
      try {
        setupKind = kindFromFilename(document.uri.fsPath);
      } catch (err) {
        const message = err instanceof Error ? err.message : String(err);
        this.deps.log(`Invalid rs5250 document (${document.uri.fsPath}): ${message}`);
        webviewPanel.webview.options = { enableScripts: false };
        webviewPanel.title = "Invalid rs5250 Document";
        webviewPanel.webview.html = buildErrorWebviewHtml(message);
        return undefined;
      }
    } else {
      try {
        initialParsed = parseDocument(initialText);
      } catch (err) {
        const message = err instanceof Error ? err.message : String(err);
        this.deps.log(`Invalid rs5250 document (${document.uri.fsPath}): ${message}`);
        webviewPanel.webview.options = { enableScripts: false };
        webviewPanel.title = "Invalid rs5250 Document";
        webviewPanel.webview.html = buildErrorWebviewHtml(message);
        return undefined;
      }
    }

    let disposed = false;
    let acquired = false;
    let released = false;
    let servicePort: number | undefined;
    let acquiringPromise: Promise<number | undefined> | undefined;
    let changeSubscription: DisposableLike | undefined;
    let messageSubscription: DisposableLike | undefined;
    let updateGeneration = 0;
    const normalizeEol = (text: string): string => text.replace(/\r\n/g, "\n");
    let lastAppliedText = normalizeEol(initialText);
    let inSetupMode = isInitiallyEmpty;

    const releaseOnce = () => {
      if (released) return;
      released = true;
      void this.deps.releaseService();
    };

    const ensureService = async (): Promise<number | undefined> => {
      if (servicePort !== undefined) return servicePort;
      if (!acquiringPromise) {
        acquiringPromise = (async () => {
          const { port } = await this.deps.acquireService();
          acquired = true;
          if (disposed) {
            releaseOnce();
            return undefined;
          }
          servicePort = port;
          return port;
        })();
      }
      try {
        return await acquiringPromise;
      } catch (err) {
        acquiringPromise = undefined;
        throw err;
      }
    };

    webviewPanel.onDidDispose(() => {
      disposed = true;
      changeSubscription?.dispose();
      changeSubscription = undefined;
      messageSubscription?.dispose();
      messageSubscription = undefined;
      if (acquired) {
        releaseOnce();
      }
    });

    const applyDocument = async (
      rawText: string,
      preParsed?: Rs5250Document
    ): Promise<Rs5250Document | undefined> => {
      const generation = ++updateGeneration;
      let parsed: Rs5250Document;
      if (preParsed) {
        parsed = preParsed;
      } else {
        try {
          parsed = parseDocument(rawText);
        } catch (err) {
          if (disposed || generation !== updateGeneration) return undefined;
          const message = err instanceof Error ? err.message : String(err);
          this.deps.log(`Invalid rs5250 document (${document.uri.fsPath}): ${message}`);
          webviewPanel.webview.options = { enableScripts: false };
          webviewPanel.title = "Invalid rs5250 Document";
          webviewPanel.webview.html = buildErrorWebviewHtml(message);
          return undefined;
        }
      }

      const port = await ensureService();
      if (port === undefined || disposed || generation !== updateGeneration) {
        return undefined;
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

      let synced: SyncDocumentResult | void = undefined;
      try {
        synced = this.deps.syncDocument
          ? await this.deps.syncDocument(port, parsed, decryptedPassword)
          : await syncDocumentToServer(port, parsed, decryptedPassword, this.deps.log);
      } catch (err) {
        const message = err instanceof Error ? err.message : String(err);
        this.deps.log(`Failed to sync rs5250 document to server: ${message}`);
      }

      if (disposed || generation !== updateGeneration) {
        return undefined;
      }

      const effectiveDoc: Rs5250Document = {
        ...parsed,
        systemId: parsed.systemId ?? synced?.systemId,
        sessionId: parsed.sessionId ?? synced?.sessionId,
      };
      const effectiveScope: SettingsScope | undefined =
        synced?.scope ?? (decryptedPassword ? "shared" : undefined);
      const initialPath = buildInitialPath(effectiveDoc, effectiveScope);
      const localUrl = `http://127.0.0.1:${port}${initialPath}`;
      let externalUrl: string | undefined;
      if (this.deps.asExternalUri) {
        try {
          externalUrl = await this.deps.asExternalUri(localUrl);
        } catch (err) {
          const message = err instanceof Error ? err.message : String(err);
          this.deps.log(`asExternalUri fallback to loopback: ${message}`);
        }
      }

      if (disposed || generation !== updateGeneration) {
        return undefined;
      }

      inSetupMode = false;
      messageSubscription?.dispose();
      messageSubscription = undefined;

      webviewPanel.webview.options = { enableScripts: true };
      webviewPanel.title = parsed.label;
      webviewPanel.webview.html = buildWebviewHtml({
        port,
        title: parsed.label,
        initialPath,
        externalUrl,
      });
      this.deps.log(`Opened rs5250 panel (${parsed.kind}) on loopback port ${port}`);
      return parsed;
    };

    if (this.deps.onDidChangeTextDocument) {
      changeSubscription = this.deps.onDidChangeTextDocument((event) => {
        if (disposed) return;
        if (event.document.uri.fsPath !== document.uri.fsPath) return;
        const nextText = event.document.getText();
        const normalizedNext = normalizeEol(nextText);
        if (normalizedNext === lastAppliedText) return;
        if (inSetupMode && nextText.trim().length === 0) return;
        lastAppliedText = normalizedNext;
        void applyDocument(nextText);
      });
    }

    if (isInitiallyEmpty && setupKind) {
      const fileName = basename(document.uri.fsPath);
      const ext = extname(fileName);
      const stem = ext ? fileName.slice(0, -ext.length) : fileName;
      const defaultLabel = stem.trim() || "New Connection";

      webviewPanel.webview.options = { enableScripts: true };
      webviewPanel.title = `${defaultLabel} (Setup)`;
      webviewPanel.webview.html = buildSetupWebviewHtml({
        kind: setupKind,
        defaultLabel,
        fileName,
      });
      this.deps.log(`Opened rs5250 setup form (${setupKind}) for empty file ${document.uri.fsPath}`);

      if (webviewPanel.webview.onDidReceiveMessage) {
        let submitting = false;
        messageSubscription = webviewPanel.webview.onDidReceiveMessage((rawMessage) => {
          if (disposed || !inSetupMode || submitting) return;
          if (!isRecord(rawMessage) || rawMessage.type !== "saveSetup") return;
          submitting = true;

          void (async () => {
            const previousText = lastAppliedText;
            try {
              if (!isRecord(rawMessage.doc)) {
                throw new Error("Invalid setup payload");
              }
              const candidate: Record<string, unknown> = {
                ...rawMessage.doc,
                version: 1,
                kind: setupKind,
              };
              delete candidate.encryptedPassword;

              let validated = parseDocument(JSON.stringify(candidate));
              if (typeof rawMessage.password === "string" && rawMessage.password.length > 0) {
                const encryptedPassword = this.deps.secretCrypto.encrypt(rawMessage.password);
                validated = parseDocument(JSON.stringify({ ...validated, encryptedPassword }));
              }
              const serialized = serializeDocument(validated);
              lastAppliedText = serialized;

              if (this.deps.writeDocument) {
                await this.deps.writeDocument(document, serialized);
              }
              await applyDocument(serialized, validated);
            } catch (err) {
              lastAppliedText = previousText;
              const message = err instanceof Error ? err.message : String(err);
              this.deps.log(`Failed to save rs5250 setup (${document.uri.fsPath}): ${message}`);
              if (!disposed) {
                void webviewPanel.webview.postMessage?.({ type: "setupError", message });
              }
            } finally {
              submitting = false;
            }
          })();
        });
      }

      return undefined;
    }

    const port = await ensureService();
    if (port === undefined) {
      return undefined;
    }

    return await applyDocument(initialText, initialParsed);
  }

  /** Encrypt a plaintext password and return an updated serialized native document. */
  updateEncryptedPassword(doc: Rs5250Document, plaintextPassword: string): string {
    const encryptedPassword = this.deps.secretCrypto.encrypt(plaintextPassword);
    return serializeDocument({ ...doc, encryptedPassword });
  }
}
