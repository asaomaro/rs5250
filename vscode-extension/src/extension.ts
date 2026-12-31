/**
 * VS Code extension entrypoint for native Rust `rs5250-server` + existing Vue `ui/dist`.
 * Zero Node.js server or bundled Node.js runtime is used.
 */

import * as vscode from "vscode";
import { randomBytes, randomUUID } from "node:crypto";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { ServiceManager } from "./serviceManager.js";
import { ExtensionSecretCrypto } from "./secretCrypto.js";
import { createRefCountedService, Rs5250EditorProvider } from "./rs5250EditorProvider.js";
import {
  parseDocument,
  serializeDocument,
  type Rs5250Document,
  type Rs5250DocumentKind,
  type Rs5250Protocol,
  type Rs5250Security,
} from "./schema.js";
import { resolveNativePaths } from "./paths.js";

export { resolveNativePaths };

const HEARTBEAT_INTERVAL_MS = 30_000;

interface KindPickItem extends vscode.QuickPickItem {
  kind: Rs5250DocumentKind;
  ext: string;
  filterName: string;
}

interface ProtocolPickItem extends vscode.QuickPickItem {
  protocol: Rs5250Protocol;
}

interface SecurityPickItem extends vscode.QuickPickItem {
  security: Rs5250Security;
}

const KIND_ITEMS: readonly KindPickItem[] = [
  {
    label: "Display Terminal",
    description: ".rs5250emu",
    detail: "TN5250 / TN3270 / VT interactive display session",
    kind: "display",
    ext: "rs5250emu",
    filterName: "rs5250 Display",
  },
  {
    label: "Printer Session",
    description: ".rs5250prt",
    detail: "TN5250E virtual printer session",
    kind: "printer",
    ext: "rs5250prt",
    filterName: "rs5250 Printer",
  },
  {
    label: "Spool Viewer",
    description: ".rs5250spl",
    detail: "IBM i spool file browser and viewer",
    kind: "spool",
    ext: "rs5250spl",
    filterName: "rs5250 Spool",
  },
  {
    label: "SQL Workbench",
    description: ".rs5250sql",
    detail: "IBM i Db2 SQL query workbench",
    kind: "sql",
    ext: "rs5250sql",
    filterName: "rs5250 SQL",
  },
  {
    label: "IFS Browser",
    description: ".rs5250ifs",
    detail: "IBM i Integrated File System browser",
    kind: "ifs",
    ext: "rs5250ifs",
    filterName: "rs5250 IFS",
  },
];

const PROTOCOL_ITEMS: readonly ProtocolPickItem[] = [
  { label: "TN5250", description: "tn5250", detail: "IBM i 5250 display terminal", protocol: "tn5250" },
  { label: "TN3270", description: "tn3270", detail: "IBM 3270 display terminal", protocol: "tn3270" },
  { label: "VT", description: "vt", detail: "VT100 / VT220 terminal", protocol: "vt" },
];

const SECURITY_ITEMS: readonly SecurityPickItem[] = [
  { label: "TLS", description: "tls", detail: "Encrypted TLS transport", security: "tls" },
  {
    label: "Plaintext",
    description: "plaintext",
    detail: "Unencrypted TCP transport",
    security: "plaintext",
  },
];

/** Compute a smart default port for the chosen connection kind, security, and protocol. */
export function defaultPortForConnection(
  kind: Rs5250DocumentKind,
  security: Rs5250Security,
  protocol?: Rs5250Protocol
): number {
  void protocol;
  if (kind === "spool" || kind === "sql" || kind === "ifs") {
    return security === "tls" ? 9476 : 9470;
  }
  return security === "tls" ? 992 : 23;
}

let activeServiceManager: ServiceManager | undefined;

