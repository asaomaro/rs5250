/**
 * Strict CSP Webview HTML hosting the existing built Vue UI (`ui/dist`)
 * served by the native Rust `ts5250-server` over loopback.
 * Does NOT reinvent terminal rendering or input logic.
 */

import { randomBytes } from "node:crypto";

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
  initialPath?: string;
}

/** Generate a strict-CSP HTML shell embedding the loopback Vue UI. */
export function buildWebviewHtml(options: WebviewHtmlOptions): string {
  if (!Number.isInteger(options.port) || options.port < 1 || options.port > 65535) {
    throw new Error("Invalid loopback port");
  }
  const origin = `http://127.0.0.1:${options.port}`;
  const path = options.initialPath && options.initialPath.startsWith("/") ? options.initialPath : "/";
  const iframeSrc = `${origin}${path}`;
  const nonce = randomBytes(16).toString("base64");
  const safeTitle = escapeHtml(options.title);
  const safeSrc = escapeHtml(iframeSrc);

  return `<!DOCTYPE html>
<html lang="ja">
<head>
  <meta charset="UTF-8" />
  <meta http-equiv="Content-Security-Policy" content="default-src 'none'; frame-src ${origin}; style-src 'nonce-${nonce}'; script-src 'nonce-${nonce}';" />
  <meta name="viewport" content="width=device-width, initial-scale=1.0" />
  <title>${safeTitle}</title>
  <style nonce="${nonce}">
    html, body, iframe { margin: 0; padding: 0; width: 100%; height: 100%; border: 0; overflow: hidden; background: #111; }
  </style>
</head>
<body>
  <iframe id="rs5250-frame" src="${safeSrc}" sandbox="allow-scripts allow-same-origin allow-forms allow-downloads allow-modals"></iframe>
</body>
</html>`;
}
