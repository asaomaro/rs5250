/**
 * Pure path resolution for the native Rust `ts5250-server` binary and Vue `ui/dist` root.
 * Separated from `extension.ts` so it can be unit-tested without the VS Code Electron host.
 */

import { join } from "node:path";

/** Numeric `vscode.ExtensionMode.Production` value. */
export const EXTENSION_MODE_PRODUCTION = 1;

export function resolveNativePaths(
  context: { extensionMode: number; extensionUri: { fsPath: string } },
  overrideBinary?: string,
  platform = process.platform
): { serverBinaryPath: string; webRootPath: string } {
  const exe = platform === "win32" ? "rs5250-server.exe" : "rs5250-server";
  if (context.extensionMode === EXTENSION_MODE_PRODUCTION) {
    const stage = join(context.extensionUri.fsPath, "native-stage");
    return {
      serverBinaryPath: overrideBinary?.trim() || join(stage, "bin", exe),
      webRootPath: join(stage, "ui", "dist"),
    };
  }
  const repoRoot = join(context.extensionUri.fsPath, "..");
  return {
    serverBinaryPath: overrideBinary?.trim() || join(repoRoot, "target", "debug", exe),
    webRootPath: join(repoRoot, "ui", "dist"),
  };
}
