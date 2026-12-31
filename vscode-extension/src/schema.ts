/**
 * Native rs5250 VS Code Custom Editor document schema (version 1).
 * No legacy .ts5250* migration or compatibility layer is included.
 */

import {
  EMBED_CONNECTION_KEYS,
  embedConnectionError,
  type EmbedAppKind,
  type EmbedConnectionOptions,
  type WatermarkValue,
} from "./protocol.js";

export type Rs5250DocumentKind = "display" | "printer" | "spool" | "sql" | "ifs";
export type Rs5250Protocol = "tn5250" | "tn3270" | "vt";
export type Rs5250Security = "plaintext" | "tls";

export interface Rs5250Document extends EmbedConnectionOptions {
  version: 1;
  kind: Rs5250DocumentKind;
  label: string;
  host: string;
  port: number;
  security: Rs5250Security;
  protocol?: Rs5250Protocol;
  deviceName?: string;
  ccsid?: number;
  spoolCcsid?: number;
  katakanaVariant?: "katakana" | "katakana-ex";
  screenSize?: "24x80" | "27x132";
  watermark?: WatermarkValue;
  user?: string;
  encryptedPassword?: string;
  systemId?: string;
  sessionId?: string;
}

const VALID_KINDS = new Set<string>(["display", "printer", "spool", "sql", "ifs"]);
const VALID_PROTOCOLS = new Set<string>(["tn5250", "tn3270", "vt"]);
const VALID_SECURITY = new Set<string>(["plaintext", "tls"]);
const VALID_KATAKANA = new Set<string>(["katakana", "katakana-ex"]);
const VALID_SCREEN_SIZES = new Set<string>(["24x80", "27x132"]);

const EXTENSION_TO_KIND: Record<string, Rs5250DocumentKind> = {
  ".rs5250emu": "display",
  ".rs5250prt": "printer",
  ".rs5250spl": "spool",
  ".rs5250sql": "sql",
  ".rs5250ifs": "ifs",
};

const ALLOWED_KEYS = new Set<string>([
  "version",
  "kind",
  "label",
  "host",
  "port",
  "security",
  "protocol",
  "deviceName",
  "ccsid",
  "spoolCcsid",
  "katakanaVariant",
  "screenSize",
  "watermark",
  "user",
  "encryptedPassword",
  "systemId",
  "sessionId",
  ...EMBED_CONNECTION_KEYS,
]);

/** Map document kind (`display` etc.) to single-app embed kind (`emulator` etc.). */
export function appKindFromDocumentKind(kind: Rs5250DocumentKind): EmbedAppKind {
  return kind === "display" ? "emulator" : kind;
}

/** Map single-app embed kind (`emulator` etc.) to document kind (`display` etc.). */
export function documentKindFromAppKind(app: EmbedAppKind): Rs5250DocumentKind {
  return app === "emulator" ? "display" : app;
}

/** Infer default document kind from a native .rs5250* filename. */
export function kindFromFilename(filename: string): Rs5250DocumentKind {
  const lower = filename.toLowerCase();
  for (const [ext, kind] of Object.entries(EXTENSION_TO_KIND)) {
    if (lower.endsWith(ext)) return kind;
  }
  throw new Error("Unsupported rs5250 document extension");
}

function validateWatermark(value: unknown): void {
  if (typeof value !== "object" || value === null || Array.isArray(value)) {
    throw new Error("Invalid watermark");
  }
  const wm = value as Record<string, unknown>;
  if (typeof wm.text !== "string" || wm.text.length > 256) {
    throw new Error("Invalid watermark.text");
  }
  if (wm.enabled !== undefined && typeof wm.enabled !== "boolean") {
    throw new Error("Invalid watermark.enabled");
  }
  if (wm.opacity !== undefined && (typeof wm.opacity !== "number" || wm.opacity < 0 || wm.opacity > 1)) {
    throw new Error("Invalid watermark.opacity");
  }
  if (wm.size !== undefined && (typeof wm.size !== "number" || wm.size < 6 || wm.size > 200)) {
    throw new Error("Invalid watermark.size");
  }
  if (wm.layout !== undefined && wm.layout !== "tile" && wm.layout !== "center") {
    throw new Error("Invalid watermark.layout");
  }
  if (wm.angle !== undefined && (typeof wm.angle !== "number" || wm.angle < -180 || wm.angle > 180)) {
    throw new Error("Invalid watermark.angle");
  }
  if (wm.color !== undefined && (typeof wm.color !== "string" || wm.color.length > 32)) {
    throw new Error("Invalid watermark.color");
  }
}

