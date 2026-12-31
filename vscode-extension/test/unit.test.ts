import { describe, test } from "node:test";
import assert from "node:assert/strict";
import { registerHooks } from "node:module";
import { createServer as createHttpServer, type IncomingMessage, type ServerResponse } from "node:http";
import type { AddressInfo } from "node:net";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, utimesSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { kindFromFilename, parseDocument, serializeDocument, type Rs5250Document } from "../src/schema.js";
import { ExtensionSecretCrypto, type SecretStorageLike } from "../src/secretCrypto.js";
import { buildWebviewHtml } from "../src/webviewHtml.js";
import {
  buildInitialPath,
  createRefCountedService,
  Rs5250EditorProvider,
  syncDocumentToServer,
  upsertSystemAndSession,
} from "../src/rs5250EditorProvider.js";
import type { SettingsConfiguration } from "../src/nativeClient.js";
import { ServiceManager } from "../src/serviceManager.js";
import { EXTENSION_MODE_PRODUCTION, resolveNativePaths } from "../src/paths.js";

function memorySecrets(): SecretStorageLike {
  const map = new Map<string, string>();
  return {
    async get(key) { return map.get(key); },
    async store(key, val) { map.set(key, val); },
  };
}

describe("schema.ts", () => {
  test("infers native .rs5250* kinds and rejects legacy .ts5250*", () => {
    assert.equal(kindFromFilename("work.rs5250emu"), "display");
    assert.equal(kindFromFilename("work.rs5250prt"), "printer");
    assert.equal(kindFromFilename("work.rs5250spl"), "spool");
    assert.equal(kindFromFilename("work.rs5250sql"), "sql");
    assert.equal(kindFromFilename("work.rs5250ifs"), "ifs");
    assert.throws(() => kindFromFilename("legacy.ts5250emu"));
  });

  test("roundtrips valid v1 document and rejects unknown/invalid fields", () => {
    const doc: Rs5250Document = {
      version: 1,
      kind: "display",
      label: "Main Host",
      host: "127.0.0.1",
      port: 23,
      security: "plaintext",
      protocol: "tn5250",
      ccsid: 939,
    };
    const text = serializeDocument(doc);
    assert.deepEqual(parseDocument(text), doc);

    assert.throws(() => parseDocument('{"version":2,"kind":"display","label":"x","host":"127.0.0.1","port":23,"security":"plaintext"}'));
    assert.throws(() => parseDocument('{"version":1,"kind":"display","label":"x","host":"127.0.0.1","port":23,"security":"plaintext","extra":1}'));
    assert.throws(() => parseDocument('{"version":1,"kind":"display","label":"x","host":"127.0.0.1","port":70000,"security":"plaintext"}'));
    assert.throws(() => parseDocument("not-json"));
  });
});

describe("secretCrypto.ts", () => {
  test("encrypts/decrypts with AES-256-GCM and rejects tampered ciphertext", async () => {
    const crypto = await ExtensionSecretCrypto.fromSecretStorage(memorySecrets());
    const enc = crypto.encrypt("S3cretPass!");
    assert.equal(enc.startsWith("enc:v1:"), true);
    assert.equal(enc.includes("S3cretPass!"), false);
    assert.equal(crypto.decrypt(enc), "S3cretPass!");

    const tampered = "enc:v1:" + Buffer.from(enc.slice(7), "base64").map((b, i) => (i === 20 ? b ^ 0xff : b)).toString("base64");
    assert.throws(() => crypto.decrypt(tampered));
    assert.throws(() => crypto.decrypt("plain:abc"));
  });
});

describe("webviewHtml.ts", () => {
  test("enforces strict CSP, embeds embed.html?app=... with postMessage bridge, allows downloads/modals/popups in sandbox, and escapes HTML metacharacters", () => {
    const html = buildWebviewHtml({ port: 54321, appKind: "sql", title: '<script>alert("x")</script>' });
    assert.ok(html.includes("frame-src http://127.0.0.1:54321;"));
    assert.ok(html.includes("default-src 'none';"));
    assert.ok(html.includes('src="http://127.0.0.1:54321/embed.html?app=sql"'));
    assert.ok(html.includes('allow="local-fonts"'));
    assert.ok(html.includes("acquireVsCodeApi()"));
    assert.ok(html.includes("iframe.contentWindow.postMessage"));
    assert.ok(html.includes('sandbox="allow-scripts allow-same-origin allow-forms allow-downloads allow-modals allow-popups"'));
    assert.ok(html.includes("&lt;script&gt;alert(&quot;x&quot;)&lt;/script&gt;"));
    assert.equal(html.includes('<script>alert("x")</script>'), false);
    assert.throws(() => buildWebviewHtml({ port: 0, title: "bad" }));
  });

  test("derives CSP frame-src origin from externalUrl for Remote VS Code and rejects unsafe schemes", () => {
    const html = buildWebviewHtml({
      port: 41234,
      appKind: "emulator",
      title: "Remote Session",
      externalUrl: "https://codespace-41234.app.github.dev/embed.html?app=emulator",
    });
    assert.ok(html.includes("frame-src https://codespace-41234.app.github.dev;"));
    assert.ok(html.includes('src="https://codespace-41234.app.github.dev/embed.html?app=emulator"'));
    assert.throws(() =>
      buildWebviewHtml({ port: 41234, title: "Bad", externalUrl: "javascript:alert(1)" })
    );
    assert.throws(() =>
      buildWebviewHtml({ port: 41234, title: "Bad", externalUrl: "not-a-url" })
    );
  });
});

