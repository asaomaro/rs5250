import { describe, test } from "node:test";
import assert from "node:assert/strict";
import { kindFromFilename, parseDocument, serializeDocument, type Rs5250Document } from "../src/schema.js";
import { ExtensionSecretCrypto, type SecretStorageLike } from "../src/secretCrypto.js";
import { buildWebviewHtml } from "../src/webviewHtml.js";
import { buildInitialPath, createRefCountedService, Rs5250EditorProvider } from "../src/rs5250EditorProvider.js";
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

  test("provider passes document parameters in initialPath, updates encrypted password, and releases once on dispose", async () => {
    const crypto = await ExtensionSecretCrypto.fromSecretStorage(memorySecrets());
    let released = 0;
    const provider = new Rs5250EditorProvider({
      secretCrypto: crypto,
      acquireService: async () => ({ port: 41234 }),
      releaseService: async () => { released += 1; },
      log: () => {},
    });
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
      systemId: "sys-1",
      sessionId: "sess-2",
    };
    const docText = serializeDocument(doc);
    assert.equal(
      buildInitialPath(doc),
      "/?kind=sql&systemId=sys-1&sessionId=sess-2&host=127.0.0.1&port=8471&protocol=tn5250&deviceName=DEV01&ccsid=939"
    );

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
    assert.ok(panel.webview.html.includes("http://127.0.0.1:41234/?kind=sql&amp;systemId=sys-1&amp;sessionId=sess-2&amp;host=127.0.0.1&amp;port=8471&amp;protocol=tn5250&amp;deviceName=DEV01&amp;ccsid=939"));
    const updated = provider.updateEncryptedPassword(parsed, "TopSecret99");
    assert.equal(updated.includes("TopSecret99"), false);
    assert.equal(crypto.decrypt(parseDocument(updated).encryptedPassword!), "TopSecret99");

    disposeCb?.();
    disposeCb?.();
    assert.equal(released, 1);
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

    // User closes the tab while ts5250-server is still booting.
    disposeCb();
    resolveAcquire({ port: 43210 });

    const result = await pending;
    assert.equal(result, undefined);
    assert.equal(svc.count(), 0);
    assert.equal(rawReleases, 1);
    assert.equal(panel.webview.html, "");
  });

  test("invalid or empty .rs5250* document renders error HTML instead of throwing", async () => {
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
      { uri: { fsPath: "/tmp/broken.rs5250emu" }, getText: () => "" },
      panel
    );
    assert.equal(result, undefined);
    assert.equal(acquired, 0);
    assert.equal(panel.webview.options.enableScripts, false);
    assert.ok(panel.webview.html.includes("default-src 'none';"));
    assert.ok(panel.webview.html.includes("Invalid rs5250 Document"));
    assert.ok(panel.webview.html.includes("Invalid JSON document"));
  });
});

describe("paths.ts (resolveNativePaths)", () => {
  test("resolves Development and Production paths across linux and win32 with optional override", () => {
    const devLinux = resolveNativePaths(
      { extensionMode: 2, extensionUri: { fsPath: "/repo/vscode-extension" } },
      undefined,
      "linux"
    );
    assert.equal(devLinux.serverBinaryPath, "/repo/target/debug/ts5250-server");
    assert.equal(devLinux.webRootPath, "/repo/ui/dist");

    const prodWin = resolveNativePaths(
      { extensionMode: EXTENSION_MODE_PRODUCTION, extensionUri: { fsPath: "/ext" } },
      undefined,
      "win32"
    );
    assert.equal(prodWin.serverBinaryPath, "/ext/native-stage/bin/ts5250-server.exe");
    assert.equal(prodWin.webRootPath, "/ext/native-stage/ui/dist");

    const overridden = resolveNativePaths(
      { extensionMode: EXTENSION_MODE_PRODUCTION, extensionUri: { fsPath: "/ext" } },
      "/custom/bin/ts5250-server",
      "linux"
    );
    assert.equal(overridden.serverBinaryPath, "/custom/bin/ts5250-server");
  });
});
