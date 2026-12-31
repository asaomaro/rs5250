/**
 * Strict CSP Webview HTML shell hosting the single-app Vue UI (`ui/dist/embed.html`)
 * served by the native Rust `rs5250-server` over loopback or remote forwarded URI.
 * Relays `postMessage` frames between the VS Code extension host and `embed.html`.
 */

import { randomBytes } from "node:crypto";
import type { EmbedAppKind } from "./protocol.js";

function escapeHtml(value: string): string {
  return value
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;")
    .replaceAll("'", "&#39;");
}

export interface WebviewHtmlOptions {
  port: number;
  title: string;
  /** Single-app kind for `embed.html?app=...` (defaults to `"emulator"` when `initialPath` is omitted). */
  appKind?: EmbedAppKind;
  initialPath?: string;
  /** Optional externally-resolved URI (e.g. from `vscode.env.asExternalUri`) for Remote VS Code. */
  externalUrl?: string;
}

/** Generate a strict-CSP HTML shell embedding the single-app Vue UI (`embed.html`). */
export function buildWebviewHtml(options: WebviewHtmlOptions): string {
  let origin: string;
  let iframeSrc: string;

  if (options.externalUrl !== undefined) {
    let parsed: URL;
    try {
      parsed = new URL(options.externalUrl);
    } catch {
      throw new Error("Invalid external URI");
    }
    if (parsed.protocol !== "http:" && parsed.protocol !== "https:") {
      throw new Error("Unsupported external URI protocol");
    }
    origin = parsed.origin;
    iframeSrc = parsed.toString();
  } else {
    if (!Number.isInteger(options.port) || options.port < 1 || options.port > 65535) {
      throw new Error("Invalid loopback port");
    }
    origin = `http://127.0.0.1:${options.port}`;
    const defaultPath = `/embed.html?app=${encodeURIComponent(options.appKind ?? "emulator")}`;
    const path =
      options.initialPath && options.initialPath.startsWith("/")
        ? options.initialPath
        : defaultPath;
    iframeSrc = `${origin}${path}`;
  }

  const nonce = randomBytes(16).toString("base64");
  const safeTitle = escapeHtml(options.title);
  const safeSrc = escapeHtml(iframeSrc);
  const originJson = JSON.stringify(origin);

  return `<!DOCTYPE html>
<html lang="ja">
<head>
  <meta charset="UTF-8" />
  <meta http-equiv="Content-Security-Policy" content="default-src 'none'; frame-src ${origin}; style-src 'nonce-${nonce}'; script-src 'nonce-${nonce}';" />
  <meta name="viewport" content="width=device-width, initial-scale=1.0" />
  <title>${safeTitle}</title>
  <style nonce="${nonce}">
    html, body, iframe { margin: 0; padding: 0; width: 100%; height: 100%; border: 0; overflow: hidden; background: #111; }
    iframe { display: block; }
  </style>
</head>
<body>
  <iframe id="rs5250-frame" allow="local-fonts" src="${safeSrc}" sandbox="allow-scripts allow-same-origin allow-forms allow-downloads allow-modals allow-popups"></iframe>
  <script nonce="${nonce}">
    (function () {
      const vscode = acquireVsCodeApi();
      const iframe = document.getElementById("rs5250-frame");
      const targetOrigin = ${originJson};
      window.addEventListener("message", (event) => {
        if (iframe && event.source === iframe.contentWindow) {
          vscode.postMessage(event.data);
        } else if (iframe && iframe.contentWindow) {
          iframe.contentWindow.postMessage(event.data, targetOrigin);
        }
      });
    })();
  </script>
</body>
</html>`;
}

/** Generate a strict-CSP HTML error page when `rs5250-server` or the document cannot be opened. */
export function buildErrorWebviewHtml(message: string, title = "Invalid rs5250 Document"): string {
  const nonce = randomBytes(16).toString("base64");
  const safeTitle = escapeHtml(title);
  const safeMessage = escapeHtml(message);

  return `<!DOCTYPE html>
<html lang="ja">
<head>
  <meta charset="UTF-8" />
  <meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'nonce-${nonce}';" />
  <meta name="viewport" content="width=device-width, initial-scale=1.0" />
  <title>${safeTitle}</title>
  <style nonce="${nonce}">
    body { margin: 0; padding: 24px; font-family: system-ui, sans-serif; background: #1e1e1e; color: #f3f3f3; }
    h1 { margin: 0 0 12px; font-size: 18px; color: #f48771; }
    p { margin: 0; font-size: 14px; line-height: 1.5; white-space: pre-wrap; word-break: break-word; }
  </style>
</head>
<body>
  <h1>${safeTitle}</h1>
  <p>${safeMessage}</p>
</body>
</html>`;
}
