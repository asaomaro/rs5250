import { describe, test } from "node:test";
import assert from "node:assert/strict";
import { randomBytes } from "node:crypto";
import { mkdtempSync, readdirSync, rmSync, statSync } from "node:fs";
import { createServer, type AddressInfo, type Server } from "node:net";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { ServiceManager } from "../src/serviceManager.js";
import { NativeHttpError, NativeServerClient } from "../src/nativeClient.js";
import { ExtensionSecretCrypto } from "../src/secretCrypto.js";
import { createRefCountedService, Rs5250EditorProvider } from "../src/rs5250EditorProvider.js";
import { serializeDocument } from "../src/schema.js";

const REPO_ROOT = resolve(import.meta.dirname, "..", "..");
const SERVER_BIN = join(REPO_ROOT, "target", "debug", "rs5250-server");
const WEB_ROOT = join(REPO_ROOT, "ui", "dist");

describe("native rs5250-server integration (Node-free PATH)", () => {
  test("launches real rs5250-server, serves Vue ui/dist, enforces Origin & settings concurrency, and shuts down cleanly", async () => {
    const scratch = mkdtempSync(join(tmpdir(), "rs5250-vscode-int-"));
    const lockFile = join(scratch, "service.json");
    const stateDir = join(scratch, "state");
    const nodeFreeEnv: NodeJS.ProcessEnv = {
      PATH: "/no-node-runtime",
      TS5250_STATE_KEY: randomBytes(32).toString("hex"),
    };

    const win1 = new ServiceManager({
      lockFilePath: lockFile,
      serverBinaryPath: SERVER_BIN,
      webRootPath: WEB_ROOT,
      stateDirPath: stateDir,
      windowId: "window-1",
      buildId: "test-build-1",
      env: nodeFreeEnv,
    });
    const win2 = new ServiceManager({
      lockFilePath: lockFile,
      serverBinaryPath: SERVER_BIN,
      webRootPath: WEB_ROOT,
      stateDirPath: stateDir,
      windowId: "window-2",
      buildId: "test-build-1",
      env: nodeFreeEnv,
    });

    try {
      // Window 1 and Window 2 serialize concurrent acquire() calls via service.json.lock without spawning duplicates.
      const [first, concurrent, second] = await Promise.all([
        win1.acquire(),
        win1.acquire(),
        win2.acquire(),
      ]);
      assert.ok(first.port > 0);
      assert.equal(concurrent.port, first.port);
      assert.equal(concurrent.pid, first.pid);
      assert.equal(second.port, first.port);
      assert.equal(second.pid, first.pid);
      if (process.platform !== "win32") {
        assert.equal(statSync(stateDir).mode & 0o777, 0o700);
      }
      // Atomic writeLock and exclusive lock must not leave stray temp/lock files behind.
      assert.equal(
        readdirSync(scratch).filter((name) => name.includes(".tmp.") || name.endsWith(".lock")).length,
        0
      );

      const client = new NativeServerClient(first.port);

      // 1. Health & real built Vue UI asset delivery
      const health = await client.healthz();
      assert.equal(health.status, "ok");
      const rootHtml = await client.fetchRootHtml();
      assert.ok(rootHtml.includes('<div id="app">'));

      // 2. Loopback Origin enforcement
      const access = await client.getAccess();
      assert.equal(access.mode, "local");
      let badOriginStatus = 0;
      try {
        await client.getAccess("https://evil.example");
      } catch (err) {
        if (err instanceof NativeHttpError) badOriginStatus = err.status;
      }
      assert.equal(badOriginStatus, 403);

      // 3. Native settings CRUD & optimistic-concurrency conflict (409)
      const initial = await client.getSettings();
      const updated = await client.putSettings(initial.version, {
        systems: [
          {
            id: "vscode-test",
            label: "VS Code Test System",
            endpoint: { host: "127.0.0.1", port: 23, security: "plaintext" },
          },
        ],
        sessions: [],
      });
      assert.notEqual(updated.version, initial.version);
      const reloaded = await client.getSettings();
      assert.equal(reloaded.version, updated.version);
      assert.equal(reloaded.configuration.systems.length, 1);

      let conflictStatus = 0;
      try {
        await client.putSettings(initial.version, reloaded.configuration);
      } catch (err) {
        if (err instanceof NativeHttpError) conflictStatus = err.status;
      }
      assert.equal(conflictStatus, 409);

      // 3b. Real local synthetic TN5250 host connect -> snapshot -> disconnect -> 404
      const mockTn5250: Server = createServer((socket) => {
        const IAC = 0xff, DO = 0xfd, WILL = 0xfb, SB = 0xfa, SE = 0xf0;
        const OPT_BIN = 0x00, OPT_TTYPE = 0x18, OPT_EOR = 0x19;
        let stage = 0;
        socket.write(Buffer.from([IAC, DO, OPT_TTYPE]));
        socket.on("data", () => {
          if (stage === 0) {
            stage = 1;
            socket.write(Buffer.from([IAC, SB, OPT_TTYPE, 0x01, IAC, SE]));
          } else if (stage === 1) {
            stage = 2;
            socket.write(Buffer.from([IAC, DO, OPT_EOR, IAC, WILL, OPT_EOR, IAC, DO, OPT_BIN, IAC, WILL, OPT_BIN]));
          } else if (stage === 2) {
            stage = 3;
            // GDS opcode=2 (Put/Get): ESC Clear Unit, ESC WTD (CC2=0x08), SBA(1,1) "OK" (EBCDIC 0xd6,0xd2)
            const wtd = Buffer.from([
              0x00, 0x15, 0x12, 0xa0, 0x00, 0x00, 0x04, 0x00, 0x00, 0x02,
              0x04, 0x40,
              0x04, 0x11, 0x00, 0x08,
              0x11, 0x01, 0x01,
              0xd6, 0xd2,
              IAC, 0xef,
            ]);
            // GDS opcode=2: ESC Read MDT Fields (0x52)
            const readMdt = Buffer.from([
              0x00, 0x0e, 0x12, 0xa0, 0x00, 0x00, 0x04, 0x00, 0x00, 0x02,
              0x04, 0x52, 0x00, 0x00,
              IAC, 0xef,
            ]);
            socket.write(Buffer.concat([wtd, readMdt]));
          }
        });
      });
      await new Promise<void>((resolveListen) => mockTn5250.listen(0, "127.0.0.1", resolveListen));
      const mockPort = (mockTn5250.address() as AddressInfo).port;
      try {
        const started = await client.connectLocalTerminal({
          host: "127.0.0.1",
          port: mockPort,
          ccsid: 37,
          size: "normal",
          profile: "standard",
        });
        assert.equal(typeof started.handle, "string");
        assert.ok(started.handle.length > 0);

        let snap: Record<string, unknown> = {};
        let firstTwo = "";
        const deadline = Date.now() + 3_000;
        while (Date.now() < deadline) {
          snap = await client.getLocalTerminal(started.handle);
          const view = snap.view as { cells?: [string, ...unknown[]][] } | undefined;
          if (snap.state === "open" && view?.cells && view.cells.length >= 2) {
            firstTwo = `${view.cells[0]?.[0] ?? ""}${view.cells[1]?.[0] ?? ""}`;
            if (firstTwo === "OK") break;
          }
          await new Promise((r) => setTimeout(r, 50));
        }
        assert.equal(snap.state, "open");
        assert.equal(firstTwo, "OK");

        await client.disconnectLocalTerminal(started.handle);
        let goneStatus = 0;
        try {
          await client.getLocalTerminal(started.handle);
        } catch (err) {
          if (err instanceof NativeHttpError) goneStatus = err.status;
        }
        assert.equal(goneStatus, 404);
      } finally {
        mockTn5250.close();
      }

      // 4. Custom Editor provider hosts real loopback server in strict-CSP Webview
      const map = new Map<string, string>();
      const crypto = await ExtensionSecretCrypto.fromSecretStorage({
        async get(k) { return map.get(k); },
        async store(k, v) { map.set(k, v); },
      });
      const svc = createRefCountedService(
        async () => ({ port: second.port }),
        async () => { await win2.release(); }
      );
      const provider = new Rs5250EditorProvider({
        secretCrypto: crypto,
        acquireService: svc.acquire,
        releaseService: svc.release,
        log: () => {},
      });
      let disposePanel: (() => void) | undefined;
      let messageListener: ((msg: unknown) => void) | undefined;
      const posted: Array<Record<string, unknown>> = [];
      const panel = {
        title: "",
        webview: {
          options: {},
          html: "",
          onDidReceiveMessage(cb: (msg: unknown) => void) {
            messageListener = cb;
            return { dispose() { messageListener = undefined; } };
          },
          postMessage(msg: unknown) {
            posted.push(msg as Record<string, unknown>);
            return true;
          },
        },
        onDidDispose(cb: () => void) { disposePanel = cb; },
      };
      const encryptedPassword = crypto.encrypt("TestPass123!");
      const docContent = serializeDocument({
        version: 1,
        kind: "display",
        label: "Demo 5250",
        host: "127.0.0.1",
        port: 23,
        security: "plaintext",
        protocol: "tn5250",
        ccsid: 930,
        screenSize: "27x132",
        enhanced: true,
        katakanaVariant: "katakana-ex",
        deviceNameRetry: true,
        watermark: { text: "DEMO", enabled: true },
        encryptedPassword,
      });
      await provider.resolveCustomTextEditor(
        {
          uri: { fsPath: join(scratch, "demo.rs5250emu") },
          getText: () => docContent,
        },
        panel
      );
      assert.ok(panel.webview.html.includes(`http://127.0.0.1:${first.port}/embed.html?app=emulator`));
      assert.equal(panel.webview.html.includes("TestPass123!"), false);

      // Verify embed.html is actually served by rs5250-server with vscode-file: in frame-ancestors.
      const embedRes = await fetch(`http://127.0.0.1:${first.port}/embed.html?app=emulator`);
      assert.equal(embedRes.status, 200);
      assert.ok((embedRes.headers.get("content-security-policy") ?? "").includes("vscode-file:"));

      // ready -> loaded (no auto-connect), then connect -> syncs shared settings/credential and sends connect with refs.
      messageListener?.({ type: "ready" });
      messageListener?.({ type: "connect" });
      await new Promise((r) => setTimeout(r, 80));
      assert.deepEqual(posted.map((p) => p.type), ["loaded", "connect"]);
      const connectPayload = posted[1]?.payload as Record<string, unknown>;
      assert.ok(String(connectPayload.systemRef).startsWith("shared:"));
      assert.ok(String(connectPayload.sessionRef).startsWith("shared:"));

      // Document sync upserted system/session into rs5250-server shared settings (not duplicating into personal) and stored credential.
      const personalSettings = await client.getSettings("personal");
      assert.equal(personalSettings.configuration.systems.length, 1);
      assert.equal(personalSettings.configuration.systems[0]?.id, "vscode-test");
      const sharedSettings = await client.getSettings("shared");
      assert.equal(sharedSettings.configuration.systems.length, 1);
      assert.equal(sharedSettings.configuration.systems[0]?.label, "Demo 5250");
      assert.equal(sharedSettings.configuration.systems[0]?.auto_signon, true);
      assert.equal(sharedSettings.configuration.sessions.length, 1);
      const syncedSystemId = sharedSettings.configuration.systems[0]!.id;
      const credRes = await fetch(
        `http://127.0.0.1:${first.port}/api/settings/credentials/${encodeURIComponent(syncedSystemId)}`,
        { headers: { Origin: `http://127.0.0.1:${first.port}` } }
      );
      assert.equal(credRes.status, 200);
      const credBody = (await credRes.json()) as { present?: boolean };
      assert.equal(credBody.present, true);

      // Disposing panel releases window 2; server MUST remain alive while window 1 still holds a ref.
      disposePanel?.();
      await new Promise((r) => setTimeout(r, 150));
      assert.equal((await client.healthz()).status, "ok");

      // Releasing window 1 shuts down rs5250-server cleanly (exit 0).
      win1.heartbeat();
      const stopped = await win1.release();
      assert.equal(stopped.stopped, true);
      assert.equal(stopped.exitCode, 0);
    } finally {
      await win2.release().catch(() => {});
      await win1.release().catch(() => {});
      rmSync(scratch, { recursive: true, force: true });
    }
  });
});
