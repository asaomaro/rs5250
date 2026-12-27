/**
 * Lifecycle manager for the native Rust `rs5250-server` executable.
 * Spawns `rs5250-server` directly (zero Node.js runtime dependency), arbitrates
 * shared ownership across VS Code windows via an atomic lock file, and shuts down
 * cleanly when the last window releases its reference.
 */

import { spawn, type ChildProcess } from "node:child_process";
import { randomBytes } from "node:crypto";
import {
  chmodSync,
  closeSync,
  existsSync,
  mkdirSync,
  openSync,
  readFileSync,
  renameSync,
  rmSync,
  statSync,
  unlinkSync,
  writeFileSync,
  writeSync,
} from "node:fs";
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
  exclusiveLockStaleMs?: number;
  exclusiveLockTimeoutMs?: number;
  env?: NodeJS.ProcessEnv;
  onChildOutput?: (chunk: string) => void;
  onWarning?: (message: string) => void;
}

interface LockState {
  pid: number;
  port: number;
  buildId?: string;
  windows: Record<string, number>;
}

const LISTEN_RE = /^listen (http:\/\/127\.0\.0\.1:(\d+)\/?)\r?$/;
const SHUTDOWN_WAIT_MS = 2_000;
const EXCLUSIVE_LOCK_RETRY_MS = 25;
const DEFAULT_EXCLUSIVE_LOCK_STALE_MS = 10_000;

function isProcessAlive(pid: number): boolean {
  if (!Number.isInteger(pid) || pid <= 0) return false;
  try {
    process.kill(pid, 0);
    return true;
  } catch {
    return false;
  }
}

/**
 * Terminate a process by PID in a cross-platform way.
 * Windows does not support POSIX SIGINT via `process.kill(pid, "SIGINT")`.
 */
async function terminatePid(
  pid: number,
  timeoutMs = SHUTDOWN_WAIT_MS,
  platform = process.platform
): Promise<void> {
  if (!isProcessAlive(pid)) return;
  if (platform === "win32") {
    try {
      process.kill(pid);
    } catch {
      return;
    }
    const deadline = Date.now() + timeoutMs;
    while (isProcessAlive(pid) && Date.now() < deadline) {
      await new Promise((r) => setTimeout(r, 50));
    }
    return;
  }

  try {
    process.kill(pid, "SIGINT");
  } catch {
    return;
  }
  const deadline = Date.now() + timeoutMs;
  while (isProcessAlive(pid) && Date.now() < deadline) {
    await new Promise((r) => setTimeout(r, 50));
  }
  if (isProcessAlive(pid)) {
    try {
      process.kill(pid, "SIGKILL");
    } catch {
      // already exited
    }
  }
}

/**
 * Terminate a spawned child process cleanly:
 * - On Windows: `child.kill()` without unsupported `"SIGINT"`.
 * - On POSIX: `SIGINT`, waiting up to `timeoutMs` before falling back to `SIGKILL`.
 */
function terminateChild(
  child: ChildProcess,
  timeoutMs = SHUTDOWN_WAIT_MS,
  platform = process.platform
): Promise<number | null> {
  return new Promise<number | null>((resolve) => {
    if (child.exitCode !== null) {
      resolve(child.exitCode);
      return;
    }
    const timer = setTimeout(() => {
      try {
        if (platform === "win32") {
          child.kill();
        } else {
          child.kill("SIGKILL");
        }
      } catch {
        // already exited
      }
    }, timeoutMs);
    child.once("exit", (code) => {
      clearTimeout(timer);
      resolve(code);
    });
    try {
      if (platform === "win32") {
        child.kill();
      } else {
        child.kill("SIGINT");
      }
    } catch {
      clearTimeout(timer);
      resolve(child.exitCode);
    }
  });
}

