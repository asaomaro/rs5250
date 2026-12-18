/**
 * Lifecycle manager for the native Rust `ts5250-server` executable.
 * Spawns `ts5250-server` directly (zero Node.js runtime dependency), arbitrates
 * shared ownership across VS Code windows via a lock file, and shuts down
 * cleanly when the last window releases its reference.
 */

import { spawn, type ChildProcess } from "node:child_process";
import { chmodSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname } from "node:path";

export interface ServiceManagerOptions {
  lockFilePath: string;
  serverBinaryPath: string;
  webRootPath: string;
  stateDirPath: string;
  windowId: string;
  buildId?: string;
  startupTimeoutMs?: number;
  staleWindowMs?: number;
  env?: NodeJS.ProcessEnv;
  onChildOutput?: (chunk: string) => void;
}

interface LockState {
  pid: number;
  port: number;
  buildId?: string;
  windows: Record<string, number>;
}

const LISTEN_RE = /^listen (http:\/\/127\.0\.0\.1:(\d+)\/?)\r?$/;

function isProcessAlive(pid: number): boolean {
  if (!Number.isInteger(pid) || pid <= 0) return false;
  try {
    process.kill(pid, 0);
    return true;
  } catch {
    return false;
  }
}

export class ServiceManager {
  private child: ChildProcess | null = null;
  private readonly startupTimeoutMs: number;
  private readonly staleWindowMs: number;

  constructor(private readonly options: ServiceManagerOptions) {
    this.startupTimeoutMs = options.startupTimeoutMs ?? 15_000;
    this.staleWindowMs = options.staleWindowMs ?? 90_000;
  }

  private readLock(): LockState | null {
    if (!existsSync(this.options.lockFilePath)) return null;
    try {
      const parsed = JSON.parse(readFileSync(this.options.lockFilePath, "utf8")) as LockState;
      if (
        typeof parsed === "object" &&
        parsed !== null &&
        Number.isInteger(parsed.pid) &&
        Number.isInteger(parsed.port) &&
        typeof parsed.windows === "object" &&
        parsed.windows !== null
      ) {
        return parsed;
      }
      return null;
    } catch {
      return null;
    }
  }

  private writeLock(state: LockState): void {
    mkdirSync(dirname(this.options.lockFilePath), { recursive: true });
    writeFileSync(this.options.lockFilePath, JSON.stringify(state), "utf8");
  }

  private pruneWindows(windows: Record<string, number>, now: number): Record<string, number> {
    const out: Record<string, number> = {};
    for (const [id, ts] of Object.entries(windows)) {
      if (now - ts < this.staleWindowMs) out[id] = ts;
    }
    return out;
  }

  /** Acquire a running native `ts5250-server`, spawning one if needed. */
  async acquire(): Promise<{ port: number; pid: number }> {
    const now = Date.now();
    const existing = this.readLock();
    if (existing && isProcessAlive(existing.pid)) {
      if (!this.options.buildId || existing.buildId === this.options.buildId) {
        const healthy = await this.checkHealth(existing.port);
        if (healthy) {
          const windows = this.pruneWindows(existing.windows, now);
          windows[this.options.windowId] = now;
          this.writeLock({ ...existing, windows });
          return { port: existing.port, pid: existing.pid };
        }
      } else {
        // Stop stale-build native server cleanly before spawning the updated build.
        try {
          process.kill(existing.pid, "SIGINT");
        } catch {
          // already exited
        }
        const deadline = Date.now() + 2_000;
        while (isProcessAlive(existing.pid) && Date.now() < deadline) {
          await new Promise((r) => setTimeout(r, 50));
        }
      }
    }

    mkdirSync(this.options.stateDirPath, { recursive: true, mode: 0o700 });
    if (process.platform !== "win32") {
      chmodSync(this.options.stateDirPath, 0o700);
    }
    const spawned = await this.spawnNativeServer();
    const state: LockState = {
      pid: spawned.pid,
      port: spawned.port,
      buildId: this.options.buildId,
      windows: { [this.options.windowId]: Date.now() },
    };
    this.writeLock(state);
    return spawned;
  }