/** Strictly parse and validate a native v1 rs5250 document JSON string. */
export function parseDocument(raw: string): Rs5250Document {
  if (raw.length > 65_536) {
    throw new Error("Document exceeds maximum size");
  }
  let parsed: unknown;
  try {
    parsed = JSON.parse(raw);
  } catch {
    throw new Error("Invalid JSON document");
  }
  if (typeof parsed !== "object" || parsed === null || Array.isArray(parsed)) {
    throw new Error("Document root must be a JSON object");
  }
  const obj = parsed as Record<string, unknown>;
  for (const key of Object.keys(obj)) {
    if (!ALLOWED_KEYS.has(key)) {
      throw new Error(`Unknown document field: ${key}`);
    }
  }
  if (obj.version !== 1) {
    throw new Error("Unsupported document version");
  }
  if (typeof obj.kind !== "string" || !VALID_KINDS.has(obj.kind)) {
    throw new Error("Invalid document kind");
  }
  if (typeof obj.label !== "string" || obj.label.trim().length === 0 || obj.label.length > 128) {
    throw new Error("Invalid label");
  }
  if (typeof obj.host !== "string" || obj.host.trim().length === 0 || obj.host.length > 253) {
    throw new Error("Invalid host");
  }
  if (typeof obj.port !== "number" || !Number.isInteger(obj.port) || obj.port < 1 || obj.port > 65535) {
    throw new Error("Invalid port");
  }
  if (typeof obj.security !== "string" || !VALID_SECURITY.has(obj.security)) {
    throw new Error("Invalid security mode");
  }
  if (obj.protocol !== undefined && (typeof obj.protocol !== "string" || !VALID_PROTOCOLS.has(obj.protocol))) {
    throw new Error("Invalid protocol");
  }
  if (obj.deviceName !== undefined && (typeof obj.deviceName !== "string" || obj.deviceName.length > 10)) {
    throw new Error("Invalid deviceName");
  }
  if (obj.ccsid !== undefined && (typeof obj.ccsid !== "number" || !Number.isInteger(obj.ccsid) || obj.ccsid < 1 || obj.ccsid >= 65535)) {
    throw new Error("Invalid ccsid");
  }
  if (obj.spoolCcsid !== undefined && (typeof obj.spoolCcsid !== "number" || !Number.isInteger(obj.spoolCcsid) || obj.spoolCcsid < 1 || obj.spoolCcsid >= 65535)) {
    throw new Error("Invalid spoolCcsid");
  }
  if (obj.katakanaVariant !== undefined && (typeof obj.katakanaVariant !== "string" || !VALID_KATAKANA.has(obj.katakanaVariant))) {
    throw new Error("Invalid katakanaVariant");
  }
  if (obj.screenSize !== undefined && (typeof obj.screenSize !== "string" || !VALID_SCREEN_SIZES.has(obj.screenSize))) {
    throw new Error("Invalid screenSize");
  }
  if (obj.watermark !== undefined) {
    validateWatermark(obj.watermark);
  }
  if (obj.user !== undefined && (typeof obj.user !== "string" || obj.user.length > 10)) {
    throw new Error("Invalid user");
  }
  if (obj.encryptedPassword !== undefined && (typeof obj.encryptedPassword !== "string" || obj.encryptedPassword.length > 4096)) {
    throw new Error("Invalid encryptedPassword");
  }
  if (obj.systemId !== undefined && (typeof obj.systemId !== "string" || !/^[a-zA-Z0-9_-]{1,64}$/.test(obj.systemId))) {
    throw new Error("Invalid systemId");
  }
  if (obj.sessionId !== undefined && (typeof obj.sessionId !== "string" || !/^[a-zA-Z0-9_-]{1,64}$/.test(obj.sessionId))) {
    throw new Error("Invalid sessionId");
  }
  const embedErr = embedConnectionError(obj);
  if (embedErr) {
    throw new Error(embedErr);
  }
  return obj as unknown as Rs5250Document;
}

/** Serialize a validated native rs5250 document with deterministic formatting. */
export function serializeDocument(doc: Rs5250Document): string {
  const validated = parseDocument(JSON.stringify(doc));
  return JSON.stringify(validated, null, 2) + "\n";
}