export class ServiceManager {
  private child: ChildProcess | null = null;
  private inFlightAcquire: Promise<{ port: number; pid: number }> | null = null;
  private readonly startupTimeoutMs: number;
  private readonly staleWindowMs: number;
  private readonly exclusiveLockStaleMs: number;
  private readonly exclusiveLockTimeoutMs: number;
  private readonly exclusiveLockPath: string;

  constructor(private readonly options: ServiceManagerOptions) {
    this.startupTimeoutMs = options.startupTimeoutMs ?? 15_000;
    this.staleWindowMs = options.staleWindowMs ?? 90_000;
    this.exclusiveLockStaleMs =
      options.exclusiveLockStaleMs ??
      Math.max(DEFAULT_EXCLUSIVE_LOCK_STALE_MS, this.startupTimeoutMs + 5_000);
    this.exclusiveLockTimeoutMs =
      options.exclusiveLockTimeoutMs ?? Math.max(12_000, this.exclusiveLockStaleMs + 2_000);
    this.exclusiveLockPath = `${options.lockFilePath}.lock`;
  }

  private tryCreateExclusiveLock(): boolean {
    mkdirSync(dirname(this.exclusiveLockPath), { recursive: true });
    let fd: number;
    try {
      fd = openSync(this.exclusiveLockPath, "wx", 0o600);
    } catch (err) {
      const code = (err as NodeJS.ErrnoException).code;
      if (code === "EEXIST") {
        return false;
      }
      throw err;
    }
    try {
      writeSync(fd, `${process.pid}\n`);
    } catch {
      // Lock file creation itself already guarantees exclusivity.
    } finally {
      try {
        closeSync(fd);
      } catch {
        // ignore close error
      }
    }
    return true;
  }

  private tryRecoverStaleExclusiveLock(): boolean {
    try {
      const st = statSync(this.exclusiveLockPath);
      if (Date.now() - st.mtimeMs >= this.exclusiveLockStaleMs) {
        try {
          unlinkSync(this.exclusiveLockPath);
        } catch (err) {
          if ((err as NodeJS.ErrnoException).code !== "ENOENT") {
            return false;
          }
          // Another contender removed it first.
        }
        return true;
      }
      return false;
    } catch (err) {
      // Lock disappeared between openSync and statSync.
      return (err as NodeJS.ErrnoException).code === "ENOENT";
    }
  }

  private releaseExclusiveLock(): void {
    try {
      unlinkSync(this.exclusiveLockPath);
    } catch {
      // Ignore ENOENT if already cleaned up.
    }
  }

  /**
   * Guard cross-window `service.json` read-modify-write and spawn arbitration
   * using an exclusive `service.json.lock` file with brief retry and stale-lock recovery.
   */
  private async withExclusiveLock<T>(fn: () => Promise<T>): Promise<T> {
    const deadline = Date.now() + this.exclusiveLockTimeoutMs;
    let acquired = false;
    while (true) {
      if (this.tryCreateExclusiveLock()) {
        acquired = true;
        break;
      }
      if (Date.now() >= deadline) {
        throw new Error(`Timed out waiting for exclusive service lock: ${this.exclusiveLockPath}`);
      }
      if (this.tryRecoverStaleExclusiveLock()) {
        continue;
      }
      await new Promise((r) => setTimeout(r, EXCLUSIVE_LOCK_RETRY_MS));
    }
    try {
      return await fn();
    } finally {
      if (acquired) {
        this.releaseExclusiveLock();
      }
    }
  }

