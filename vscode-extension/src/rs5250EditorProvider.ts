/**
 * Custom Editor provider binding `.rs5250*` documents to the native Rust
 * `ts5250-server` and existing Vue UI (`ui/dist`) inside a VS Code Webview.
 */

import { parseDocument, serializeDocument, type Rs5250Document } from "./schema.js";
import type { ExtensionSecretCrypto } from "./secretCrypto.js";
import { buildErrorWebviewHtml, buildWebviewHtml } from "./webviewHtml.js";

export interface EditorProviderDeps {
  secretCrypto: ExtensionSecretCrypto;
  acquireService: () => Promise<{ port: number }>;
  releaseService: () => Promise<void>;
  log: (message: string) => void;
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

/** Build the loopback iframe initial path with parsed `.rs5250*` document parameters. */
export function buildInitialPath(doc: Rs5250Document): string {
  const params = new URLSearchParams();
  params.set("kind", doc.kind);
  if (doc.systemId !== undefined) params.set("systemId", doc.systemId);
  if (doc.sessionId !== undefined) params.set("sessionId", doc.sessionId);
  params.set("host", doc.host);
  params.set("port", String(doc.port));
  if (doc.protocol !== undefined) params.set("protocol", doc.protocol);
  if (doc.deviceName !== undefined) params.set("deviceName", doc.deviceName);
  if (doc.ccsid !== undefined) params.set("ccsid", String(doc.ccsid));
  return `/?${params.toString()}`;
}

export class Rs5250EditorProvider {
  static readonly viewType = "rs5250.editor";

  constructor(private readonly deps: EditorProviderDeps) {}

  /** Open a `.rs5250*` document in a strict-CSP Webview backed by `ts5250-server` + `ui/dist`. */
  async resolveCustomTextEditor(
    document: TextDocumentLike,
    webviewPanel: WebviewPanelLike
  ): Promise<Rs5250Document | undefined> {
    let parsed: Rs5250Document;
    try {
      parsed = parseDocument(document.getText());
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
    const releaseOnce = () => {
      if (released) return;
      released = true;
      void this.deps.releaseService();
    };

    webviewPanel.onDidDispose(() => {
      disposed = true;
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

    webviewPanel.webview.options = { enableScripts: true };
    webviewPanel.title = parsed.label;
    webviewPanel.webview.html = buildWebviewHtml({
      port,
      title: parsed.label,
      initialPath: buildInitialPath(parsed),
    });
    this.deps.log(`Opened rs5250 panel (${parsed.kind}) on loopback port ${port}`);
    return parsed;
  }

  /** Encrypt a plaintext password and return an updated serialized native document. */
  updateEncryptedPassword(doc: Rs5250Document, plaintextPassword: string): string {
    const encryptedPassword = this.deps.secretCrypto.encrypt(plaintextPassword);
    return serializeDocument({ ...doc, encryptedPassword });
  }
}
