/**
 * Native rs5250 VS Code Custom Editor document schema (version 1).
 * No legacy .ts5250* migration or compatibility layer is included.
 */

export type Rs5250DocumentKind = "display" | "printer" | "spool" | "sql" | "ifs";
export type Rs5250Protocol = "tn5250" | "tn3270" | "vt";
export type Rs5250Security = "plaintext" | "tls";

export interface Rs5250Document {
  version: 1;
  kind: Rs5250DocumentKind;
  label: string;
  host: string;
  port: number;
  security: Rs5250Security;
  protocol?: Rs5250Protocol;
  deviceName?: string;
  ccsid?: number;
  user?: string;
  encryptedPassword?: string;
  systemId?: string;
  sessionId?: string;
}

const VALID_KINDS = new Set<string>(["display", "printer", "spool", "sql", "ifs"]);
const VALID_PROTOCOLS = new Set<string>(["tn5250", "tn3270", "vt"]);
const VALID_SECURITY = new Set<string>(["plaintext", "tls"]);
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
  "user",
  "encryptedPassword",
  "systemId",
  "sessionId",
]);

/** Infer default document kind from a native .rs5250* filename. */
export function kindFromFilename(filename: string): Rs5250DocumentKind {
  const lower = filename.toLowerCase();
  for (const [ext, kind] of Object.entries(EXTENSION_TO_KIND)) {
    if (lower.endsWith(ext)) return kind;
  }
  throw new Error("Unsupported rs5250 document extension");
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
  return obj as unknown as Rs5250Document;
}

/** Serialize a validated native rs5250 document with deterministic formatting. */
export function serializeDocument(doc: Rs5250Document): string {
  const validated = parseDocument(JSON.stringify(doc));
  return JSON.stringify(validated, null, 2) + "\n";
}
