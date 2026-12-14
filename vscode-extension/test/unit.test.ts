import { describe, expect, test } from "bun:test";
import { kindFromFilename, parseDocument, serializeDocument, type Rs5250Document } from "../src/schema.js";
import { ExtensionSecretCrypto, type SecretStorageLike } from "../src/secretCrypto.js";
import { buildWebviewHtml } from "../src/webviewHtml.js";
import { createRefCountedService, Rs5250EditorProvider } from "../src/rs5250EditorProvider.js";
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
    expect(kindFromFilename("work.rs5250emu")).toBe("display");
    expect(kindFromFilename("work.rs5250prt")).toBe("printer");
    expect(kindFromFilename("work.rs5250spl")).toBe("spool");
    expect(kindFromFilename("work.rs5250sql")).toBe("sql");
    expect(kindFromFilename("work.rs5250ifs")).toBe("ifs");
    expect(() => kindFromFilename("legacy.ts5250emu")).toThrow();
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
    expect(parseDocument(text)).toEqual(doc);

    expect(() => parseDocument('{"version":2,"kind":"display","label":"x","host":"127.0.0.1","port":23,"security":"plaintext"}')).toThrow();
    expect(() => parseDocument('{"version":1,"kind":"display","label":"x","host":"127.0.0.1","port":23,"security":"plaintext","extra":1}')).toThrow();
    expect(() => parseDocument('{"version":1,"kind":"display","label":"x","host":"127.0.0.1","port":70000,"security":"plaintext"}')).toThrow();
    expect(() => parseDocument("not-json")).toThrow();
  });
});

describe("secretCrypto.ts", () => {
  test("encrypts/decrypts with AES-256-GCM and rejects tampered ciphertext", async () => {
    const crypto = await ExtensionSecretCrypto.fromSecretStorage(memorySecrets());
    const enc = crypto.encrypt("S3cretPass!");
    expect(enc.startsWith("enc:v1:")).toBe(true);
    expect(enc).not.toContain("S3cretPass!");
    expect(crypto.decrypt(enc)).toBe("S3cretPass!");

    const tampered = "enc:v1:" + Buffer.from(enc.slice(7), "base64").map((b, i) => (i === 20 ? b ^ 0xff : b)).toString("base64");
    expect(() => crypto.decrypt(tampered)).toThrow();
    expect(() => crypto.decrypt("plain:abc")).toThrow();
  });
});

describe("webviewHtml.ts", () => {
  test("enforces strict CSP and escapes HTML metacharacters", () => {
    const html = buildWebviewHtml({ port: 54321, title: '<script>alert("x")</script>' });
    expect(html).toContain("frame-src http://127.0.0.1:54321;");
    expect(html).toContain("default-src 'none';");
    expect(html).toContain("&lt;script&gt;alert(&quot;x&quot;)&lt;/script&gt;");
    expect(html).not.toContain('<script>alert("x")</script>');
    expect(() => buildWebviewHtml({ port: 0, title: "bad" })).toThrow();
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
    expect(releases).toBe(0);
    await expect(svc.acquire()).rejects.toThrow("boot failed");
    expect(svc.count()).toBe(0);

    shouldFail = false;
    await svc.acquire();
    await svc.acquire();
    expect(svc.count()).toBe(2);
    await svc.release();
    expect(releases).toBe(0);
    await svc.release();
    expect(releases).toBe(1);
    expect(svc.count()).toBe(0);
  });

  test("provider opens webview, updates encrypted password, and releases once on dispose", async () => {
    const crypto = await ExtensionSecretCrypto.fromSecretStorage(memorySecrets());
    let released = 0;
    const provider = new Rs5250EditorProvider({
      secretCrypto: crypto,
      acquireService: async () => ({ port: 41234 }),
      releaseService: async () => { released += 1; },
      log: () => {},
    });
    const docText = serializeDocument({
      version: 1,
      kind: "sql",
      label: "SQL Session",
      host: "127.0.0.1",
      port: 8471,
      security: "plaintext",
    });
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
    expect(panel.title).toBe("SQL Session");
    expect(panel.webview.html).toContain("http://127.0.0.1:41234/");
    const updated = provider.updateEncryptedPassword(parsed, "TopSecret99");
    expect(updated).not.toContain("TopSecret99");
    expect(crypto.decrypt(parseDocument(updated).encryptedPassword!)).toBe("TopSecret99");

    disposeCb?.();
    disposeCb?.();
    expect(released).toBe(1);
  });
});

describe("paths.ts (resolveNativePaths)", () => {
  test("resolves Development and Production paths across linux and win32 with optional override", () => {
    const devLinux = resolveNativePaths(
      { extensionMode: 2, extensionUri: { fsPath: "/repo/vscode-extension" } },
      undefined,
      "linux"
    );
    expect(devLinux.serverBinaryPath).toBe("/repo/target/debug/ts5250-server");
    expect(devLinux.webRootPath).toBe("/repo/ui/dist");

    const prodWin = resolveNativePaths(
      { extensionMode: EXTENSION_MODE_PRODUCTION, extensionUri: { fsPath: "/ext" } },
      undefined,
      "win32"
    );
    expect(prodWin.serverBinaryPath).toBe("/ext/native-stage/bin/ts5250-server.exe");
    expect(prodWin.webRootPath).toBe("/ext/native-stage/ui/dist");

    const overridden = resolveNativePaths(
      { extensionMode: EXTENSION_MODE_PRODUCTION, extensionUri: { fsPath: "/ext" } },
      "/custom/bin/ts5250-server",
      "linux"
    );
    expect(overridden.serverBinaryPath).toBe("/custom/bin/ts5250-server");
  });
});