  /**
   * Synchronous bounded exclusive-lock helper for `heartbeat()`.
   * Returns `false` if another window holds the lock past the brief wait budget.
   */
  private withExclusiveLockSync(fn: () => void, maxAttempts = 8): boolean {
    let acquired = false;
    const sleepBuf = new Int32Array(new SharedArrayBuffer(4));
    for (let attempt = 0; attempt < maxAttempts; attempt += 1) {
      if (this.tryCreateExclusiveLock()) {
        acquired = true;
        break;
      }
      if (this.tryRecoverStaleExclusiveLock()) {
        continue;
      }
      if (attempt + 1 < maxAttempts) {
        Atomics.wait(sleepBuf, 0, 0, EXCLUSIVE_LOCK_RETRY_MS);
      }
    }
    if (!acquired) return false;
    try {
      fn();
      return true;
    } finally {
      this.releaseExclusiveLock();
    }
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

  /** Atomically write the lock file via a temporary sibling file and rename. */
  private writeLock(state: LockState): void {
    mkdirSync(dirname(this.options.lockFilePath), { recursive: true });
    const rand = randomBytes(6).toString("hex");
    const tmpPath = `${this.options.lockFilePath}.tmp.${process.pid}.${rand}`;
    try {
      writeFileSync(tmpPath, JSON.stringify(state), "utf8");
      renameSync(tmpPath, this.options.lockFilePath);
    } catch (err) {
      try {
        rmSync(tmpPath, { force: true });
      } catch {
        // ignore cleanup failure
      }
      throw err;
    }
  }

  private pruneWindows(windows: Record<string, number>, now: number): Record<string, number> {
    const out: Record<string, number> = {};
    for (const [id, ts] of Object.entries(windows)) {
      if (now - ts < this.staleWindowMs) out[id] = ts;
    }
    return out;
  }

  /** Acquire a running native `rs5250-server`, serializing concurrent in-process calls. */
  async acquire(): Promise<{ port: number; pid: number }> {
    if (this.inFlightAcquire) {
      return this.inFlightAcquire;
    }
    const run = this.acquireInternal();
    this.inFlightAcquire = run;
    try {
      return await run;
    } finally {
      if (this.inFlightAcquire === run) {
        this.inFlightAcquire = null;
      }
    }
  }

  private async acquireInternal(): Promise<{ port: number; pid: number }> {
    return this.withExclusiveLock(async () => {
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
          await terminatePid(existing.pid, SHUTDOWN_WAIT_MS);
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
    });
  }

  /** Refresh this window's heartbeat timestamp in the lock file. */
  heartbeat(): void {
    this.withExclusiveLockSync(() => {
      const existing = this.readLock();
      if (!existing) return;
      if (!(this.options.windowId in existing.windows)) return;
      existing.windows[this.options.windowId] = Date.now();
      this.writeLock(existing);
    });
  }

  /** Release this window's reference; shut down the native server if no windows remain. */
  async release(): Promise<{ stopped: boolean; exitCode: number | null }> {
    return this.withExclusiveLock(async () => {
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
        exitCode = await terminateChild(child, SHUTDOWN_WAIT_MS);
      } else if (isProcessAlive(existing.pid)) {
        await terminatePid(existing.pid, SHUTDOWN_WAIT_MS);
      }

      try {
        rmSync(this.options.lockFilePath, { force: true });
      } catch {
        // ignore cleanup race
      }
      return { stopped: true, exitCode };
    });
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
    if (!existsSync(this.options.serverBinaryPath)) {
      return Promise.reject(
        new Error(`rs5250-server binary not found: ${this.options.serverBinaryPath}`)
      );
    }

    const args: string[] = [];
    if (this.options.webRootPath) {
      if (existsSync(this.options.webRootPath)) {
        args.push("--web-root", this.options.webRootPath);
      } else {
        const warning = `rs5250 webRootPath not found, launching rs5250-server without --web-root: ${this.options.webRootPath}`;
        this.options.onWarning?.(warning);
        this.options.onChildOutput?.(`[warn] ${warning}\n`);
      }
    }
    args.push("--port", "0", "--state-dir", this.options.stateDirPath);

    return new Promise((resolve, reject) => {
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
          if (process.platform === "win32") {
            child.kill();
          } else {
            child.kill("SIGKILL");
          }
        } catch {
          // ignore
        }
        reject(new Error("Timed out waiting for native rs5250-server to listen"));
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
          finish(new Error(`Native rs5250-server exited before listening (code ${code})`));
        }
      });
    });
  }
}
