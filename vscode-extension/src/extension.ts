/**
 * VS Code extension entrypoint for native Rust `ts5250-server` + existing Vue `ui/dist`.
 * Zero Node.js server or bundled Node.js runtime is used.
 */

import * as vscode from "vscode";
import { randomUUID } from "node:crypto";
import { mkdirSync } from "node:fs";
import { join } from "node:path";
import { ServiceManager } from "./serviceManager.js";
import { ExtensionSecretCrypto } from "./secretCrypto.js";
import { createRefCountedService, Rs5250EditorProvider } from "./rs5250EditorProvider.js";
import { resolveNativePaths } from "./paths.js";

export { resolveNativePaths };

const HEARTBEAT_INTERVAL_MS = 30_000;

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
    })
  );
}

export function deactivate(): void {
  // Panel disposal releases service references cleanly.
}
