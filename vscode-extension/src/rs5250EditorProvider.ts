/**
 * Custom Editor provider binding `.rs5250*` documents to the native Rust
 * `rs5250-server` and existing Vue UI (`ui/dist`) inside a VS Code Webview.
 */

import {
  NativeHttpError,
  NativeServerClient,
  type SettingsConfiguration,
  type SettingsSystem,
} from "./nativeClient.js";
import { parseDocument, serializeDocument, type Rs5250Document } from "./schema.js";
import type { ExtensionSecretCrypto } from "./secretCrypto.js";
import { buildErrorWebviewHtml, buildWebviewHtml } from "./webviewHtml.js";

export interface SyncDocumentResult {
  systemId: string;
  sessionId?: string;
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
  /** Optional override for syncing document settings/credentials to `rs5250-server`. */
  syncDocument?: (
    port: number,
    doc: Rs5250Document,
    decryptedPassword?: string
  ) => Promise<SyncDocumentResult | void>;
}

interface NativeSettingsSession {
  id: string;
  label: string;
  system: string;
  kind: "display" | "tn3270" | "vt" | "printer";
  ccsid: number | null;
  device: string | null;
  display_options?: Record<string, unknown>;
  printer_options?: Record<string, unknown>;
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

function asSession(value: unknown): NativeSettingsSession | null {
  if (!isRecord(value)) return null;
  if (
    typeof value.id !== "string" ||
    typeof value.label !== "string" ||
    typeof value.system !== "string" ||
    typeof value.kind !== "string"
  ) {
    return null;
  }
  return value as unknown as NativeSettingsSession;
}

function upsertSystemAndSession(
  config: SettingsConfiguration,
  doc: Rs5250Document
): {
  configuration: SettingsConfiguration;
  system: SettingsSystem;
  sessionId?: string;
  changed: boolean;
} {
  const systems: SettingsSystem[] = config.systems.map((s) => ({
    id: s.id,
    label: s.label,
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
      id: existing.id,
      label: doc.label,
      endpoint: {
        host: doc.host,
        port: doc.port,
        security: doc.security,
      },
    };
    if (
      existing.label !== updated.label ||
      existing.endpoint.host !== updated.endpoint.host ||
      existing.endpoint.port !== updated.endpoint.port ||
      existing.endpoint.security !== updated.endpoint.security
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
      const updated: NativeSettingsSession = {
        id: existing.id,
        label: doc.label,
        system: system.id,
        kind: sessionKind,
        ccsid: targetCcsid,
        device: targetDevice,
        ...(existing.display_options !== undefined
          ? { display_options: existing.display_options }
          : {}),
        ...(existing.printer_options !== undefined
          ? { printer_options: existing.printer_options }
          : {}),
      };
      if (
        existing.label !== updated.label ||
        existing.system !== updated.system ||
        existing.kind !== updated.kind ||
        (existing.ccsid ?? null) !== updated.ccsid ||
        (existing.device ?? null) !== updated.device
      ) {
        sessions[sessionIndex] = updated;
        changed = true;
      }
      sessionId = updated.id;
    } else {
      const usedSessionIds = new Set(
        parsedSessions.filter((s): s is NativeSettingsSession => s !== null).map((s) => s.id)
      );
      const id =
        doc.sessionId ??
        deriveIdentifier(
          "vscode",
          [system.id, sessionKind, doc.deviceName ?? "", doc.ccsid ? String(doc.ccsid) : ""],
          usedSessionIds
        );
      const created: NativeSettingsSession = {
        id,
        label: doc.label,
        system: system.id,
        kind: sessionKind,
        ccsid: targetCcsid,
        device: targetDevice,
      };
      sessions.push(created);
      sessionId = created.id;
      changed = true;
    }
  }

  return {
    configuration: { systems, sessions },
    system,
    sessionId,
    changed,
  };
}

async function syncSharedCredential(
  port: number,
  system: SettingsSystem,
  decryptedPassword: string,
  log?: (message: string) => void
): Promise<void> {
  const origin = `http://127.0.0.1:${port}`;
  const jsonHeaders = {
    Origin: origin,
    "Content-Type": "application/json",
  };

  // Shared credentials require the system to exist in the shared settings scope.
  for (let attempt = 0; attempt < 2; attempt += 1) {
    const getRes = await fetch(`${origin}/api/settings?scope=shared`, {
      method: "GET",
      headers: { Origin: origin },
      signal: AbortSignal.timeout(5_000),
    });
    if (!getRes.ok) {
      log?.(`Skipping shared credential sync: GET /api/settings?scope=shared returned HTTP ${getRes.status}`);
      return;
    }
    const snapshot = (await getRes.json()) as {
      version: string;
      configuration: SettingsConfiguration;
    };
    const existing = snapshot.configuration.systems.find((s) => s.id === system.id);
    const needsPut =
      !existing ||
      existing.label !== system.label ||
      existing.endpoint.host !== system.endpoint.host ||
      existing.endpoint.port !== system.endpoint.port ||
      existing.endpoint.security !== system.endpoint.security;
    if (!needsPut) break;

    const systems = snapshot.configuration.systems.filter((s) => s.id !== system.id);
    systems.push(system);
    const putRes = await fetch(`${origin}/api/settings?scope=shared`, {
      method: "PUT",
      headers: jsonHeaders,
      body: JSON.stringify({
        version: snapshot.version,
        configuration: {
          systems,
          sessions: snapshot.configuration.sessions,
        },
      }),
      signal: AbortSignal.timeout(5_000),
    });
    if (putRes.status === 409 && attempt === 0) {
      continue;
    }
    if (!putRes.ok) {
      log?.(`Skipping shared credential sync: PUT /api/settings?scope=shared returned HTTP ${putRes.status}`);
      return;
    }
    break;
  }

  const credRes = await fetch(
    `${origin}/api/settings/credentials/${encodeURIComponent(system.id)}`,
    {
      method: "PUT",
      headers: jsonHeaders,
      body: JSON.stringify({ kind: "password", password: decryptedPassword }),
      signal: AbortSignal.timeout(5_000),
    }
  );
  if (!credRes.ok) {
    log?.(
      `Could not store decrypted credential for system ${system.id} (HTTP ${credRes.status})`
    );
  }
}

/**
 * Idempotently sync a `.rs5250*` document's system/session into `rs5250-server` personal settings,
 * and persist decrypted credentials when available. Never logs plaintext secrets.
 */
export async function syncDocumentToServer(
  port: number,
  doc: Rs5250Document,
  decryptedPassword?: string,
  log?: (message: string) => void
): Promise<SyncDocumentResult> {
  const client = new NativeServerClient(port, 5_000);
  let result: { system: SettingsSystem; sessionId?: string } | undefined;

  for (let attempt = 0; attempt < 2; attempt += 1) {
    const current = await client.getSettings();
    const merged = upsertSystemAndSession(current.configuration, doc);
    if (merged.changed) {
      try {
        await client.putSettings(current.version, merged.configuration);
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
  if (decryptedPassword) {
    await syncSharedCredential(port, synced.system, decryptedPassword, log);
  }
  return {
    systemId: synced.system.id,
    sessionId: synced.sessionId,
  };
}

/**
 * Build the loopback iframe initial path with parsed `.rs5250*` document parameters.
 * Raw or encrypted passwords are NEVER placed in the URL query string.
 */
export function buildInitialPath(doc: Rs5250Document): string {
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
    let initialParsed: Rs5250Document;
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

    let disposed = false;
    let acquired = false;
    let released = false;
    let changeSubscription: DisposableLike | undefined;
    let updateGeneration = 0;
    let lastAppliedText = initialText;

    const releaseOnce = () => {
      if (released) return;
      released = true;
      void this.deps.releaseService();
    };

    webviewPanel.onDidDispose(() => {
      disposed = true;
      changeSubscription?.dispose();
      changeSubscription = undefined;
      if (acquired) {
        releaseOnce();
      }
    });

    const { port } = await this.deps.acquireService();
    acquired = true;
    if (disposed) {
      releaseOnce();
      return undefined;
    }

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
      const initialPath = buildInitialPath(effectiveDoc);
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
        if (nextText === lastAppliedText) return;
        lastAppliedText = nextText;
        void applyDocument(nextText);
      });
    }

    return await applyDocument(initialText, initialParsed);
  }

  /** Encrypt a plaintext password and return an updated serialized native document. */
  updateEncryptedPassword(doc: Rs5250Document, plaintextPassword: string): string {
    const encryptedPassword = this.deps.secretCrypto.encrypt(plaintextPassword);
    return serializeDocument({ ...doc, encryptedPassword });
  }
}
