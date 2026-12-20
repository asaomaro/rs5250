/**
 * VS Code extension entrypoint for native Rust `ts5250-server` + existing Vue `ui/dist`.
 * Zero Node.js server or bundled Node.js runtime is used.
 */

import * as vscode from "vscode";
import { randomUUID } from "node:crypto";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { ServiceManager } from "./serviceManager.js";
import { ExtensionSecretCrypto } from "./secretCrypto.js";
import { createRefCountedService, Rs5250EditorProvider } from "./rs5250EditorProvider.js";
import { parseDocument, serializeDocument } from "./schema.js";
import { resolveNativePaths } from "./paths.js";

export { resolveNativePaths };

const HEARTBEAT_INTERVAL_MS = 30_000;

let activeServiceManager: ServiceManager | undefined;

export async function activate(context: vscode.ExtensionContext): Promise<void> {
  const override = vscode.workspace.getConfiguration("rs5250").get<string>("serverBinaryPath");
  const { serverBinaryPath, webRootPath } = resolveNativePaths(context, override);
  const globalStorageDir = context.globalStorageUri.fsPath;
  mkdirSync(globalStorageDir, { recursive: true });

  const output = vscode.window.createOutputChannel("rs5250");
  context.subscriptions.push(output);

  const serviceManager = new ServiceManager({
    lockFilePath: join(globalStorageDir, "service.json"),
    serverBinaryPath,
    webRootPath,
    stateDirPath: join(globalStorageDir, "state"),
    windowId: randomUUID(),
    onChildOutput: (chunk) => output.append(chunk),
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
        const host = await vscode.window.showInputBox({
          prompt: "IBM i Host",
          placeHolder: "ibmi.example.local",
          ignoreFocusOut: true,
        });
        if (!host || !host.trim()) return;

        const trimmedHost = host.trim();
        const label = await vscode.window.showInputBox({
          prompt: "Connection Label",
          value: trimmedHost,
          ignoreFocusOut: true,
        });
        if (!label || !label.trim()) return;

        const baseDir = vscode.workspace.workspaceFolders?.[0]?.uri.fsPath;
        const defaultName = `${trimmedHost.replace(/[^a-zA-Z0-9._-]/g, "_")}.rs5250emu`;
        const targetUri = await vscode.window.showSaveDialog({
          title: "Save rs5250 Connection",
          defaultUri: baseDir ? vscode.Uri.file(join(baseDir, defaultName)) : undefined,
          filters: { "rs5250 Display": ["rs5250emu"] },
        });
        if (!targetUri) return;

        const content = serializeDocument({
          version: 1,
          kind: "display",
          label: label.trim(),
          host: trimmedHost,
          port: 992,
          security: "tls",
          protocol: "tn5250",
        });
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