describe("createRefCountedService & Rs5250EditorProvider", () => {
  test("rolls back count on failed acquire and ignores unmatched release", async () => {
    let acquires = 0;
    let releases = 0;
    let shouldFail = true;
    const svc = createRefCountedService(
      async () => {
        acquires += 1;
        if (shouldFail) throw new Error("boot failed");
        return { port: 40000 };
      },
      async () => { releases += 1; }
    );

    await svc.release();
    assert.equal(releases, 0);
    await assert.rejects(() => svc.acquire(), /boot failed/);
    assert.equal(svc.count(), 0);
    assert.equal(acquires, 1);

    shouldFail = false;
    await svc.acquire();
    await svc.acquire();
    assert.equal(svc.count(), 2);
    await svc.release();
    assert.equal(releases, 0);
    await svc.release();
    assert.equal(releases, 1);
    assert.equal(svc.count(), 0);
  });

  test("provider mounts single-app embed.html, sends loaded on ready without auto-connect, syncs on connect, updates encrypted password, and releases once on dispose", async () => {
    const crypto = await ExtensionSecretCrypto.fromSecretStorage(memorySecrets());
    let released = 0;
    const syncedCalls: Array<{ port: number; doc: Rs5250Document; password?: string }> = [];
    const logs: string[] = [];
    const posted: Array<Record<string, unknown>> = [];
    let messageListener: ((message: unknown) => void) | undefined;
    const provider = new Rs5250EditorProvider({
      secretCrypto: crypto,
      acquireService: async () => ({ port: 41234 }),
      releaseService: async () => { released += 1; },
      log: (m) => { logs.push(m); },
      syncDocument: async (port, doc, password) => {
        syncedCalls.push({ port, doc, password });
        return { systemId: doc.systemId ?? "sys-1", sessionId: doc.sessionId, scope: password ? "shared" : "personal" };
      },
    });
    const encryptedPassword = crypto.encrypt("TopSecret99");
    const doc: Rs5250Document = {
      version: 1,
      kind: "sql",
      label: "SQL Session",
      host: "127.0.0.1",
      port: 8471,
      security: "plaintext",
      protocol: "tn5250",
      deviceName: "DEV01",
      ccsid: 939,
      user: "QUSER",
      encryptedPassword,
      systemId: "sys-1",
      sessionId: "sess-2",
    };
    const docText = serializeDocument(doc);
    const initialPath = buildInitialPath(doc);
    assert.equal(
      initialPath,
      "/?kind=sql&systemId=sys-1&sessionId=sess-2&host=127.0.0.1&port=8471&security=plaintext&label=SQL+Session&protocol=tn5250&deviceName=DEV01&ccsid=939&user=QUSER"
    );
    assert.equal(initialPath.includes("TopSecret99"), false);
    assert.equal(initialPath.includes("enc:v1:"), false);

    let disposeCb: (() => void) | undefined;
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
      onDidDispose(cb: () => void) { disposeCb = cb; },
    };
    const parsed = await provider.resolveCustomTextEditor(
      { uri: { fsPath: "/tmp/test.rs5250sql" }, getText: () => docText },
      panel
    );
    assert.ok(parsed);
    assert.equal(panel.title, "test");
    assert.ok(panel.webview.html.includes("http://127.0.0.1:41234/embed.html?app=sql"));
    assert.equal(panel.webview.html.includes("TopSecret99"), false);
    assert.equal(syncedCalls.length, 0, "must not auto-connect before user clicks Connect");

    // 1. ready -> loaded (no user/password leaked for REST app sql)
    messageListener?.({ type: "ready" });
    await new Promise((r) => setTimeout(r, 20));
    assert.equal(posted.length, 1);
    assert.equal(posted[0]?.type, "loaded");
    const loadedPayload = posted[0]?.payload as Record<string, unknown>;
    assert.equal(loadedPayload.app, "sql");
    assert.equal(loadedPayload.host, "127.0.0.1");
    assert.equal("password" in loadedPayload, false);

    // 2. connect -> syncDocumentToServer called with decrypted password, connect message sent with systemRef
    messageListener?.({ type: "connect" });
    await new Promise((r) => setTimeout(r, 20));
    assert.equal(syncedCalls.length, 1);
    assert.equal(syncedCalls[0]?.password, "TopSecret99");
    assert.equal(logs.join("\n").includes("TopSecret99"), false);
    assert.equal(posted.length, 2);
    assert.equal(posted[1]?.type, "connect");
    const connectPayload = posted[1]?.payload as Record<string, unknown>;
    assert.equal(connectPayload.systemRef, "shared:sys-1");
    assert.equal("sessionRef" in connectPayload, false);

    const updated = provider.updateEncryptedPassword(parsed, "AnotherSecret!");
    assert.equal(updated.includes("AnotherSecret!"), false);
    assert.equal(crypto.decrypt(parseDocument(updated).encryptedPassword!), "AnotherSecret!");

    disposeCb?.();
    disposeCb?.();
    assert.equal(released, 1);
  });

  test("provider resolves external URI via asExternalUri and reacts to onDidChangeTextDocument until disposed", async () => {
    const crypto = await ExtensionSecretCrypto.fromSecretStorage(memorySecrets());
    let changeListener: ((event: { document: { uri: { fsPath: string }; getText(): string } }) => void) | undefined;
    let listenerDisposed = 0;
    const posted: Array<Record<string, unknown>> = [];

    const provider = new Rs5250EditorProvider({
      secretCrypto: crypto,
      acquireService: async () => ({ port: 45678 }),
      releaseService: async () => {},
      log: () => {},
      asExternalUri: async (target) =>
        target.replace("http://127.0.0.1:45678", "https://remote-45678.example.dev"),
      onDidChangeTextDocument: (listener) => {
        changeListener = listener;
        return {
          dispose() {
            listenerDisposed += 1;
            changeListener = undefined;
          },
        };
      },
    });

    let currentText = serializeDocument({
      version: 1,
      kind: "display",
      label: "First Label",
      host: "ibmi.local",
      port: 992,
      security: "tls",
      protocol: "tn5250",
    });
    const doc2 = serializeDocument({
      version: 1,
      kind: "display",
      label: "Updated Label",
      host: "ibmi.local",
      port: 992,
      security: "tls",
      protocol: "tn3270",
    });

    let disposeCb: (() => void) | undefined;
    const panel = {
      title: "",
      webview: {
        options: {},
        html: "",
        postMessage(msg: unknown) {
          posted.push(msg as Record<string, unknown>);
          return true;
        },
      },
      onDidDispose(cb: () => void) { disposeCb = cb; },
    };

    const docHandle = { uri: { fsPath: "/tmp/remote.rs5250emu" }, getText: () => currentText };
    await provider.resolveCustomTextEditor(docHandle, panel);
    assert.ok(panel.webview.html.includes("frame-src https://remote-45678.example.dev;"));
    assert.ok(panel.webview.html.includes("https://remote-45678.example.dev/embed.html?app=emulator"));
    assert.ok(changeListener, "onDidChangeTextDocument listener should be registered");

    // Unrelated document change is ignored.
    changeListener({ document: { uri: { fsPath: "/tmp/other.rs5250emu" }, getText: () => doc2 } });
    await new Promise((r) => setTimeout(r, 20));
    assert.equal(posted.length, 0);

    // External edit to the same document sends updated loaded payload to embed.html.
    currentText = doc2;
    changeListener({ document: docHandle });
    await new Promise((r) => setTimeout(r, 20));
    assert.equal(posted.length, 1);
    assert.equal(posted[0]?.type, "loaded");
    assert.equal((posted[0]?.payload as Record<string, unknown>).terminal, "3270");

    // Disposing panel cleans up change listener.
    disposeCb?.();
    assert.equal(listenerDisposed, 1);
    assert.equal(changeListener, undefined);
  });

  test("disposing panel before acquireService resolves does not leak ref-count", async () => {
    const crypto = await ExtensionSecretCrypto.fromSecretStorage(memorySecrets());
    let resolveAcquire!: (value: { port: number }) => void;
    let rawReleases = 0;
    const svc = createRefCountedService(
      () => new Promise<{ port: number }>((resolve) => { resolveAcquire = resolve; }),
      async () => { rawReleases += 1; }
    );
    const provider = new Rs5250EditorProvider({
      secretCrypto: crypto,
      acquireService: svc.acquire,
      releaseService: svc.release,
      log: () => {},
    });
    const docText = serializeDocument({
      version: 1,
      kind: "display",
      label: "Early Close",
      host: "127.0.0.1",
      port: 23,
      security: "plaintext",
    });

    let disposeCb: (() => void) | undefined;
    const panel = {
      title: "",
      webview: { options: {}, html: "" },
      onDidDispose(cb: () => void) { disposeCb = cb; },
    };

    const pending = provider.resolveCustomTextEditor(
      { uri: { fsPath: "/tmp/early.rs5250emu" }, getText: () => docText },
      panel
    );
    assert.equal(svc.count(), 1);
    assert.ok(disposeCb, "onDidDispose must be registered before acquireService resolves");

    // User closes the tab while rs5250-server is still booting.
    disposeCb();
    resolveAcquire({ port: 43210 });

    const result = await pending;
    assert.equal(result, undefined);
    assert.equal(svc.count(), 0);
    assert.equal(rawReleases, 1);
    assert.equal(panel.webview.html, "");
  });

  test("unsupported extension renders error HTML without starting server, and invalid JSON posts fileInvalid on ready", async () => {
    const crypto = await ExtensionSecretCrypto.fromSecretStorage(memorySecrets());
    let acquired = 0;
    const posted: Array<Record<string, unknown>> = [];
    let messageListener: ((message: unknown) => void) | undefined;
    const provider = new Rs5250EditorProvider({
      secretCrypto: crypto,
      acquireService: async () => {
        acquired += 1;
        return { port: 41234 };
      },
      releaseService: async () => {},
      log: () => {},
    });

    const unsupportedPanel = {
      title: "",
      webview: { options: {}, html: "" },
      onDidDispose() {},
    };
    const unsupportedResult = await provider.resolveCustomTextEditor(
      { uri: { fsPath: "/tmp/legacy.ts5250emu" }, getText: () => "" },
      unsupportedPanel
    );
    assert.equal(unsupportedResult, undefined);
    assert.equal(acquired, 0);
    assert.equal(unsupportedPanel.webview.options.enableScripts, false);
    assert.ok(unsupportedPanel.webview.html.includes("Unsupported rs5250 document extension"));

    const invalidPanel = {
      title: "",
      webview: {
        options: {},
        html: "",
        onDidReceiveMessage(cb: (m: unknown) => void) {
          messageListener = cb;
          return { dispose() { messageListener = undefined; } };
        },
        postMessage(m: unknown) {
          posted.push(m as Record<string, unknown>);
          return true;
        },
      },
      onDidDispose() {},
    };
    await provider.resolveCustomTextEditor(
      { uri: { fsPath: "/tmp/broken.rs5250emu" }, getText: () => "{invalid-json" },
      invalidPanel
    );
    assert.equal(acquired, 1);
    messageListener?.({ type: "ready" });
    await new Promise((r) => setTimeout(r, 20));
    assert.equal(posted.length, 1);
    assert.equal(posted[0]?.type, "fileInvalid");
    assert.ok(String(posted[0]?.message).includes("Invalid JSON document"));
  });

  test("empty .rs5250emu opens embed.html, handles save (with encrypted password) + connect sequentially, and ignores own CRLF change", async () => {
    const crypto = await ExtensionSecretCrypto.fromSecretStorage(memorySecrets());
    let currentText = "";
    const syncedCalls: Array<{ port: number; doc: Rs5250Document; password?: string }> = [];
    const logs: string[] = [];
    const posted: Array<Record<string, unknown>> = [];
    let messageListener: ((message: unknown) => void) | undefined;
    let changeListener: ((event: { document: { uri: { fsPath: string }; getText(): string } }) => void) | undefined;

    const provider = new Rs5250EditorProvider({
      secretCrypto: crypto,
      acquireService: async () => ({ port: 42345 }),
      releaseService: async () => {},
      log: (m) => { logs.push(m); },
      writeDocument: async (_doc, content) => {
        // Simulate Windows VS Code normalizing LF to CRLF and firing onDidChangeTextDocument.
        currentText = content.replace(/\n/g, "\r\n");
        changeListener?.({ document: docHandle });
      },
      onDidChangeTextDocument: (listener) => {
        changeListener = listener;
        return { dispose() { changeListener = undefined; } };
      },
      syncDocument: async (port, doc, password) => {
        syncedCalls.push({ port, doc, password });
        return { systemId: "sys-pub400", sessionId: "sess-pub400", scope: password ? "shared" : "personal" };
      },
    });

    const docHandle = { uri: { fsPath: "/tmp/pub400.rs5250emu" }, getText: () => currentText };
    const panel = {
      title: "",
      webview: {
        options: {},
        html: "",
        onDidReceiveMessage(cb: (m: unknown) => void) {
          messageListener = cb;
          return { dispose() { messageListener = undefined; } };
        },
        postMessage(m: unknown) {
          posted.push(m as Record<string, unknown>);
          return true;
        },
      },
      onDidDispose() {},
    };

    await provider.resolveCustomTextEditor(docHandle, panel);
    assert.ok(panel.webview.html.includes("http://127.0.0.1:42345/embed.html?app=emulator"));

    // 1. ready on empty file -> loaded with empty host (SettingsForm ready to edit)
    messageListener?.({ type: "ready" });
    await new Promise((r) => setTimeout(r, 20));
    assert.equal(posted.length, 1);
    assert.equal(posted[0]?.type, "loaded");
    assert.deepEqual(posted[0]?.payload, { app: "emulator", host: "", title: "pub400" });

    // 2. save + connect sent back-to-back (as EmbedApp.vue requestConnect() does)
    messageListener?.({
      type: "save",
      payload: {
        host: "pub400.com",
        port: 992,
        tls: true,
        ccsid: 930,
        terminal: "5250",
        screenSize: "27x132",
        user: "MARO",
        password: "MySetupSecret!1",
      },
    });
    messageListener?.({ type: "connect" });
    await new Promise((r) => setTimeout(r, 40));

    // Must not contain plaintext secret in written file or logs.
    assert.equal(currentText.includes("MySetupSecret!1"), false);
    assert.equal(logs.join("\n").includes("MySetupSecret!1"), false);
    const saved = parseDocument(currentText);
    assert.equal(saved.host, "pub400.com");
    assert.equal(saved.security, "tls");
    assert.equal(saved.screenSize, "27x132");
    assert.equal(crypto.decrypt(saved.encryptedPassword!), "MySetupSecret!1");

    // Self-write CRLF change must NOT emit an extra loaded message.
    assert.deepEqual(posted.map((p) => p.type), ["loaded", "saved", "connect"]);
    const connectPayload = posted[2]?.payload as Record<string, unknown>;
    assert.equal(connectPayload.systemRef, "shared:sys-pub400");
    assert.equal(connectPayload.sessionRef, "shared:sess-pub400");
    assert.equal(syncedCalls.length, 1);
    assert.equal(syncedCalls[0]?.password, "MySetupSecret!1");
  });

  test("upsertSystemAndSession preserves unrelated optional fields on existing systems and sessions and sets signon_user", () => {
    const existingConfig: SettingsConfiguration = {
      systems: [
        {
          id: "sys-keep",
          label: "Other System",
          endpoint: { host: "other.local", port: 992, security: "tls", tls_verify: true },
          ccsid: 939,
          spool_ccsid: 5035,
          katakana_variant: "halfwidth",
          ifs_path: "/home/other",
          sql_initial: "SET SCHEMA MYLIB",
          color: "#22aa88",
          signon_user: "OTHERUSR",
          auto_signon: true,
          watermark: "CONFIDENTIAL",
          keep_alive: 60,
          idle_timeout: 300,
        },
        {
          id: "sys-target",
          label: "Old Label",
          endpoint: { host: "ibmi.local", port: 992, security: "tls", tls_verify: true },
          ccsid: 939,
          spool_ccsid: 5035,
          katakana_variant: "fullwidth",
          ifs_path: "/home/dev",
          sql_initial: "SELECT 1 FROM SYSIBM.SYSDUMMY1",
          color: "#3366cc",
          signon_user: "OLDUSER",
          auto_signon: false,
          watermark: "PROD",
          keep_alive: 30,
          idle_timeout: 600,
        },
      ],
      sessions: [
        {
          id: "sess-target",
          label: "Old Session Label",
          system: "sys-target",
          kind: "display",
          ccsid: 939,
          device: "DSP01",
          display_options: { size: "wide", profile: "enhanced" },
          watermark: "SESSION-WM",
          keep_alive: 45,
          idle_timeout: 120,
          katakana_variant: "fullwidth",
          color: "#ff9900",
        },
      ],
    };

    const doc: Rs5250Document = {
      version: 1,
      kind: "display",
      label: "Updated Label",
      host: "ibmi.local",
      port: 992,
      security: "tls",
      protocol: "tn5250",
      deviceName: "DSP01",
      ccsid: 939,
      user: "NEWUSER",
      systemId: "sys-target",
      sessionId: "sess-target",
    };

    const merged = upsertSystemAndSession(existingConfig, doc, { autoSignon: true });
    assert.equal(merged.changed, true);

    const untouched = merged.configuration.systems.find((s) => s.id === "sys-keep")!;
    assert.equal(untouched.ccsid, 939);
    assert.equal(untouched.spool_ccsid, 5035);
    assert.equal(untouched.katakana_variant, "halfwidth");
    assert.equal(untouched.ifs_path, "/home/other");
    assert.equal(untouched.sql_initial, "SET SCHEMA MYLIB");
    assert.equal(untouched.color, "#22aa88");
    assert.equal(untouched.signon_user, "OTHERUSR");
    assert.equal(untouched.auto_signon, true);
    assert.equal(untouched.watermark, "CONFIDENTIAL");
    assert.equal(untouched.keep_alive, 60);
    assert.equal(untouched.idle_timeout, 300);

    const updatedSystem = merged.configuration.systems.find((s) => s.id === "sys-target")!;
    assert.equal(updatedSystem.label, "Updated Label");
    assert.equal(updatedSystem.signon_user, "NEWUSER");
    assert.equal(updatedSystem.auto_signon, true);
    assert.equal(updatedSystem.endpoint.tls_verify, true);
    assert.equal(updatedSystem.ccsid, 939);
    assert.equal(updatedSystem.spool_ccsid, 5035);
    assert.equal(updatedSystem.katakana_variant, "fullwidth");
    assert.equal(updatedSystem.ifs_path, "/home/dev");
    assert.equal(updatedSystem.sql_initial, "SELECT 1 FROM SYSIBM.SYSDUMMY1");
    assert.equal(updatedSystem.color, "#3366cc");
    assert.equal(updatedSystem.watermark, "PROD");
    assert.equal(updatedSystem.keep_alive, 30);
    assert.equal(updatedSystem.idle_timeout, 600);

    const updatedSession = merged.configuration.sessions[0] as Record<string, unknown>;
    assert.equal(updatedSession.label, "Updated Label");
    assert.deepEqual(updatedSession.display_options, { size: "wide", profile: "enhanced" });
    assert.equal(updatedSession.watermark, "SESSION-WM");
    assert.equal(updatedSession.keep_alive, 45);
    assert.equal(updatedSession.idle_timeout, 120);
    assert.equal(updatedSession.katakana_variant, "fullwidth");
    assert.equal(updatedSession.color, "#ff9900");
  });

  test("upsertSystemAndSession sets VT host_profile=ibm_i when ccsid or deviceName is present on create and update", () => {
    const emptyConfig: SettingsConfiguration = { systems: [], sessions: [] };
    const vtDoc: Rs5250Document = {
      version: 1,
      kind: "display",
      label: "VT IBM i",
      host: "ibmi.local",
      port: 23,
      security: "plaintext",
      protocol: "vt",
      ccsid: 939,
      deviceName: "VTDEV01",
      systemId: "sys-vt",
      sessionId: "sess-vt",
    };

    const created = upsertSystemAndSession(emptyConfig, vtDoc);
    assert.equal(created.changed, true);
    const createdSession = created.configuration.sessions[0] as Record<string, unknown>;
    assert.equal(createdSession.kind, "vt");
    assert.equal(createdSession.ccsid, 939);
    assert.equal(createdSession.device, "VTDEV01");
    assert.deepEqual(createdSession.display_options, {
      protocol: "vt",
      host_profile: "ibm_i",
    });

    // Idempotent re-upsert reports changed=false.
    const idempotent = upsertSystemAndSession(created.configuration, vtDoc);
    assert.equal(idempotent.changed, false);

    // Updating an existing VT session preserves extra VT options while setting protocol and host_profile.
    const existingVtConfig: SettingsConfiguration = {
      systems: [
        {
          id: "sys-vt",
          label: "VT IBM i",
          endpoint: { host: "ibmi.local", port: 23, security: "plaintext" },
        },
      ],
      sessions: [
        {
          id: "sess-vt",
          label: "VT IBM i",
          system: "sys-vt",
          kind: "vt",
          ccsid: 939,
          device: "VTDEV01",
          display_options: { terminal_type: "xterm-256color" },
        },
      ],
    };
    const updated = upsertSystemAndSession(existingVtConfig, vtDoc);
    assert.equal(updated.changed, true);
    const updatedSession = updated.configuration.sessions[0] as Record<string, unknown>;
    assert.deepEqual(updatedSession.display_options, {
      terminal_type: "xterm-256color",
      protocol: "vt",
      host_profile: "ibm_i",
    });
  });

  test("upsertSystemAndSession strips incompatible display_options and printer_options when session kind changes", () => {
    const existingDisplayConfig: SettingsConfiguration = {
      systems: [
        {
          id: "sys-1",
          label: "Host",
          endpoint: { host: "ibmi.local", port: 992, security: "tls" },
        },
      ],
      sessions: [
        {
          id: "sess-1",
          label: "Host",
          system: "sys-1",
          kind: "display",
          ccsid: 939,
          device: "DSP01",
          display_options: { size: "wide", profile: "enhanced" },
          watermark: "KEEP-ME",
        },
      ],
    };

    const printerDoc: Rs5250Document = {
      version: 1,
      kind: "printer",
      label: "Host",
      host: "ibmi.local",
      port: 992,
      security: "tls",
      ccsid: 939,
      deviceName: "DSP01",
      systemId: "sys-1",
      sessionId: "sess-1",
    };

    const toPrinter = upsertSystemAndSession(existingDisplayConfig, printerDoc);
    assert.equal(toPrinter.changed, true);
    const printerSession = toPrinter.configuration.sessions[0] as Record<string, unknown>;
    assert.equal(printerSession.kind, "printer");
    assert.equal("display_options" in printerSession, false);
    assert.equal("printer_options" in printerSession, false);
    assert.equal(printerSession.watermark, "KEEP-ME");

    // Changing from printer (with printer_options) to VT with ccsid strips printer_options and sets VT display_options.
    const existingPrinterConfig: SettingsConfiguration = {
      systems: existingDisplayConfig.systems,
      sessions: [
        {
          id: "sess-1",
          label: "Host",
          system: "sys-1",
          kind: "printer",
          ccsid: 939,
          device: "PRT01",
          printer_options: { font: "courier" },
        },
      ],
    };
    const vtDoc: Rs5250Document = {
      version: 1,
      kind: "display",
      label: "Host",
      host: "ibmi.local",
      port: 992,
      security: "tls",
      protocol: "vt",
      ccsid: 939,
      systemId: "sys-1",
      sessionId: "sess-1",
    };

    const toVt = upsertSystemAndSession(existingPrinterConfig, vtDoc);
    assert.equal(toVt.changed, true);
    const vtSession = toVt.configuration.sessions[0] as Record<string, unknown>;
    assert.equal(vtSession.kind, "vt");
    assert.equal("printer_options" in vtSession, false);
    assert.deepEqual(vtSession.display_options, {
      protocol: "vt",
      host_profile: "ibm_i",
    });
  });

  test("syncDocumentToServer uses shared scope with auto_signon when password is set and deletes credential when removed", async () => {
    const store: Record<"personal" | "shared", { version: number; configuration: SettingsConfiguration }> = {
      personal: { version: 1, configuration: { systems: [], sessions: [] } },
      shared: { version: 1, configuration: { systems: [], sessions: [] } },
    };
    const credentials = new Map<string, string>();
    const calls: string[] = [];

    const server = createHttpServer((req: IncomingMessage, res: ServerResponse) => {
      const url = new URL(req.url ?? "/", "http://127.0.0.1");
      const chunks: Buffer[] = [];
      req.on("data", (c: Buffer) => chunks.push(c));
      req.on("end", () => {
        const rawBody = Buffer.concat(chunks).toString("utf8");
        calls.push(`${req.method} ${url.pathname}${url.search}`);

        if (url.pathname === "/api/settings") {
          const scope = url.searchParams.get("scope") === "shared" ? "shared" : "personal";
          if (req.method === "GET") {
            res.writeHead(200, { "Content-Type": "application/json" });
            res.end(
              JSON.stringify({
                version: String(store[scope].version),
                configuration: store[scope].configuration,
              })
            );
            return;
          }
          if (req.method === "PUT") {
            const parsed = JSON.parse(rawBody) as {
              version: string;
              configuration: SettingsConfiguration;
            };
            store[scope].version += 1;
            store[scope].configuration = parsed.configuration;
            res.writeHead(200, { "Content-Type": "application/json" });
            res.end(JSON.stringify({ version: String(store[scope].version) }));
            return;
          }
        }

        if (url.pathname.startsWith("/api/settings/credentials/")) {
          const id = decodeURIComponent(url.pathname.slice("/api/settings/credentials/".length));
          if (req.method === "PUT") {
            const parsed = JSON.parse(rawBody) as { password: string };
            credentials.set(id, parsed.password);
            res.writeHead(200, { "Content-Type": "application/json" });
            res.end(JSON.stringify({ present: true }));
            return;
          }
          if (req.method === "DELETE") {
            if (!credentials.has(id)) {
              res.writeHead(404, { "Content-Type": "application/json" });
              res.end(JSON.stringify({ error: "not_found" }));
              return;
            }
            credentials.delete(id);
            res.writeHead(204);
            res.end();
            return;
          }
        }

        res.writeHead(404);
        res.end();
      });
    });

    await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));
    const port = (server.address() as AddressInfo).port;
    const logs: string[] = [];

    try {
      const baseDoc: Rs5250Document = {
        version: 1,
        kind: "display",
        label: "Shared Host",
        host: "ibmi.local",
        port: 992,
        security: "tls",
        protocol: "tn5250",
        user: "QUSER",
        systemId: "sys-shared-1",
      };

      // 1. With decryptedPassword -> shared scope only (system + session), auto_signon=true, credential stored.
      const resWithPw = await syncDocumentToServer(
        port,
        { ...baseDoc, encryptedPassword: "enc:v1:stub" },
        "SecretPass!",
        (m) => logs.push(m)
      );
      assert.equal(resWithPw.scope, "shared");
      assert.equal(resWithPw.systemId, "sys-shared-1");
      assert.equal(store.personal.configuration.systems.length, 0);
      assert.equal(store.personal.configuration.sessions.length, 0);
      assert.equal(store.shared.configuration.systems.length, 1);
      assert.equal(store.shared.configuration.sessions.length, 1);
      assert.equal(store.shared.configuration.systems[0]?.signon_user, "QUSER");
      assert.equal(store.shared.configuration.systems[0]?.auto_signon, true);
      assert.equal(credentials.get("sys-shared-1"), "SecretPass!");
      const sharedPath = buildInitialPath(baseDoc, resWithPw.scope);
      assert.ok(sharedPath.includes("scope=shared"));

      // 2. When encryptedPassword is removed -> personal scope, DELETE credential succeeds.
      const resNoPw = await syncDocumentToServer(port, baseDoc, undefined, (m) => logs.push(m));
      assert.equal(resNoPw.scope, "personal");
      assert.equal(store.personal.configuration.systems.length, 1);
      assert.equal(credentials.has("sys-shared-1"), false);
      assert.ok(calls.includes("DELETE /api/settings/credentials/sys-shared-1"));
      const personalPath = buildInitialPath(baseDoc, resNoPw.scope);
      assert.equal(personalPath.includes("scope=shared"), false);

      // 3. Second sync without password -> DELETE returns 404 and is silently ignored.
      await syncDocumentToServer(port, baseDoc, undefined, (m) => logs.push(m));
      assert.equal(logs.length, 0);
    } finally {
      server.close();
    }
  });
});

