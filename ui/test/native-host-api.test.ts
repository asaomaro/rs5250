import { describe, expect, test } from "bun:test";
import {
  HostApiCancelledError,
  HostApiError,
  NativeHostApi,
  buildHostCredentials,
  classifyHostError,
  decodeSpoolPages,
  parseHostTarget
} from "../src/native/host-api.js";
import { authStore } from "../src/stores/auth.js";
import { hostCredentialsStore } from "../src/stores/hostCredentials.js";
import { workspaceStore } from "../src/stores/workspace.js";

describe("native host-api", () => {
  test("parseHostTarget accepts only shared/personal refs", () => {
    expect(parseHostTarget("shared:ibmi1")).toEqual({
      system: "ibmi1",
      selection: { scope: "shared" }
    });
    expect(parseHostTarget("personal:dev1")).toEqual({
      system: "dev1",
      selection: { scope: "personal" }
    });
    expect(() => parseHostTarget("own:legacy")).toThrow(HostApiError);
    expect(() => parseHostTarget("bad")).toThrow(HostApiError);
  });

  test("buildHostCredentials enforces shared-only stored credentials and mutual exclusion", () => {
    expect(
      buildHostCredentials("personal", { user: " ALICE ", password: "pw", useStored: false })
    ).toEqual({ user: "ALICE", password: "pw" });

    expect(
      buildHostCredentials("shared", { user: "ALICE", password: "ignored", useStored: true })
    ).toEqual({ user: "ALICE", use_stored_credential: true });

    expect(() =>
      buildHostCredentials("personal", { user: "ALICE", password: "", useStored: true })
    ).toThrow(HostApiError);

    expect(() =>
      buildHostCredentials("personal", { user: "   ", password: "pw", useStored: false })
    ).toThrow(HostApiError);

    expect(() =>
      buildHostCredentials("personal", { user: "ALICE", password: "", useStored: false })
    ).toThrow(HostApiError);
  });

  test("classifyHostError handles both ApiError and HostApiError::Host envelopes without leaking secrets", () => {
    const e401 = classifyHostError(401, { code: "UNAUTHORIZED", error: "auth" });
    expect(e401.status).toBe(401);
    expect(e401.message).toContain("再ログイン");

    const e409 = classifyHostError(409, { code: "CONFLICT", error: "trust required" });
    expect(e409.code).toBe("CONFLICT");
    expect(e409.message).toContain("平文");

    const e422 = classifyHostError(422, {
      error: { code: "HOST_REJECTED", message: "refused", kind: "rejected", phase: "signon" }
    });
    expect(e422.code).toBe("HOST_REJECTED");

    const e504 = classifyHostError(504, {
      error: { code: "HOST_TIMEOUT", message: "timeout", kind: "timeout", phase: "connect" }
    });
    expect(e504.code).toBe("HOST_TIMEOUT");
  });

  test("NativeHostApi posts to native /api/host/* paths and maps AbortError to HostApiCancelledError", async () => {
    const seen: { url: string; body: unknown; thisVal: unknown }[] = [];
    const fakeFetch = (async function (this: unknown, input: RequestInfo | URL, init?: RequestInit) {
      if (init?.signal?.aborted) {
        const err = new Error("aborted");
        err.name = "AbortError";
        throw err;
      }
      seen.push({ url: String(input), body: JSON.parse(String(init?.body)), thisVal: this });
      return new Response(JSON.stringify({ entries: [], completion: "complete", cleanup: "closed" }), {
        status: 200,
        headers: { "content-type": "application/json" }
      });
    }) as typeof fetch;

    const api = new NativeHostApi("", fakeFetch);
    await api.listObjects("shared:sys1", { user: "U", password: "P" }, { library: "QSYS" });
    expect(seen).toHaveLength(1);
    expect(seen[0]!.thisVal).toBeUndefined();
    expect(seen[0]!.url).toBe("/api/host/lists/objects");
    expect(seen[0]!.body).toEqual({
      system: "sys1",
      selection: { scope: "shared" },
      credentials: { user: "U", password: "P" },
      library: "QSYS"
    });

    const ac = new AbortController();
    ac.abort();
    await expect(
      api.runCommand("shared:sys1", { user: "U", password: "P" }, { command: "DSPLIBL" }, ac.signal)
    ).rejects.toBeInstanceOf(HostApiCancelledError);
  });

  test("decodeSpoolPages handles UTF-8 pages and SCS/EBCDIC form-feeds", () => {
    const utf8 = decodeSpoolPages(btoa("PAGE1\fPAGE2"));
    expect(utf8).toHaveLength(2);
    expect(utf8[0]!.lines).toEqual(["PAGE1"]);
    expect(utf8[1]!.lines).toEqual(["PAGE2"]);

    // EBCDIC "AB" (0xC1 0xC2) + NL (0x15) + "1" (0xF1) + FF (0x0C) + "Z" (0xE9)
    const scsBytes = String.fromCharCode(0xc1, 0xc2, 0x15, 0xf1, 0x0c, 0xe9);
    const scs = decodeSpoolPages(btoa(scsBytes));
    expect(scs).toHaveLength(2);
    expect(scs[0]!.lines).toEqual(["AB", "1"]);
    expect(scs[1]!.lines).toEqual(["Z"]);
  });

  test("hostCredentialsStore clears credentials, aborts in-flight calls, and closes host tabs on auth identity change", () => {
    authStore.loaded = true;
    authStore.enabled = true;
    authStore.user = { username: "alice", role: "admin" };

    const draft = hostCredentialsStore.forSystem("shared:sys1");
    draft.user = "ALICE";
    draft.password = "TOPSECRET_99";
    expect(hostCredentialsStore.isReady("shared:sys1")).toBe(true);

    const ac = new AbortController();
    hostCredentialsStore.trackAbort(ac);
    workspaceStore.addSession("sql:query@shared:sys1", "shared:sys1");
    expect(workspaceStore.groupOf("sql:query@shared:sys1")).toBeDefined();

    // Simulate logout -> authStore.identity changes synchronously.
    authStore.user = undefined;

    expect(ac.signal.aborted).toBe(true);
    expect(hostCredentialsStore.isReady("shared:sys1")).toBe(false);
    expect(hostCredentialsStore.forSystem("shared:sys1").password).toBe("");
    expect(workspaceStore.groupOf("sql:query@shared:sys1")).toBeUndefined();
  });
});
