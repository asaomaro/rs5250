/**
 * AES-256-GCM credential encryption backed by VS Code SecretStorage.
 * Plaintext secrets are never written to workspace files or diagnostic logs.
 */

import { createCipheriv, createDecipheriv, randomBytes } from "node:crypto";

const SECRET_KEY_ID = "rs5250.documentSecretKey.v1";
const PREFIX = "enc:v1:";

export interface SecretStorageLike {
  get(key: string): Promise<string | undefined>;
  store(key: string, value: string): Promise<void>;
}

export class ExtensionSecretCrypto {
  private constructor(private readonly key: Buffer) {}

  /** Load or initialize the 256-bit key in VS Code SecretStorage. */
  static async fromSecretStorage(storage: SecretStorageLike): Promise<ExtensionSecretCrypto> {
    let raw = await storage.get(SECRET_KEY_ID);
    if (!raw) {
      raw = randomBytes(32).toString("base64");
      await storage.store(SECRET_KEY_ID, raw);
    }
    const key = Buffer.from(raw, "base64");
    if (key.length !== 32) {
      throw new Error("Stored encryption key has invalid length");
    }
    return new ExtensionSecretCrypto(key);
  }

  /** Encrypt plaintext with a fresh 96-bit IV and 128-bit auth tag. */
  encrypt(plaintext: string): string {
    const iv = randomBytes(12);
    const cipher = createCipheriv("aes-256-gcm", this.key, iv);
    const ciphertext = Buffer.concat([cipher.update(plaintext, "utf8"), cipher.final()]);
    const tag = cipher.getAuthTag();
    return PREFIX + Buffer.concat([iv, tag, ciphertext]).toString("base64");
  }

  /** Decrypt and authenticate a previously encrypted value; throws on tamper or bad format. */
  decrypt(encoded: string): string {
    if (!encoded.startsWith(PREFIX)) {
      throw new Error("Unsupported secret envelope");
    }
    const payload = Buffer.from(encoded.slice(PREFIX.length), "base64");
    if (payload.length < 28) {
      throw new Error("Truncated secret envelope");
    }
    const iv = payload.subarray(0, 12);
    const tag = payload.subarray(12, 28);
    const ciphertext = payload.subarray(28);
    const decipher = createDecipheriv("aes-256-gcm", this.key, iv);
    decipher.setAuthTag(tag);
    return Buffer.concat([decipher.update(ciphertext), decipher.final()]).toString("utf8");
  }
}
