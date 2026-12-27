// Minimal ambient Node.js type declarations for standalone typechecking and emit without @types/node.

declare namespace NodeJS {
  interface ProcessEnv {
    [key: string]: string | undefined;
  }

  interface ErrnoException extends Error {
    errno?: number;
    code?: string;
    path?: string;
    syscall?: string;
  }

  interface Timeout {
    ref(): this;
    unref(): this;
  }

  interface Process {
    readonly platform: string;
    readonly pid: number;
    readonly env: ProcessEnv;
    kill(pid: number, signal?: string | number): boolean;
  }
}

declare var process: NodeJS.Process;

interface Buffer extends Uint8Array {
  toString(encoding?: BufferEncoding): string;
  subarray(start?: number, end?: number): Buffer;
}

type BufferEncoding = "utf8" | "utf-8" | "base64" | "hex" | "ascii" | "latin1";

interface BufferConstructor {
  from(data: string, encoding?: BufferEncoding): Buffer;
  from(data: Uint8Array | readonly number[]): Buffer;
  concat(list: readonly Uint8Array[], totalLength?: number): Buffer;
  isBuffer(obj: unknown): obj is Buffer;
}

declare var Buffer: BufferConstructor;

declare function setTimeout(callback: (...args: unknown[]) => void, ms?: number): NodeJS.Timeout;
declare function clearTimeout(timeoutId: NodeJS.Timeout | undefined): void;
declare function setInterval(callback: (...args: unknown[]) => void, ms?: number): NodeJS.Timeout;
declare function clearInterval(intervalId: NodeJS.Timeout | undefined): void;

interface AbortSignal {
  readonly aborted: boolean;
  readonly reason: unknown;
}

interface AbortSignalConstructor {
  prototype: AbortSignal;
  timeout(milliseconds: number): AbortSignal;
  abort(reason?: unknown): AbortSignal;
}

declare var AbortSignal: AbortSignalConstructor;

interface AbortController {
  readonly signal: AbortSignal;
  abort(reason?: unknown): void;
}

declare var AbortController: {
  prototype: AbortController;
  new (): AbortController;
};

interface RequestInit {
  method?: string;
  headers?: Record<string, string>;
  body?: string | Uint8Array | null;
  signal?: AbortSignal;
}

interface Response {
  readonly ok: boolean;
  readonly status: number;
  readonly statusText: string;
  json(): Promise<unknown>;
  text(): Promise<string>;
  arrayBuffer(): Promise<ArrayBuffer>;
}

declare function fetch(input: string | URL, init?: RequestInit): Promise<Response>;

interface URLSearchParams {
  append(name: string, value: string): void;
  delete(name: string): void;
  get(name: string): string | null;
  has(name: string): boolean;
  set(name: string, value: string): void;
  toString(): string;
}

declare var URLSearchParams: {
  prototype: URLSearchParams;
  new (init?: string | Record<string, string> | URLSearchParams): URLSearchParams;
};

interface URL {
  href: string;
  readonly origin: string;
  protocol: string;
  hostname: string;
  port: string;
  pathname: string;
  search: string;
  readonly searchParams: URLSearchParams;
  toString(): string;
}

declare var URL: {
  prototype: URL;
  new (url: string, base?: string | URL): URL;
};

interface TextEncoder {
  readonly encoding: string;
  encode(input?: string): Uint8Array;
}

declare var TextEncoder: {
  prototype: TextEncoder;
  new (): TextEncoder;
};

interface TextDecoder {
  readonly encoding: string;
  decode(input?: ArrayBufferView | ArrayBuffer, options?: { stream?: boolean }): string;
}

declare var TextDecoder: {
  prototype: TextDecoder;
  new (label?: string, options?: { fatal?: boolean; ignoreBOM?: boolean }): TextDecoder;
};

declare module "node:child_process" {
  export interface ReadableStreamLike {
    on(event: "data", listener: (chunk: Buffer) => void): this;
    on(event: string, listener: (...args: unknown[]) => void): this;
  }

  export interface ChildProcess {
    readonly pid?: number;
    readonly exitCode: number | null;
    readonly stdout: ReadableStreamLike | null;
    readonly stderr: ReadableStreamLike | null;
    kill(signal?: string | number): boolean;
    once(event: "exit", listener: (code: number | null, signal: string | null) => void): this;
    once(event: "error", listener: (err: Error) => void): this;
    once(event: string, listener: (...args: unknown[]) => void): this;
    on(event: string, listener: (...args: unknown[]) => void): this;
  }

  export interface SpawnOptions {
    cwd?: string;
    env?: NodeJS.ProcessEnv;
    stdio?: unknown;
  }

  export function spawn(
    command: string,
    args?: readonly string[],
    options?: SpawnOptions
  ): ChildProcess;
}

declare module "node:crypto" {
  export interface CipherGCM {
    update(data: string, inputEncoding: BufferEncoding): Buffer;
    update(data: Uint8Array): Buffer;
    final(): Buffer;
    getAuthTag(): Buffer;
  }

  export interface DecipherGCM {
    setAuthTag(buffer: Uint8Array): this;
    update(data: Uint8Array): Buffer;
    final(): Buffer;
  }

  export function randomBytes(size: number): Buffer;
  export function randomUUID(): string;
  export function createCipheriv(
    algorithm: "aes-256-gcm",
    key: Uint8Array,
    iv: Uint8Array
  ): CipherGCM;
  export function createDecipheriv(
    algorithm: "aes-256-gcm",
    key: Uint8Array,
    iv: Uint8Array
  ): DecipherGCM;
}

declare module "node:fs" {
  export interface Stats {
    readonly mtimeMs: number;
    readonly mode: number;
  }
  export function chmodSync(path: string, mode: number): void;
  export function closeSync(fd: number): void;
  export function existsSync(path: string): boolean;
  export function mkdirSync(
    path: string,
    options?: { recursive?: boolean; mode?: number }
  ): string | undefined;
  export function openSync(path: string, flags: string | number, mode?: number): number;
  export function readFileSync(path: string, encoding: BufferEncoding): string;
  export function readFileSync(path: string): Buffer;
  export function rmSync(
    path: string,
    options?: { force?: boolean; recursive?: boolean }
  ): void;
  export function statSync(path: string): Stats;
  export function unlinkSync(path: string): void;
  export function writeFileSync(
    path: string,
    data: string | Uint8Array,
    encoding?: BufferEncoding
  ): void;
  export function writeSync(fd: number, data: string): number;
}

declare module "node:fs/promises" {
  export function mkdir(
    path: string,
    options?: { recursive?: boolean; mode?: number }
  ): Promise<string | undefined>;
  export function readFile(path: string, encoding: BufferEncoding): Promise<string>;
  export function readFile(path: string): Promise<Buffer>;
  export function writeFile(
    path: string,
    data: string | Uint8Array,
    encoding?: BufferEncoding
  ): Promise<void>;
  export function rm(
    path: string,
    options?: { force?: boolean; recursive?: boolean }
  ): Promise<void>;
}

declare module "node:os" {
  export function tmpdir(): string;
  export function homedir(): string;
  export function platform(): string;
}

declare module "node:path" {
  export function dirname(p: string): string;
  export function basename(p: string, suffix?: string): string;
  export function extname(p: string): string;
  export function join(...paths: string[]): string;
  export function resolve(...paths: string[]): string;
}
