import { isUtf8 } from "node:buffer";
import { createHash, createPublicKey, verify } from "node:crypto";

export const MANIFEST_NAME = "lizzieyzy-tauri-update.json";
// This reserved, non-SemVer value is signed in the same Minisign trusted-comment field that
// Tauri uses to bind an update package to its version. Match the client's MANIFEST_PURPOSE.
export const MANIFEST_PURPOSE = "lizzieyzy-update-manifest-v1";
export const MAX_MANIFEST_BYTES = 1024 * 1024;

// Each update platform's package, as tools/package.mjs names it: `<binary>_<version>_` followed by this.
const PACKAGES = new Map([
  ["windows-x86_64-nsis", "windows-x64-setup.exe"],
  ["windows-x86_64-zip", "windows-x64-portable.zip"],
  ["darwin-aarch64-app", "macos-arm64.app.tar.gz"],
  ["darwin-x86_64-app", "macos-x64.app.tar.gz"],
  ["linux-x86_64-appimage", "linux-x64.AppImage"],
  ["linux-x86_64-deb", "linux-x64.deb"],
]);

/** Why `file` cannot be the package of update platform `platform` for release `version`, or null
 *  when it is named as tools/package.mjs names that package. */
export function packageFileProblem(platform, version, file) {
  if (!PACKAGES.has(platform)) return `${platform} is not an update platform`;
  const ending = `_${version}_${PACKAGES.get(platform)}`;
  return typeof file === "string" && /^[a-z\d][\w.-]*$/i.test(file) && file.endsWith(ending) ? null
    : `${platform} requires a package file named <name>${ending}, as tools/package.mjs writes it`;
}

/** The signed manifest file as tools/update-manifest.mjs writes it. */
export const envelopeText = (payload, signature) => JSON.stringify({ payload, signature }, null, 2) + "\n";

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

function validatePlatforms(platforms) {
  if (!isObject(platforms) || Object.keys(platforms).length === 0) throw new Error("has no platforms");
  for (const [key, entry] of Object.entries(platforms)) {
    if (!webUrl(entry?.url)) throw new Error(`has no valid url for ${key}`);
    if (!hasPackageSignature(entry.signature)) throw new Error(`has an invalid package signature for ${key}`);
    if (!isPositiveInteger(entry.size)) throw new Error(`has no size for ${key}`);
    if (entry.mirrors !== undefined && !(Array.isArray(entry.mirrors) && entry.mirrors.every(webUrl))) {
      throw new Error(`has an invalid mirror for ${key}`);
    }
  }
}

/** The update public key in `text`, the content of a Tauri `.key.pub` file: base64 of a Minisign
 *  public key file, whose key line holds `Ed`, the 8-byte key id and the Ed25519 key. */
export function publicKey(text) {
  const line = decodeBase64(text.trim())?.toString("utf8").trim().split(/\r?\n/)[1];
  const bytes = decodeBase64(line);
  if (bytes?.length !== 42 || bytes[0] !== 0x45 || bytes[1] !== 0x64) throw new Error("is not a Minisign public key");
  const key = createPublicKey({ key: { kty: "OKP", crv: "Ed25519", x: bytes.subarray(10).toString("base64url") }, format: "jwk" });
  return { id: bytes.subarray(2, 10), key };
}

/** The Minisign signature in `encoded` (base64 of a signature file, as Tauri writes it) read as the
 *  program's decoder reads it, or null when it is malformed: whether it signs the BLAKE2b-512 digest
 *  of the message (`prehashed`) or the message itself, its key id, signature, trusted comment and
 *  global signature. */
function decodeSignature(encoded) {
  // Lines as the program's Minisign decoder reads them (Rust `str::lines`, split at "\n" and
  // "\r\n"): the first is the untrusted comment, whatever it holds; nothing else is trimmed.
  const text = decodeBase64(encoded);
  const lines = text && isUtf8(text) ? text.toString("utf8").split(/\r?\n/) : [];
  const packet = decodeBase64(lines[1]);
  const global = decodeBase64(lines[3]);
  const trusted = lines[2]?.startsWith("trusted comment: ") ? lines[2].slice(17) : null;
  if (packet?.length !== 74 || packet[0] !== 0x45 || (packet[1] !== 0x44 && packet[1] !== 0x64) || global?.length !== 64
      || trusted === null) {
    return null;
  }
  return { prehashed: packet[1] === 0x44, keyId: packet.subarray(2, 10), signature: packet.subarray(10), trusted, global };
}