describe("serviceManager.ts validation", () => {
  test("rejects with clear error when serverBinaryPath does not exist and cleans up exclusive lock", async () => {
    const scratch = mkdtempSync(join(tmpdir(), "rs5250-sm-unit-"));
    try {
      const lockFilePath = join(scratch, "service.json");
      const missingBin = join(scratch, "does-not-exist", "rs5250-server");
      const sm = new ServiceManager({
        lockFilePath,
        serverBinaryPath: missingBin,
        webRootPath: join(scratch, "ui-dist"),
        stateDirPath: join(scratch, "state"),
        windowId: "win-unit",
      });
      await assert.rejects(
        () => sm.acquire(),
        new RegExp(`rs5250-server binary not found: ${missingBin.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}`)
      );
      assert.equal(existsSync(`${lockFilePath}.lock`), false);
    } finally {
      rmSync(scratch, { recursive: true, force: true });
    }
  });

  test("recovers stale service.json.lock, waits for active lock release, and cleans up lock file", async () => {
    const scratch = mkdtempSync(join(tmpdir(), "rs5250-sm-lock-"));
    try {
      const lockFilePath = join(scratch, "service.json");
      const exclusiveLockPath = `${lockFilePath}.lock`;
      const initialTs = Date.now() - 5_000;
      writeFileSync(
        lockFilePath,
        JSON.stringify({
          pid: 999_999_999,
          port: 41234,
          windows: { "win-lock": initialTs, "win-other": Date.now() },
        }),
        "utf8"
      );

      // Place a stale exclusive lock file (> exclusiveLockStaleMs old).
      writeFileSync(exclusiveLockPath, "999999\n", "utf8");
      const past = new Date(Date.now() - 20_000);
      utimesSync(exclusiveLockPath, past, past);

      const sm = new ServiceManager({
        lockFilePath,
        serverBinaryPath: join(scratch, "rs5250-server"),
        webRootPath: join(scratch, "ui-dist"),
        stateDirPath: join(scratch, "state"),
        windowId: "win-lock",
        exclusiveLockStaleMs: 1_000,
        exclusiveLockTimeoutMs: 2_000,
      });

      // heartbeat() recovers stale lock, updates timestamp, and deletes service.json.lock.
      sm.heartbeat();
      assert.equal(existsSync(exclusiveLockPath), false);
      const afterHeartbeat = JSON.parse(readFileSync(lockFilePath, "utf8")) as {
        windows: Record<string, number>;
      };
      assert.ok(afterHeartbeat.windows["win-lock"]! > initialTs);

      // Active lock held by another window -> release() waits briefly until removed, then completes & cleans up.
      writeFileSync(exclusiveLockPath, "12345\n", "utf8");
      setTimeout(() => {
        rmSync(exclusiveLockPath, { force: true });
      }, 60);

      const rel = await sm.release();
      assert.equal(rel.stopped, false);
      assert.equal(existsSync(exclusiveLockPath), false);
      const afterRelease = JSON.parse(readFileSync(lockFilePath, "utf8")) as {
        windows: Record<string, number>;
      };
      assert.equal("win-lock" in afterRelease.windows, false);
      assert.equal("win-other" in afterRelease.windows, true);
    } finally {
      rmSync(scratch, { recursive: true, force: true });
    }
  });

  test("does not spin infinitely when stale exclusive lock cannot be unlinked (non-ENOENT)", async () => {
    const scratch = mkdtempSync(join(tmpdir(), "rs5250-sm-ununlinkable-"));
    try {
      const lockFilePath = join(scratch, "service.json");
      const exclusiveLockPath = `${lockFilePath}.lock`;
      // Create a directory at the lock path so openSync fails with EEXIST and unlinkSync fails with EISDIR/EPERM.
      mkdirSync(exclusiveLockPath);
      const past = new Date(Date.now() - 20_000);
      utimesSync(exclusiveLockPath, past, past);

      const sm = new ServiceManager({
        lockFilePath,
        serverBinaryPath: join(scratch, "rs5250-server"),
        webRootPath: join(scratch, "ui-dist"),
        stateDirPath: join(scratch, "state"),
        windowId: "win-ununlinkable",
        exclusiveLockStaleMs: 1_000,
        exclusiveLockTimeoutMs: 120,
      });

      await assert.rejects(
        () => sm.release(),
        /Timed out waiting for exclusive service lock:/
      );
    } finally {
      rmSync(scratch, { recursive: true, force: true });
    }
  });
});

