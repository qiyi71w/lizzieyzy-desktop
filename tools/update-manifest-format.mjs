import { isUtf8 } from "node:buffer";

export const MANIFEST_NAME = "lizzieyzy-tauri-update.json";
// This reserved, non-SemVer value is signed in the same Minisign trusted-comment field that
// Tauri uses to bind an update package to its version. Match the client's MANIFEST_PURPOSE.
export const MANIFEST_PURPOSE = "lizzieyzy-update-manifest-v1";
export const MAX_MANIFEST_BYTES = 1024 * 1024;

export const isObject = (value) => value !== null && typeof value === "object" && !Array.isArray(value);
export const isPositiveInteger = (value) => Number.isSafeInteger(value) && value > 0;

export function webUrl(value) {
  if (typeof value !== "string" || !/^https?:\/\//.test(value) || /\s/u.test(value)) return null;
  try {
    const url = new URL(value);
    return url.hostname && !url.username && !url.password ? url : null;
  } catch {
    return null;
  }
}

function legacyWebUrl(value) {
  if (typeof value !== "string") return false;
  try {
    const url = new URL(value.trim());
    return (url.protocol === "https:" || url.protocol === "http:") && !!url.hostname;
  } catch {
    return false;
  }
}

function decodeBase64(value) {
  if (typeof value !== "string") return null;
  const bytes = Buffer.from(value, "base64");
  return bytes.toString("base64") === value ? bytes : null;
}

// Match the Minisign packet, algorithm and trusted-comment fields that Tauri decodes.
function hasPackageSignature(value) {
  const text = decodeBase64(value);
  if (!text || !isUtf8(text)) return false;
  const [, encodedPacket, trustedComment, encodedGlobal] = text.toString("utf8").split(/\r?\n/, 4);
  const packet = decodeBase64(encodedPacket);
  return packet?.length === 74 && packet[0] === 0x45 && (packet[1] === 0x44 || packet[1] === 0x64) &&
    trustedComment?.startsWith("trusted comment: ") && decodeBase64(encodedGlobal)?.length === 64;
}

export function validatePayload(manifest) {
  if (!isObject(manifest) || typeof manifest.version !== "string" || !manifest.version) {
    throw new Error("has no version");
  }
  if (typeof manifest.prerelease !== "boolean") throw new Error("has no valid channel mark");
  if (!isPositiveInteger(manifest.sequence)) throw new Error("has no valid release sequence");
  if (manifest.notesUrl != null && !webUrl(manifest.notesUrl)) throw new Error("has an invalid notesUrl");
  validatePlatforms(manifest.platforms);
}

function validatePlatforms(platforms, legacy = false) {
  const validUrl = legacy ? legacyWebUrl : webUrl;
  if (!isObject(platforms) || Object.keys(platforms).length === 0) throw new Error("has no platforms");
  for (const [key, entry] of Object.entries(platforms)) {
    if (!validUrl(entry?.url)) throw new Error(`has no valid url for ${key}`);
    const validSignature = legacy
      ? typeof entry.signature === "string" && entry.signature.trim()
      : hasPackageSignature(entry.signature);
    if (!validSignature) {
      throw new Error(`has an invalid package signature for ${key}`);
    }
    if (!isPositiveInteger(entry.size)) throw new Error(`has no size for ${key}`);
    if (entry.mirrors !== undefined && !(Array.isArray(entry.mirrors) && entry.mirrors.every(validUrl))) {
      throw new Error(`has an invalid mirror for ${key}`);
    }
  }
}

/** Read metadata for the pointer tool's tag/shape checks. The client authenticates the envelope. */
export function readEnvelope(text, { allowLegacy = false } = {}) {
  if (Buffer.byteLength(text) > MAX_MANIFEST_BYTES) throw new Error("is unexpectedly large");
  let envelope;
  try {
    envelope = JSON.parse(text);
  } catch {
    throw new Error("is not JSON");
  }
  // Existing pointers may predate signed manifests. Their version still guards against downgrade.
  if (allowLegacy && isObject(envelope) && !Object.hasOwn(envelope, "payload") && !Object.hasOwn(envelope, "signature")) {
    if (typeof envelope.version !== "string") throw new Error("has no version");
    if (envelope.prerelease != null && typeof envelope.prerelease !== "boolean") {
      throw new Error("has no valid channel mark");
    }
    validatePlatforms(envelope.platforms, true);
    return { version: envelope.version.trim().replace(/^v/, "") };
  }
  if (!isObject(envelope) || typeof envelope.payload !== "string" ||
      typeof envelope.signature !== "string" || !envelope.signature.trim()) {
    throw new Error("is not a signed manifest envelope");
  }
  let manifest;
  try {
    manifest = JSON.parse(envelope.payload);
  } catch {
    throw new Error("has a payload that is not JSON");
  }
  validatePayload(manifest);
  return manifest;
}
