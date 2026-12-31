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
import { buildSetupWebviewHtml, buildWebviewHtml } from "../src/webviewHtml.js";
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
  test("enforces strict CSP, allows downloads/modals/popups in sandbox, and escapes HTML metacharacters", () => {
    const html = buildWebviewHtml({ port: 54321, title: '<script>alert("x")</script>' });
    assert.ok(html.includes("frame-src http://127.0.0.1:54321;"));
    assert.ok(html.includes("default-src 'none';"));
    assert.ok(html.includes('sandbox="allow-scripts allow-same-origin allow-forms allow-downloads allow-modals allow-popups"'));
    assert.ok(html.includes("&lt;script&gt;alert(&quot;x&quot;)&lt;/script&gt;"));
    assert.equal(html.includes('<script>alert("x")</script>'), false);
    assert.throws(() => buildWebviewHtml({ port: 0, title: "bad" }));
  });

  test("derives CSP frame-src origin from externalUrl for Remote VS Code and rejects unsafe schemes", () => {
    const html = buildWebviewHtml({
      port: 41234,
      title: "Remote Session",
      externalUrl: "https://codespace-41234.app.github.dev/?kind=display&host=ibmi.local",
    });
    assert.ok(html.includes("frame-src https://codespace-41234.app.github.dev;"));
    assert.ok(html.includes('src="https://codespace-41234.app.github.dev/?kind=display&amp;host=ibmi.local"'));
    assert.throws(() =>
      buildWebviewHtml({ port: 41234, title: "Bad", externalUrl: "javascript:alert(1)" })
    );
    assert.throws(() =>
      buildWebviewHtml({ port: 41234, title: "Bad", externalUrl: "not-a-url" })
    );
  });

  test("buildSetupWebviewHtml enforces strict CSP, escapes fields, and sets kind-specific defaults", () => {
    const emuHtml = buildSetupWebviewHtml({
      kind: "display",
      defaultLabel: '<b>PUB400</b>',
      fileName: "pub400.rs5250emu",
    });
    assert.ok(emuHtml.includes("default-src 'none';"));
    assert.ok(emuHtml.includes("&lt;b&gt;PUB400&lt;/b&gt;"));
    assert.equal(emuHtml.includes("<b>PUB400</b>"), false);
    assert.ok(emuHtml.includes('value="992"'));
    assert.ok(emuHtml.includes('id="protocol"'));
    assert.ok(emuHtml.includes('id="deviceName"'));

    const sqlHtml = buildSetupWebviewHtml({
      kind: "sql",
      defaultLabel: "analytics",
      fileName: "analytics.rs5250sql",
    });
    assert.ok(sqlHtml.includes('value="9476"'));
    assert.equal(sqlHtml.includes('id="protocol"'), false);
    assert.equal(sqlHtml.includes('id="deviceName"'), false);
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

  test("provider passes document parameters in initialPath, decrypts password for sync, updates encrypted password, and releases once on dispose", async () => {
    const crypto = await ExtensionSecretCrypto.fromSecretStorage(memorySecrets());
    let released = 0;
    const syncedCalls: Array<{ port: number; doc: Rs5250Document; password?: string }> = [];
    const logs: string[] = [];
    const provider = new Rs5250EditorProvider({
      secretCrypto: crypto,
      acquireService: async () => ({ port: 41234 }),
      releaseService: async () => { released += 1; },
      log: (m) => { logs.push(m); },
      syncDocument: async (port, doc, password) => {
        syncedCalls.push({ port, doc, password });
        return { systemId: doc.systemId ?? "sys-1", sessionId: doc.sessionId };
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

    // Printer documents must set protocol=printer in initialPath.
    const prtPath = buildInitialPath({
      version: 1,
      kind: "printer",
      label: "PRT01",
      host: "ibmi.local",
      port: 992,
      security: "tls",
      user: "PRTUSR",
    });
    assert.ok(prtPath.includes("kind=printer"));
    assert.ok(prtPath.includes("protocol=printer"));
    assert.ok(prtPath.includes("security=tls"));
    assert.ok(prtPath.includes("label=PRT01"));
    assert.ok(prtPath.includes("user=PRTUSR"));

    let disposeCb: (() => void) | undefined;
    const panel = {
      title: "",
      webview: { options: {}, html: "" },
      onDidDispose(cb: () => void) { disposeCb = cb; },
    };
    const parsed = await provider.resolveCustomTextEditor(
      { uri: { fsPath: "/tmp/test.rs5250sql" }, getText: () => docText },
      panel
    );
    assert.ok(parsed);
    assert.equal(panel.title, "SQL Session");
    assert.equal(syncedCalls.length, 1);
    assert.equal(syncedCalls[0]?.password, "TopSecret99");
    assert.equal(panel.webview.html.includes("TopSecret99"), false);
    assert.equal(logs.join("\n").includes("TopSecret99"), false);
    assert.ok(panel.webview.html.includes("http://127.0.0.1:41234/?kind=sql&amp;systemId=sys-1&amp;sessionId=sess-2&amp;host=127.0.0.1&amp;port=8471&amp;security=plaintext&amp;label=SQL+Session&amp;protocol=tn5250&amp;deviceName=DEV01&amp;ccsid=939&amp;user=QUSER&amp;scope=shared"));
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
    const syncLabels: string[] = [];

    const provider = new Rs5250EditorProvider({
      secretCrypto: crypto,
      acquireService: async () => ({ port: 45678 }),
      releaseService: async () => {},
      log: () => {},
      syncDocument: async (_port, doc) => {
        syncLabels.push(doc.label);
        return { systemId: "sys-remote" };
      },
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

    const doc1 = serializeDocument({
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
      webview: { options: {}, html: "" },
      onDidDispose(cb: () => void) { disposeCb = cb; },
    };

    await provider.resolveCustomTextEditor(
      { uri: { fsPath: "/tmp/remote.rs5250emu" }, getText: () => doc1 },
      panel
    );
    assert.equal(panel.title, "First Label");
    assert.ok(panel.webview.html.includes("frame-src https://remote-45678.example.dev;"));
    assert.ok(panel.webview.html.includes("https://remote-45678.example.dev/?kind=display"));
    assert.deepEqual(syncLabels, ["First Label"]);
    assert.ok(changeListener, "onDidChangeTextDocument listener should be registered");

    // Unrelated document change is ignored.
    changeListener({ document: { uri: { fsPath: "/tmp/other.rs5250emu" }, getText: () => doc2 } });
    await new Promise((r) => setTimeout(r, 20));
    assert.equal(panel.title, "First Label");

    // External edit to the same document updates settings and webview.
    changeListener({ document: { uri: { fsPath: "/tmp/remote.rs5250emu" }, getText: () => doc2 } });
    await new Promise((r) => setTimeout(r, 20));
    assert.equal(panel.title, "Updated Label");
    assert.ok(panel.webview.html.includes("protocol=tn3270"));
    assert.deepEqual(syncLabels, ["First Label", "Updated Label"]);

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

  test("invalid non-empty .rs5250* document or unsupported empty file renders error HTML instead of throwing", async () => {
    const crypto = await ExtensionSecretCrypto.fromSecretStorage(memorySecrets());
    let acquired = 0;
    const provider = new Rs5250EditorProvider({
      secretCrypto: crypto,
      acquireService: async () => {
        acquired += 1;
        return { port: 41234 };
      },
      releaseService: async () => {},
      log: () => {},
    });

    const panel = {
      title: "",
      webview: { options: {}, html: "" },
      onDidDispose() {},
    };

    const result = await provider.resolveCustomTextEditor(
      { uri: { fsPath: "/tmp/broken.rs5250emu" }, getText: () => "{invalid-json" },
      panel
    );
    assert.equal(result, undefined);
    assert.equal(acquired, 0);
    assert.equal(panel.webview.options.enableScripts, false);
    assert.ok(panel.webview.html.includes("default-src 'none';"));
    assert.ok(panel.webview.html.includes("Invalid rs5250 Document"));
    assert.ok(panel.webview.html.includes("Invalid JSON document"));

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
  });

  test("empty .rs5250* document opens setup form, validates input, encrypts password, writes JSON, and transitions to live webview", async () => {
    const crypto = await ExtensionSecretCrypto.fromSecretStorage(memorySecrets());
    let acquired = 0;
    let released = 0;
    let writtenContent = "";
    const syncedCalls: Array<{ port: number; doc: Rs5250Document; password?: string }> = [];
    const logs: string[] = [];
    const postedMessages: unknown[] = [];
    let messageListener: ((message: unknown) => void) | undefined;
    let messageListenerDisposed = 0;
    let disposeCb: (() => void) | undefined;

    const provider = new Rs5250EditorProvider({
      secretCrypto: crypto,
      acquireService: async () => {
        acquired += 1;
        return { port: 42345 };
      },
      releaseService: async () => {
        released += 1;
      },
      log: (m) => {
        logs.push(m);
      },
      writeDocument: async (_doc, content) => {
        writtenContent = content;
      },
      syncDocument: async (port, doc, password) => {
        syncedCalls.push({ port, doc, password });
        return { systemId: "sys-pub400", sessionId: "sess-pub400", scope: password ? "shared" : "personal" };
      },
    });

    const panel = {
      title: "",
      webview: {
        options: {},
        html: "",
        onDidReceiveMessage(listener: (message: unknown) => void) {
          messageListener = listener;
          return {
            dispose() {
              messageListenerDisposed += 1;
              messageListener = undefined;
            },
          };
        },
        postMessage(message: unknown) {
          postedMessages.push(message);
          return true;
        },
      },
      onDidDispose(cb: () => void) {
        disposeCb = cb;
      },
    };

    const initial = await provider.resolveCustomTextEditor(
      { uri: { fsPath: "/tmp/pub400.rs5250emu" }, getText: () => "   \n" },
      panel
    );
    assert.equal(initial, undefined);
    assert.equal(acquired, 0, "rs5250-server must not be started while on setup form");
    assert.equal(panel.title, "pub400 (Setup)");
    assert.equal(panel.webview.options.enableScripts, true);
    assert.ok(panel.webview.html.includes('id="setup-form"'));
    assert.ok(panel.webview.html.includes('value="pub400"'));
    assert.ok(messageListener, "setup message listener should be registered");

    // 1. Invalid submission (empty host) posts setupError and keeps setup form active.
    messageListener({
      type: "saveSetup",
      doc: { version: 1, kind: "display", label: "PUB400", host: "", port: 992, security: "tls" },
    });
    await new Promise((r) => setTimeout(r, 20));
    assert.equal(postedMessages.length, 1);
    assert.equal((postedMessages[0] as { type: string }).type, "setupError");
    assert.equal(writtenContent, "");
    assert.equal(acquired, 0);

    // 2. Valid submission with password encrypts secret, saves v1 JSON, acquires server, and opens live iframe.
    messageListener({
      type: "saveSetup",
      doc: {
        version: 1,
        kind: "display",
        label: "PUB400 Main",
        host: "pub400.com",
        port: 992,
        security: "tls",
        protocol: "tn5250",
        ccsid: 930,
        user: "MARO",
      },
      password: "MySetupSecret!1",
    });
    await new Promise((r) => setTimeout(r, 30));

    assert.equal(acquired, 1);
    assert.equal(messageListenerDisposed, 1);
    assert.ok(writtenContent.length > 0);
    assert.equal(writtenContent.includes("MySetupSecret!1"), false, "plaintext password must never be written");
    assert.equal(logs.join("\n").includes("MySetupSecret!1"), false, "plaintext password must never be logged");

    const saved = parseDocument(writtenContent);
    assert.equal(saved.kind, "display");
    assert.equal(saved.label, "PUB400 Main");
    assert.equal(saved.host, "pub400.com");
    assert.equal(saved.port, 992);
    assert.equal(saved.security, "tls");
    assert.equal(saved.protocol, "tn5250");
    assert.equal(saved.ccsid, 930);
    assert.equal(saved.user, "MARO");
    assert.ok(saved.encryptedPassword?.startsWith("enc:v1:"));
    assert.equal(crypto.decrypt(saved.encryptedPassword!), "MySetupSecret!1");

    assert.equal(syncedCalls.length, 1);
    assert.equal(syncedCalls[0]?.password, "MySetupSecret!1");
    assert.equal(panel.title, "PUB400 Main");
    assert.ok(panel.webview.html.includes("http://127.0.0.1:42345/?kind=display"));
    assert.ok(panel.webview.html.includes("host=pub400.com"));
    assert.ok(panel.webview.html.includes("scope=shared"));

    disposeCb?.();
    assert.equal(released, 1);
  });

  test("empty .rs5250* setup form transitions to live webview when edited externally", async () => {
    const crypto = await ExtensionSecretCrypto.fromSecretStorage(memorySecrets());
    let acquired = 0;
    let changeListener: ((event: { document: { uri: { fsPath: string }; getText(): string } }) => void) | undefined;

    const provider = new Rs5250EditorProvider({
      secretCrypto: crypto,
      acquireService: async () => {
        acquired += 1;
        return { port: 42346 };
      },
      releaseService: async () => {},
      log: () => {},
      syncDocument: async () => ({ systemId: "sys-ext" }),
      onDidChangeTextDocument: (listener) => {
        changeListener = listener;
        return { dispose() { changeListener = undefined; } };
      },
    });

    const panel = {
      title: "",
      webview: { options: {}, html: "" },
      onDidDispose() {},
    };

    await provider.resolveCustomTextEditor(
      { uri: { fsPath: "/tmp/external.rs5250sql" }, getText: () => "" },
      panel
    );
    assert.equal(acquired, 0);
    assert.equal(panel.title, "external (Setup)");

    const validJson = serializeDocument({
      version: 1,
      kind: "sql",
      label: "External SQL",
      host: "pub400.com",
      port: 9476,
      security: "tls",
    });
    changeListener?.({
      document: { uri: { fsPath: "/tmp/external.rs5250sql" }, getText: () => validJson },
    });
    await new Promise((r) => setTimeout(r, 30));

    assert.equal(acquired, 1);
    assert.equal(panel.title, "External SQL");
    assert.ok(panel.webview.html.includes("http://127.0.0.1:42346/?kind=sql"));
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