describe("paths.ts (resolveNativePaths)", () => {
  test("resolves Development and Production paths across linux and win32 with optional override", () => {
    const devLinux = resolveNativePaths(
      { extensionMode: 2, extensionUri: { fsPath: "/repo/vscode-extension" } },
      undefined,
      "linux"
    );
    assert.equal(devLinux.serverBinaryPath, "/repo/target/debug/rs5250-server");
    assert.equal(devLinux.webRootPath, "/repo/ui/dist");

    const prodWin = resolveNativePaths(
      { extensionMode: EXTENSION_MODE_PRODUCTION, extensionUri: { fsPath: "/ext" } },
      undefined,
      "win32"
    );
    assert.equal(prodWin.serverBinaryPath, "/ext/native-stage/bin/rs5250-server.exe");
    assert.equal(prodWin.webRootPath, "/ext/native-stage/ui/dist");

    const overridden = resolveNativePaths(
      { extensionMode: EXTENSION_MODE_PRODUCTION, extensionUri: { fsPath: "/ext" } },
      "/custom/bin/rs5250-server",
      "linux"
    );
    assert.equal(overridden.serverBinaryPath, "/custom/bin/rs5250-server");
  });
});

describe("extension.ts (defaultPortForConnection)", () => {
  test("returns Telnet-TLS (992) / Telnet (23) for all display protocols and printer, and hostserver ports for spool/sql/ifs", async () => {
    const hook = registerHooks({
      resolve(specifier, context, nextResolve) {
        if (specifier === "vscode") {
          return { url: "data:text/javascript,export default {};", shortCircuit: true };
        }
        return nextResolve(specifier, context);
      },
    });
    try {
      const { defaultPortForConnection } = await import("../src/extension.js");

      for (const protocol of ["tn5250", "tn3270", "vt"] as const) {
        assert.equal(defaultPortForConnection("display", "tls", protocol), 992);
        assert.equal(defaultPortForConnection("display", "plaintext", protocol), 23);
      }
      assert.equal(defaultPortForConnection("display", "tls"), 992);
      assert.equal(defaultPortForConnection("display", "plaintext"), 23);

      assert.equal(defaultPortForConnection("printer", "tls"), 992);
      assert.equal(defaultPortForConnection("printer", "plaintext"), 23);

      for (const kind of ["spool", "sql", "ifs"] as const) {
        assert.equal(defaultPortForConnection(kind, "tls"), 9476);
        assert.equal(defaultPortForConnection(kind, "plaintext"), 9470);
      }
    } finally {
      hook.deregister();
    }
  });
});

describe("package.json manifest", () => {
  test("associates ./icon.png with all .rs5250* language extensions", () => {
    const pkg = JSON.parse(readFileSync(join(process.cwd(), "package.json"), "utf8")) as {
      icon?: string;
      contributes?: {
        languages?: Array<{ id: string; extensions: string[]; icon?: { light?: string; dark?: string } }>;
      };
    };
    assert.equal(pkg.icon, "icon.png");
    const lang = pkg.contributes?.languages?.find((l) => l.id === "rs5250");
    assert.ok(lang);
    assert.deepEqual(lang.extensions, [
      ".rs5250emu",
      ".rs5250prt",
      ".rs5250spl",
      ".rs5250sql",
      ".rs5250ifs",
    ]);
    assert.deepEqual(lang.icon, { light: "./icon.png", dark: "./icon.png" });
    assert.equal(existsSync(join(process.cwd(), "icon.png")), true);
  });
});
