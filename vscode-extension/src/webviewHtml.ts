/**
 * Strict CSP Webview HTML hosting the existing built Vue UI (`ui/dist`)
 * served by the native Rust `rs5250-server` over loopback or remote forwarded URI.
 * Does NOT reinvent terminal rendering or input logic.
 */

import { randomBytes } from "node:crypto";
import type { Rs5250DocumentKind } from "./schema.js";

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
  /** Optional externally-resolved URI (e.g. from `vscode.env.asExternalUri`) for Remote VS Code. */
  externalUrl?: string;
}

/** Generate a strict-CSP HTML shell embedding the loopback or forwarded Vue UI. */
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
    const path = options.initialPath && options.initialPath.startsWith("/") ? options.initialPath : "/";
    iframeSrc = `${origin}${path}`;
  }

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
    iframe { display: block; }
  </style>
</head>
<body>
  <iframe id="rs5250-frame" allow="local-fonts" src="${safeSrc}" sandbox="allow-scripts allow-same-origin allow-forms allow-downloads allow-modals allow-popups"></iframe>
</body>
</html>`;
}

/** Generate a strict-CSP HTML error page when a `.rs5250*` document cannot be parsed. */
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

export interface SetupWebviewHtmlOptions {
  kind: Rs5250DocumentKind;
  defaultLabel: string;
  fileName: string;
}

const KIND_DESCRIPTIONS: Record<Rs5250DocumentKind, string> = {
  display: "Display Terminal (.rs5250emu)",
  printer: "Printer Session (.rs5250prt)",
  spool: "Spool Viewer (.rs5250spl)",
  sql: "SQL Workbench (.rs5250sql)",
  ifs: "IFS Browser (.rs5250ifs)",
};

/** Generate a strict-CSP setup form HTML when opening an empty `.rs5250*` file. */
export function buildSetupWebviewHtml(options: SetupWebviewHtmlOptions): string {
  const nonce = randomBytes(16).toString("base64");
  const isHostService =
    options.kind === "spool" || options.kind === "sql" || options.kind === "ifs";
  const defaultTlsPort = isHostService ? 9476 : 992;
  const defaultPlainPort = isHostService ? 9470 : 23;
  const showProtocol = options.kind === "display";
  const showDeviceAndCcsid = options.kind === "display" || options.kind === "printer";

  const safeTitle = escapeHtml(`${options.defaultLabel} — rs5250 接続設定`);
  const safeFileName = escapeHtml(options.fileName);
  const safeKindDesc = escapeHtml(KIND_DESCRIPTIONS[options.kind]);
  const safeLabel = escapeHtml(options.defaultLabel);
  const safeKindJson = JSON.stringify(options.kind);

  return `<!DOCTYPE html>