  /** Refresh this window's heartbeat timestamp in the lock file. */
  heartbeat(): void {
    const existing = this.readLock();
    if (!existing) return;
    if (!(this.options.windowId in existing.windows)) return;
    existing.windows[this.options.windowId] = Date.now();
    this.writeLock(existing);
  }

  /** Release this window's reference; shut down the native server if no windows remain. */
  async release(): Promise<{ stopped: boolean; exitCode: number | null }> {
    const existing = this.readLock();
    if (!existing) {
      return { stopped: false, exitCode: null };
    }
    const windows = this.pruneWindows(existing.windows, Date.now());
    delete windows[this.options.windowId];
    if (Object.keys(windows).length > 0) {
      this.writeLock({ ...existing, windows });
      return { stopped: false, exitCode: null };
    }

    let exitCode: number | null = null;
    if (this.child && this.child.pid === existing.pid) {
      const child = this.child;
      this.child = null;
      exitCode = await new Promise<number | null>((resolve) => {
        if (child.exitCode !== null) {
          resolve(child.exitCode);
          return;
        }
        const timer = setTimeout(() => {
          try {
            child.kill("SIGKILL");
          } catch {
            // already exited
          }
        }, 5_000);
        child.once("exit", (code) => {
          clearTimeout(timer);
          resolve(code);
        });
        try {
          child.kill("SIGINT");
        } catch {
          clearTimeout(timer);
          resolve(child.exitCode);
        }
      });
    } else if (isProcessAlive(existing.pid)) {
      try {
        process.kill(existing.pid, "SIGINT");
      } catch {
        // already exited
      }
    }

    try {
      rmSync(this.options.lockFilePath, { force: true });
    } catch {
      // ignore cleanup race
    }
    return { stopped: true, exitCode };
  }

  private async checkHealth(port: number): Promise<boolean> {
    try {
      const res = await fetch(`http://127.0.0.1:${port}/healthz`, {
        signal: AbortSignal.timeout(2_000),
      });
      if (!res.ok) return false;
      const body = (await res.json()) as { status?: string };
      return body.status === "ok";
    } catch {
      return false;
    }
  }

  private spawnNativeServer(): Promise<{ port: number; pid: number }> {
    return new Promise((resolve, reject) => {
      const args = [
        ...(this.options.webRootPath && existsSync(this.options.webRootPath)
          ? ["--web-root", this.options.webRootPath]
          : []),
        "--port",
        "0",
        "--state-dir",
        this.options.stateDirPath,
      ];
      const child = spawn(this.options.serverBinaryPath, args, {
        stdio: ["ignore", "pipe", "pipe"],
        env: this.options.env ?? process.env,
      });
      this.child = child;

      let settled = false;
      let stderrBuf = "";
      const timer = setTimeout(() => {
        if (settled) return;
        settled = true;
        try {
          child.kill("SIGKILL");
        } catch {
          // ignore
        }
        reject(new Error("Timed out waiting for native ts5250-server to listen"));
      }, this.startupTimeoutMs);

      const finish = (err: Error | null, port?: number) => {
        if (settled) return;
        settled = true;
        clearTimeout(timer);
        if (err) {
          reject(err);
        } else {
          resolve({ port: port!, pid: child.pid! });
        }
      };

      child.stdout?.on("data", (chunk: Buffer) => {
        this.options.onChildOutput?.(chunk.toString("utf8"));
      });
      child.stderr?.on("data", (chunk: Buffer) => {
        const text = chunk.toString("utf8");
        this.options.onChildOutput?.(text);
        if (settled) return;
        stderrBuf += text;
        const lines = stderrBuf.split("\n");
        stderrBuf = lines.pop() ?? "";
        for (const line of lines) {
          const match = LISTEN_RE.exec(line);
          if (match) {
            const port = Number(match[2]);
            if (Number.isInteger(port) && port >= 1 && port <= 65535 && child.pid) {
              finish(null, port);
              return;
            }
          }
        }
      });

      child.once("error", (err) => finish(err));
      child.once("exit", (code) => {
        if (!settled) {
          finish(new Error(`Native ts5250-server exited before listening (code ${code})`));
        }
      });
    });
  }
}