export async function activate(context: vscode.ExtensionContext): Promise<void> {
  const override = vscode.workspace.getConfiguration("rs5250").get<string>("serverBinaryPath");
  const { serverBinaryPath, webRootPath } = resolveNativePaths(context, override);
  const globalStorageDir = context.globalStorageUri.fsPath;
  mkdirSync(globalStorageDir, { recursive: true });

  const output = vscode.window.createOutputChannel("rs5250");
  context.subscriptions.push(output);

  let stateKeyHex = process.env.TS5250_STATE_KEY?.trim();
  if (!stateKeyHex) {
    stateKeyHex = await context.secrets.get("rs5250.serverStateKey.v1");
    if (!stateKeyHex) {
      stateKeyHex = randomBytes(32).toString("hex");
      await context.secrets.store("rs5250.serverStateKey.v1", stateKeyHex);
    }
  }

  const serviceManager = new ServiceManager({
    lockFilePath: join(globalStorageDir, "service.json"),
    serverBinaryPath,
    webRootPath,
    stateDirPath: join(globalStorageDir, "state"),
    windowId: randomUUID(),
    env: { ...process.env, TS5250_STATE_KEY: stateKeyHex },
    onChildOutput: (chunk) => output.append(chunk),
    onWarning: (warning) => {
      output.appendLine(`[warn] ${warning}`);
      void vscode.window.showWarningMessage(warning);
    },
  });
  activeServiceManager = serviceManager;

  const service = createRefCountedService(
    () => serviceManager.acquire(),
    async () => {
      await serviceManager.release();
    }
  );

  const heartbeat = setInterval(() => {
    if (service.count() > 0) serviceManager.heartbeat();
  }, HEARTBEAT_INTERVAL_MS);
  context.subscriptions.push({ dispose: () => clearInterval(heartbeat) });

  const secretCrypto = await ExtensionSecretCrypto.fromSecretStorage(context.secrets);
  const provider = new Rs5250EditorProvider({
    secretCrypto,
    acquireService: service.acquire,
    releaseService: service.release,
    log: (message) => output.appendLine(message),
    asExternalUri: async (targetUrl) => {
      if (typeof vscode.env?.asExternalUri === "function" && typeof vscode.Uri?.parse === "function") {
        const resolved = await vscode.env.asExternalUri(vscode.Uri.parse(targetUrl));
        return resolved.toString(true);
      }
      return targetUrl;
    },
    onDidChangeTextDocument: (listener) => vscode.workspace.onDidChangeTextDocument(listener),
    openExternal: async (url) => {
      if (typeof vscode.env?.openExternal === "function" && typeof vscode.Uri?.parse === "function") {
        await vscode.env.openExternal(vscode.Uri.parse(url));
      }
    },
    writeDocument: async (doc, content) => {
      const fullDoc = doc as unknown as vscode.TextDocument;
      const edit = new vscode.WorkspaceEdit();
      const currentText = fullDoc.getText();
      const fullRange = new vscode.Range(
        fullDoc.positionAt(0),
        fullDoc.positionAt(currentText.length)
      );
      edit.replace(fullDoc.uri, fullRange, content);
      const applied = await vscode.workspace.applyEdit(edit);
      if (!applied) {
        throw new Error("Failed to apply document edit");
      }
      if (typeof fullDoc.save === "function") {
        await fullDoc.save();
      }
    },
  });

  context.subscriptions.push(
    vscode.window.registerCustomEditorProvider(Rs5250EditorProvider.viewType, provider, {
      webviewOptions: { retainContextWhenHidden: true },
    }),
    vscode.commands.registerCommand("rs5250.setPassword", async (uriArg?: vscode.Uri) => {
      try {
        let targetUri: vscode.Uri | undefined =
          uriArg && typeof uriArg === "object" && typeof uriArg.fsPath === "string"
            ? uriArg
            : vscode.window.activeTextEditor?.document.uri;
        if (!targetUri) {
          const picked = await vscode.window.showOpenDialog({
            canSelectMany: false,
            title: "Select rs5250 document",
            filters: {
              "rs5250 Documents": ["rs5250emu", "rs5250prt", "rs5250spl", "rs5250sql", "rs5250ifs"],
            },
          });
          targetUri = picked?.[0];
        }
        if (!targetUri) return;

        const parsed = parseDocument(readFileSync(targetUri.fsPath, "utf8"));
        const password = await vscode.window.showInputBox({
          prompt: `Enter password for ${parsed.label}`,
          password: true,
          ignoreFocusOut: true,
        });
        if (!password) return;

        const updated = provider.updateEncryptedPassword(parsed, password);
        writeFileSync(targetUri.fsPath, updated, "utf8");
        void vscode.window.showInformationMessage(`Encrypted password updated for ${parsed.label}.`);
      } catch (err) {
        const message = err instanceof Error ? err.message : String(err);
        void vscode.window.showErrorMessage(`Failed to set rs5250 password: ${message}`);
      }
    }),
    vscode.commands.registerCommand("rs5250.openConnection", async () => {
      try {
        const pickedKind = await vscode.window.showQuickPick(KIND_ITEMS, {
          title: "rs5250: New Connection",
          placeHolder: "Select connection type",
          ignoreFocusOut: true,
        });
        if (!pickedKind) return;

        let protocol: Rs5250Protocol | undefined;
        if (pickedKind.kind === "display") {
          const pickedProtocol = await vscode.window.showQuickPick(PROTOCOL_ITEMS, {
            title: "rs5250: Display Protocol",
            placeHolder: "Select display protocol",
            ignoreFocusOut: true,
          });
          if (!pickedProtocol) return;
          protocol = pickedProtocol.protocol;
        }

        const pickedSecurity = await vscode.window.showQuickPick(SECURITY_ITEMS, {
          title: "rs5250: Transport Security",
          placeHolder: "Select TLS or Plaintext",
          ignoreFocusOut: true,
        });
        if (!pickedSecurity) return;

        const host = await vscode.window.showInputBox({
          prompt: "IBM i Host",
          placeHolder: "ibmi.example.local",
          ignoreFocusOut: true,
        });
        if (!host || !host.trim()) return;
        const trimmedHost = host.trim();

        const defaultPort = defaultPortForConnection(
          pickedKind.kind,
          pickedSecurity.security,
          protocol
        );
        const portText = await vscode.window.showInputBox({
          prompt: "Port",
          value: String(defaultPort),
          ignoreFocusOut: true,
          validateInput: (value) => {
            const parsedPort = Number(value.trim());
            if (!Number.isInteger(parsedPort) || parsedPort < 1 || parsedPort > 65535) {
              return "Enter a valid TCP port (1–65535)";
            }
            return undefined;
          },
        });
        if (!portText || !portText.trim()) return;
        const port = Number(portText.trim());
        if (!Number.isInteger(port) || port < 1 || port > 65535) {
          void vscode.window.showErrorMessage("Invalid port number.");
          return;
        }

        const label = await vscode.window.showInputBox({
          prompt: "Connection Label",
          value: trimmedHost,
          ignoreFocusOut: true,
        });
        if (!label || !label.trim()) return;

        const baseDir = vscode.workspace.workspaceFolders?.[0]?.uri.fsPath;
        const defaultName = `${trimmedHost.replace(/[^a-zA-Z0-9._-]/g, "_")}.${pickedKind.ext}`;
        const targetUri = await vscode.window.showSaveDialog({
          title: "Save rs5250 Connection",
          defaultUri: baseDir ? vscode.Uri.file(join(baseDir, defaultName)) : undefined,
          filters: { [pickedKind.filterName]: [pickedKind.ext] },
        });
        if (!targetUri) return;

        const doc: Rs5250Document = {
          version: 1,
          kind: pickedKind.kind,
          label: label.trim(),
          host: trimmedHost,
          port,
          security: pickedSecurity.security,
          ...(protocol !== undefined ? { protocol } : {}),
        };
        const content = serializeDocument(doc);
        writeFileSync(targetUri.fsPath, content, "utf8");
        await vscode.commands.executeCommand(
          "vscode.openWith",
          targetUri,
          Rs5250EditorProvider.viewType
        );
      } catch (err) {
        const message = err instanceof Error ? err.message : String(err);
        void vscode.window.showErrorMessage(`Failed to create rs5250 connection: ${message}`);
      }
    })
  );
}

export async function deactivate(): Promise<void> {
  const manager = activeServiceManager;
  activeServiceManager = undefined;
  await manager?.release();
}
