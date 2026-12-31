/**
 * Typed HTTP client for the native Rust `ts5250-server` loopback contract.
 * Enforces explicit loopback `Origin` headers and never includes secrets in error messages.
 */

export interface AccessState {
  mode: string;
  user: unknown;
}

export interface SettingsSystem {
  id: string;
  label: string;
  endpoint: {
    host: string;
    port: number;
    security: "plaintext" | "tls";
    [key: string]: unknown;
  };
  signon_user?: string | null;
  auto_signon?: boolean;
  [key: string]: unknown;
}

export interface SettingsSession {
  id: string;
  label: string;
  system: string;
  kind: "display" | "tn3270" | "vt" | "printer";
  ccsid?: number | null;
  device?: string | null;
  display_options?: Record<string, unknown>;
  printer_options?: Record<string, unknown>;
  [key: string]: unknown;
}

export interface SettingsConfiguration {
  systems: SettingsSystem[];
  sessions: unknown[];
  [key: string]: unknown;
}

export interface SettingsResponse {
  version: string;
  configuration: SettingsConfiguration;
}

export class NativeHttpError extends Error {
  constructor(
    public readonly status: number,
    public readonly route: string,
    public readonly detail?: string
  ) {
    super(
      detail
        ? `Native server HTTP ${status} on ${route} (${detail})`
        : `Native server HTTP ${status} on ${route}`
    );
  }
}

export class NativeServerClient {
  private readonly baseUrl: string;
  private readonly originHeader: string;

  constructor(
    port: number,
    private readonly timeoutMs = 10_000,
    private readonly bearerToken?: string
  ) {
    if (!Number.isInteger(port) || port < 1 || port > 65535) {
      throw new Error("Invalid native server port");
    }
    this.originHeader = `http://127.0.0.1:${port}`;
    this.baseUrl = this.originHeader;
  }

  private headers(
    hasBody: boolean,
    originOverride?: string,
    extra?: Record<string, string>
  ): Record<string, string> {
    const out: Record<string, string> = {};
    if (this.bearerToken) {
      out["Authorization"] = `Bearer ${this.bearerToken}`;
    } else {
      out["Origin"] = originOverride ?? this.originHeader;
    }
    if (hasBody) {
      out["Content-Type"] = "application/json";
    }
    if (extra) {
      Object.assign(out, extra);
    }
    return out;
  }

  private async requestJson<T>(
    method: string,
    path: string,
    body?: unknown,
    originOverride?: string,
    extraHeaders?: Record<string, string>
  ): Promise<T> {
    const res = await fetch(`${this.baseUrl}${path}`, {
      method,
      headers: this.headers(body !== undefined, originOverride, extraHeaders),
      body: body !== undefined ? JSON.stringify(body) : undefined,
      signal: AbortSignal.timeout(this.timeoutMs),
    });
    if (!res.ok) {
      let detail: string | undefined;
      try {
        const errBody = (await res.json()) as { code?: unknown; error?: unknown };
        const code = typeof errBody.code === "string" ? errBody.code : undefined;
        const msg = typeof errBody.error === "string" ? errBody.error : undefined;
        if (code && msg) detail = `${code}: ${msg}`;
        else detail = code ?? msg;
      } catch {
        // ignore non-JSON error body
      }
      throw new NativeHttpError(res.status, path, detail);
    }
    if (res.status === 204) {
      return undefined as T;
    }
    return (await res.json()) as T;
  }

  /** Verify `/healthz` reports `{"status":"ok"}`. */
  async healthz(): Promise<{ status: string }> {
    return this.requestJson<{ status: string }>("GET", "/healthz");
  }

  /** Query `/api/access` to inspect active authority mode. */
  async getAccess(originOverride?: string): Promise<AccessState> {
    return this.requestJson<AccessState>("GET", "/api/access", undefined, originOverride);
  }

  /** Read current settings configuration and optimistic-concurrency version token. */
  async getSettings(scope?: "personal" | "shared"): Promise<SettingsResponse> {
    const path = scope ? `/api/settings?scope=${encodeURIComponent(scope)}` : "/api/settings";
    return this.requestJson<SettingsResponse>("GET", path);
  }

  /** Save settings configuration with optimistic-concurrency version check (409 on conflict). */
  async putSettings(
    version: string,
    configuration: SettingsConfiguration,
    scope?: "personal" | "shared"
  ): Promise<{ version: string }> {
    const path = scope ? `/api/settings?scope=${encodeURIComponent(scope)}` : "/api/settings";
    return this.requestJson<{ version: string }>("PUT", path, { version, configuration });
  }

  /** Store a shared password credential for a system in `rs5250-server`. */
  async putCredential(systemId: string, password: string): Promise<void> {
    await this.requestJson<unknown>(
      "PUT",
      `/api/settings/credentials/${encodeURIComponent(systemId)}`,
      { kind: "password", password }
    );
  }

  /** Delete a stored shared credential for a system in `rs5250-server`. */
  async deleteCredential(systemId: string): Promise<void> {
    await this.requestJson<unknown>(
      "DELETE",
      `/api/settings/credentials/${encodeURIComponent(systemId)}`
    );
  }

  /** Fetch the root HTML served from `ui/dist` (existing Vue UI). */
  async fetchRootHtml(): Promise<string> {
    const res = await fetch(`${this.baseUrl}/`, {
      signal: AbortSignal.timeout(this.timeoutMs),
    });
    if (!res.ok) {
      throw new NativeHttpError(res.status, "/");
    }
    return await res.text();
  }

  /** Open a direct local TN5250 terminal connection against the given host/port. */
  async connectLocalTerminal(params: {
    host: string;
    port: number;
    ccsid: number;
    size: "normal" | "wide";
    profile: "standard" | "enhanced";
  }): Promise<{ handle: string; [key: string]: unknown }> {
    return this.requestJson("POST", "/api/terminal", params);
  }

  /** Fetch current direct local terminal snapshot using its `x-ts5250-connection` handle. */
  async getLocalTerminal(handle: string): Promise<Record<string, unknown>> {
    return this.requestJson("GET", "/api/terminal", undefined, undefined, {
      "x-ts5250-connection": handle,
    });
  }

  /** Disconnect active direct local terminal session using its `x-ts5250-connection` handle. */
  async disconnectLocalTerminal(handle: string): Promise<Record<string, unknown>> {
    return this.requestJson("DELETE", "/api/terminal", undefined, undefined, {
      "x-ts5250-connection": handle,
    });
  }
}