<html lang="ja">
<head>
  <meta charset="UTF-8" />
  <meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'nonce-${nonce}'; script-src 'nonce-${nonce}';" />
  <meta name="viewport" content="width=device-width, initial-scale=1.0" />
  <title>${safeTitle}</title>
  <style nonce="${nonce}">
    :root { color-scheme: dark light; }
    * { box-sizing: border-box; }
    body {
      margin: 0;
      padding: 28px 20px;
      font-family: var(--vscode-font-family, system-ui, -apple-system, sans-serif);
      font-size: var(--vscode-font-size, 13px);
      background: var(--vscode-editor-background, #1e1e1e);
      color: var(--vscode-editor-foreground, #e0e0e0);
    }
    .card {
      max-width: 520px;
      margin: 0 auto;
      padding: 24px;
      border-radius: 8px;
      border: 1px solid var(--vscode-panel-border, #3c3c3c);
      background: var(--vscode-sideBar-background, #252526);
    }
    h1 {
      margin: 0 0 6px;
      font-size: 18px;
      font-weight: 600;
    }
    .subtitle {
      margin: 0 0 20px;
      font-size: 12px;
      color: var(--vscode-descriptionForeground, #a0a0a0);
    }
    .badge {
      display: inline-block;
      margin-left: 6px;
      padding: 2px 8px;
      border-radius: 10px;
      font-size: 11px;
      background: var(--vscode-badge-background, #4d4d4d);
      color: var(--vscode-badge-foreground, #ffffff);
    }
    .field {
      margin-bottom: 14px;
    }
    .row {
      display: grid;
      grid-template-columns: 1fr 140px;
      gap: 12px;
    }
    label {
      display: block;
      margin-bottom: 4px;
      font-size: 12px;
      font-weight: 500;
    }
    .req { color: var(--vscode-errorForeground, #f48771); }
    input, select {
      width: 100%;
      padding: 6px 8px;
      border-radius: 4px;
      border: 1px solid var(--vscode-input-border, #3c3c3c);
      background: var(--vscode-input-background, #2d2d2d);
      color: var(--vscode-input-foreground, #f3f3f3);
      font: inherit;
    }
    input:focus, select:focus {
      outline: 1px solid var(--vscode-focusBorder, #007fd4);
      border-color: var(--vscode-focusBorder, #007fd4);
    }
    .hint {
      margin-top: 4px;
      font-size: 11px;
      color: var(--vscode-descriptionForeground, #999);
    }
    .error {
      margin: 0 0 14px;
      padding: 8px 10px;
      border-radius: 4px;
      border: 1px solid var(--vscode-inputValidation-errorBorder, #be1100);
      background: var(--vscode-inputValidation-errorBackground, #5a1d1d);
      color: var(--vscode-errorForeground, #f48771);
      font-size: 12px;
      white-space: pre-wrap;
      word-break: break-word;
    }
    .actions {
      margin-top: 20px;
      display: flex;
      justify-content: flex-end;
      gap: 8px;
    }
    button {
      padding: 7px 16px;
      border: 0;
      border-radius: 4px;
      font: inherit;
      font-weight: 500;
      cursor: pointer;
      background: var(--vscode-button-background, #0e639c);
      color: var(--vscode-button-foreground, #ffffff);
    }
    button:hover:not(:disabled) {
      background: var(--vscode-button-hoverBackground, #1177bb);
    }
    button:disabled {
      opacity: 0.6;
      cursor: default;
    }
  </style>
</head>
<body>
  <div class="card">
    <h1>rs5250 接続設定</h1>
    <p class="subtitle">${safeFileName}<span class="badge">${safeKindDesc}</span></p>
    <div id="error-box" class="error" role="alert" hidden></div>
    <form id="setup-form">
      <div class="field">
        <label for="label">接続名 (label) <span class="req">*</span></label>
        <input id="label" name="label" type="text" required maxlength="128" value="${safeLabel}" />
      </div>
      <div class="row">
        <div class="field">
          <label for="host">ホスト (host) <span class="req">*</span></label>
          <input id="host" name="host" type="text" required maxlength="253" placeholder="pub400.com" autofocus />
        </div>
        <div class="field">
          <label for="port">ポート (port) <span class="req">*</span></label>
          <input id="port" name="port" type="number" required min="1" max="65535" value="${defaultTlsPort}" />
        </div>
      </div>
      <div class="row">
        <div class="field">
          <label for="security">通信方式 (security)</label>
          <select id="security" name="security">
            <option value="tls" selected>TLS (暗号化)</option>
            <option value="plaintext">Plaintext (平文)</option>
          </select>
        </div>
        ${
          showProtocol
            ? `<div class="field">
          <label for="protocol">プロトコル</label>
          <select id="protocol" name="protocol">
            <option value="tn5250" selected>TN5250</option>
            <option value="tn3270">TN3270</option>
            <option value="vt">VT</option>
          </select>
        </div>`
            : `<div></div>`
        }
      </div>
      ${
        showDeviceAndCcsid
          ? `<div class="row">
        <div class="field">
          <label for="deviceName">装置名 (deviceName・任意)</label>
          <input id="deviceName" name="deviceName" type="text" maxlength="10" placeholder="例: DSP01" />
        </div>
        <div class="field">
          <label for="ccsid">CCSID (任意)</label>
          <input id="ccsid" name="ccsid" type="number" min="1" max="65534" placeholder="930" />
        </div>
      </div>`
          : ""
      }
      <div class="row">
        <div class="field">
          <label for="user">ユーザー (user・任意)</label>
          <input id="user" name="user" type="text" maxlength="10" placeholder="例: QUSER" />
        </div>
        <div class="field">
          <label for="password">パスワード (任意)</label>
          <input id="password" name="password" type="password" autocomplete="off" />
        </div>
      </div>
      <div class="hint">パスワードを入力した場合、VS Code SecretStorage の鍵で暗号化してファイルへ保存されます（平文では保存されません）。</div>
      <div class="actions">
        <button id="submit-btn" type="submit">保存して接続</button>
      </div>
    </form>
  </div>
  <script nonce="${nonce}">
    (function () {
      const vscode = acquireVsCodeApi();
      const kind = ${safeKindJson};
      const defaultTlsPort = ${defaultTlsPort};
      const defaultPlainPort = ${defaultPlainPort};
      const form = document.getElementById("setup-form");
      const securityEl = document.getElementById("security");
      const portEl = document.getElementById("port");
      const errorBox = document.getElementById("error-box");
      const submitBtn = document.getElementById("submit-btn");

      securityEl.addEventListener("change", () => {
        const current = Number(portEl.value);
        if (securityEl.value === "tls" && current === defaultPlainPort) {
          portEl.value = String(defaultTlsPort);
        } else if (securityEl.value === "plaintext" && current === defaultTlsPort) {
          portEl.value = String(defaultPlainPort);
        }
      });

      window.addEventListener("message", (event) => {
        const msg = event.data;
        if (msg && msg.type === "setupError") {
          errorBox.textContent = String(msg.message || "設定の保存に失敗しました");
          errorBox.hidden = false;
          submitBtn.disabled = false;
        }
      });

      form.addEventListener("submit", (event) => {
        event.preventDefault();
        errorBox.hidden = true;
        errorBox.textContent = "";

        const label = document.getElementById("label").value.trim();
        const host = document.getElementById("host").value.trim();
        const port = Number(portEl.value);
        const security = securityEl.value;
        const protocolEl = document.getElementById("protocol");
        const deviceEl = document.getElementById("deviceName");
        const ccsidEl = document.getElementById("ccsid");
        const userEl = document.getElementById("user");
        const passwordEl = document.getElementById("password");

        const doc = { version: 1, kind, label, host, port, security };
        if (protocolEl && protocolEl.value) {
          doc.protocol = protocolEl.value;
        }
        if (deviceEl && deviceEl.value.trim()) {
          doc.deviceName = deviceEl.value.trim();
        }
        if (ccsidEl && ccsidEl.value.trim()) {
          doc.ccsid = Number(ccsidEl.value.trim());
        }
        if (userEl && userEl.value.trim()) {
          doc.user = userEl.value.trim();
        }
        const password = passwordEl && passwordEl.value ? passwordEl.value : undefined;

        submitBtn.disabled = true;
        vscode.postMessage({ type: "saveSetup", doc, password });
      });
    })();
  </script>
</body>
</html>`;
}