/** Whether `decoded` (from decodeSignature) signs `message` with `key`, its trusted comment included. */
const verifies = (decoded, message, key) => verify(null, message, key.key, decoded.signature)
  && verify(null, Buffer.concat([decoded.signature, Buffer.from(decoded.trusted, "utf8")]), key.key, decoded.global);

/** Whether the trusted comment of `decoded` names `version`, once. */
function signsVersion(decoded, version) {
  const versions = decoded.trusted.split("\t").filter((field) => field.startsWith("version:"));
  return versions.length === 1 && versions[0] === `version:${version}`;
}

/** Null when `signature`, a package signature of a manifest, signs the package with `key` for release
 *  `version`, as the Tauri signer signs packages; else why not, phrased to follow the file's name.
 *  `digest` is the package's BLAKE2b-512 digest; `read()` gives its bytes, for a signature of the
 *  whole file. */
export function packageSignatureProblem(signature, { digest, read }, key, version) {
  const decoded = decodeSignature(signature);
  if (!decoded) return "has a malformed signature in the manifest";
  if (!decoded.keyId.equals(key.id)) return "is signed with another key than the update key";
  if (!verifies(decoded, decoded.prehashed ? digest : read(), key)) return "does not match its signature in the manifest";
  return signsVersion(decoded, version) ? null : `is not signed for version ${version}`;
}

/** The manifest of the signed envelope `bytes` (a Buffer) once its signature verifies with `key`
 *  (from publicKey) and its trusted comment names the manifest purpose, as the program checks it
 *  (crates/lizzie-core/src/update/manifest.rs): prehashed Minisign only. Throws with the reason,
 *  phrased to follow the file's name. */
export function openManifest(bytes, key) {
  if (bytes.length > MAX_MANIFEST_BYTES) throw new Error("is unexpectedly large");
  if (!isUtf8(bytes)) throw new Error("is not UTF-8 text");
  let envelope;
  try {
    envelope = JSON.parse(bytes.toString("utf8"));
  } catch {
    throw new Error("is not JSON");
  }
  if (!isObject(envelope) || typeof envelope.payload !== "string" || typeof envelope.signature !== "string") {
    throw new Error("is not a signed manifest envelope");
  }
  const decoded = decodeSignature(envelope.signature);
  if (!decoded?.prehashed) throw new Error("has a malformed signature");
  if (!decoded.keyId.equals(key.id)) throw new Error("is signed with another key");
  const digest = createHash("blake2b512").update(envelope.payload, "utf8").digest();
  if (!verifies(decoded, digest, key)) throw new Error("has a signature that does not verify");
  if (!signsVersion(decoded, MANIFEST_PURPOSE)) throw new Error("is signed for another use than an update manifest");
  let manifest;
  try {
    manifest = JSON.parse(envelope.payload);
  } catch {
    throw new Error("has a payload that is not JSON");
  }
  validatePayload(manifest);
  return manifest;
}

/** Fails unless `bytes`, a manifest file that opened as `manifest`, is in the exact form
 *  tools/update-manifest.mjs writes, so that what the program reads is what was checked here (it
 *  refuses, for one, a field given twice), with the publication date as the tool writes it. */
export function checkPublishable(bytes, manifest) {
  const { payload, signature } = JSON.parse(bytes.toString("utf8"));
  if (bytes.toString("utf8") !== envelopeText(payload, signature) || JSON.stringify(JSON.parse(payload)) !== payload) {
    throw new Error("is not in the form tools/update-manifest.mjs writes");
  }
  const date = manifest.pub_date;
  const time = typeof date === "string" && /^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ$/.test(date) ? new Date(date) : null;
  if (date != null && (!time || Number.isNaN(time.getTime()) || time.toISOString().replace(/\.000Z$/, "Z") !== date)) {
    throw new Error("has an invalid pub_date");
  }
}

/** -1, 0 or 1 as release version `a` (`X.Y.Z`) is older than, the same as or newer than `b`; null
 *  when either is not `X.Y.Z`. */
export function compareVersions(a, b) {
  const parts = (v) => /^(\d+)\.(\d+)\.(\d+)$/.exec(v)?.slice(1).map(Number);
  const [x, y] = [parts(a), parts(b)];
  if (!x || !y) return null;
  const i = x.findIndex((n, k) => n !== y[k]);
  return i < 0 ? 0 : Math.sign(x[i] - y[i]);
}
