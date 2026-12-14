#!/usr/bin/env node
// Mirrors the current release of the official channel to the project's R2 bucket for the website
// (.github/workflows/r2-release.yml, docs/updates.md#the-website-mirror).
//
//   node tools/r2-release.mjs --update-pubkey <file> --endpoint <url> --bucket <name> --public-base <url>
//                             --budget <bytes> [--repo <owner/name>] [--sources <owner/name>,...]
//                             [--region <name>] [--github-base <url>] [--dry-run]
//
// The access key is read from R2_ACCESS_KEY_ID and R2_SECRET_ACCESS_KEY.
//
// The release mirrored is the channel's current decision: the manifest with the highest release
// sequence on the `tauri-stable` pointers of the repositories the program reads (--sources), the
// one each keeps as `lizzieyzy-tauri-update.previous.json` included, verified with the update
// public key. Whatever started the run, no other release is mirrored, and no test release, engine
// package or other file. Its files are those of its release in --repo (default $GITHUB_REPOSITORY)
// that tools/package.mjs names as installers, portable and update packages (both macOS
// `.app.tar.gz` included) and their `.sha256` files; every package the manifest lists must be
// among them at its listed size, and every package needs its SHA-256 in a `.sha256` file.
// Everything is written under `tauri/` in the bucket:
//
//   tauri/releases/<tag>/<file>                       the files, downloaded from the GitHub release
//                                                     address (--github-base, default
//                                                     https://github.com), checked against size,
//                                                     SHA-256 and, for a package the manifest lists,
//                                                     its signature there; uploaded with the SHA-256
//                                                     the store verifies, then checked by its size
//                                                     and SHA-256 in the store
//   tauri/channels/stable/lizzieyzy-tauri-update.json the signed manifest, byte for byte
//   tauri/channels/stable/catalog.json                the website's catalog of the files, each with
//                                                     its mirror address (--public-base) and its
//                                                     GitHub address
//   tauri/sync.lock                                   held while a run writes
//
// Before the bucket, the catalog's GitHub form (`"mirror": false`) goes to the `tauri-stable`
// release of --repo as lizzieyzy-tauri-catalog.json, the website's way to GitHub when the bucket
// cannot be reached. While files of the release are missing, the bucket's catalog points at GitHub
// for this release too; only once every file is in the bucket at its size and SHA-256 and served
// at its public address do the manifest and the catalog switch to the mirror. A run fails before
// uploading when the bucket, with this release added to everything in it, would exceed --budget,
// and leaves the catalog on GitHub. A run that finds a newer sequence in the bucket or on the
// pointers, at the start or before switching or deleting, writes nothing more (`skip:`), and one
// whose lock another run took over stops. After switching, the files of other releases under
// tauri/releases/ are deleted; nothing else is but the run's own lock. A failed run changes
// nothing on GitHub but that catalog; running again completes the mirror of the current decision.
// --dry-run reads GitHub and the bucket and prints what it would do without writing.

import { createHash, randomUUID } from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { objectStore } from "./object-store.mjs";
import { releaseTag, tagVersion } from "./release-version.mjs";
import { SOURCES, decisions, describe, downloadAsset, examine, gh, latest, readPointer, release, uploaded } from "./update-github.mjs";
import { MANIFEST_NAME, checkPublishable, isPositiveInteger, packageSignatureProblem, publicKey } from "./update-manifest-format.mjs";
import { inert } from "./update-pointer.mjs";

export const RELEASES = "tauri/releases/";
export const MANIFEST_KEY = `tauri/channels/stable/${MANIFEST_NAME}`;
export const CATALOG_KEY = "tauri/channels/stable/catalog.json";
export const LOCK_KEY = "tauri/sync.lock";
/** The catalog's GitHub form on the `tauri-stable` release, for when the bucket cannot be reached. */
export const CATALOG_NAME = "lizzieyzy-tauri-catalog.json";
/** A lock older than this was left by a run that ended without releasing it (the workflow's runs
 *  end within two hours). */
const LOCK_LEASE_MS = 3 * 60 * 60 * 1000;

// The files of a release the mirror carries, as tools/package.mjs names them after `<name>_<version>_`.
const MIRRORED = /^(?:windows-x64-setup\.exe|windows-x64-portable\.zip|macos-(?:arm64|x64)\.(?:dmg|app\.tar\.gz)|linux-x64\.(?:AppImage|deb)|(?:windows|macos|linux)-(?:x64|arm64)\.sha256)$/;

/** What `name` is among the mirrored files of release `version` (the part after `_<version>_`), or null. */
function kindOf(name, version) {
  const parts = new RegExp(`^[a-z\\d][\\w.-]*_${version.replaceAll(".", "\\.")}_(.+)$`, "i").exec(name);
  return parts && MIRRORED.test(parts[1]) ? parts[1] : null;
}

const encodeKey = (key) => key.split("/").map(encodeURIComponent).join("/");
const bytesOf = (n) => `${n.toLocaleString("en-US")} bytes`;

/** The catalog in `bytes` as far as a run compares it: `{ sequence, tag, mirror }`, or null when
 *  there is none or it is not a catalog. */
function catalogOf(bytes) {
  if (!bytes) return null;
  try {
    const catalog = JSON.parse(bytes.toString("utf8"));
    return isPositiveInteger(catalog?.sequence) ? catalog : null;
  } catch {
    return null;
  }
}

/** Downloads `url` into `file`, failing unless it is `size` bytes with SHA-256 `sha256` (any
 *  SHA-256 when null); returns its SHA-256 and BLAKE2b-512 digests. */
async function download(url, file, size, sha256) {
  const response = await fetch(url);
  if (!response.ok) throw new Error(`downloading ${url} failed: HTTP ${response.status}`);
  const hash = createHash("sha256");
  const blake = createHash("blake2b512");
  const out = fs.openSync(file, "w");
  let length = 0;
  try {
    for await (const chunk of response.body) {
      hash.update(chunk);
      blake.update(chunk);
      fs.writeSync(out, chunk);
      length += chunk.length;
    }
  } finally {
    fs.closeSync(out);
  }
  const digest = hash.digest("hex");
  if (length !== size) throw new Error(`${url} gave ${bytesOf(length)}, but the release lists ${bytesOf(size)}`);
  if (sha256 && digest !== sha256) {
    throw new Error(`${url} has SHA-256 ${digest}, but the release's .sha256 file lists ${sha256}`);
  }
  return { sha256: digest, blake2b: blake.digest() };
}

/** Null when the public address `url` serves `size` bytes with byte ranges, else why not. */
async function publicProblem(url, size) {
  try {
    const response = await fetch(url, { headers: { range: "bytes=0-0" }, redirect: "manual" });
    await response.body?.cancel();
    const range = response.headers.get("content-range");
    return response.status === 206 && range === `bytes 0-0/${size}` ? null
      : `HTTP ${response.status}${range ? `, Content-Range ${range}` : ""}`;
  } catch (error) {
    return error.cause?.message ?? error.message;
  }
}

/** The channel's current decision on the `tauri-stable` pointers of `sources`, each pointer's kept
 *  previous manifest included, read into `dir`, or null; `log` gets what each pointer carries. */
function currentDecision(sources, key, dir, log = () => {}) {
  const found = sources.flatMap((source, i) => {
    const seen = readPointer(source, "tauri-stable", key, path.join(dir, String(i)));
    log(`found: ${describe(`${source} tauri-stable`, seen?.current ?? null)}`);
    if (seen?.previous) log(`found: ${describe(seen.previous.where, seen.previous)}`);
    return [seen?.current, seen?.previous];
  });
  return latest(decisions(found, false));
}

/** The release the mirror carries now, read from GitHub: the channel's current decision, its files
 *  with sizes and SHA-256, and both catalogs. */
async function readRelease({ repo, sources, key, githubBase, publicBase, work, log }) {
  const decision = currentDecision(sources, key, path.join(work, "pointers"), log);
  if (!decision) throw new Error("no tauri-stable pointer carries a verified release yet: there is nothing to mirror");
  const { manifest } = decision;
  try {
    checkPublishable(decision.bytes, manifest);
  } catch (error) {
    throw new Error(`${MANIFEST_NAME} on ${decision.where} ${error.message}`);
  }
  const tag = releaseTag(manifest.version);
  if (tagVersion(tag) !== manifest.version) throw new Error(`${decision.where} carries version ${manifest.version}, which has no release tag`);
  log(`decision: #${manifest.sequence}, version ${manifest.version}, release ${tag} (${decision.where})`);

  const view = release(repo, tag, "isDraft,assets");
  if (!view) throw new Error(`${repo} has no release ${tag}`);
  if (view.isDraft) throw new Error(`release ${tag} in ${repo} is a draft`);
  const github = (name) => `${githubBase}/${repo}/releases/download/${tag}/${encodeURIComponent(name)}`;
  const files = uploaded(view.assets).map(({ name, size }) => ({ name, size, kind: kindOf(name, manifest.version) }))
    .filter((file) => file.kind).sort((a, b) => (a.name < b.name ? -1 : 1));
  for (const [platform, { url, size, signature }] of Object.entries(manifest.platforms)) {
    const name = decodeURIComponent(new URL(url).pathname.split("/").pop());
    const file = files.find((item) => item.name === name);
    if (!file) throw new Error(`the manifest's ${platform} package ${name} is not a file of release ${tag} in ${repo}`);
    if (file.size !== size) throw new Error(`${name} on release ${tag} is ${bytesOf(file.size)}, but the manifest lists ${bytesOf(size)}`);
    file.signature = signature;
  }
  // The `.sha256` files are downloaded now: they give the SHA-256 of the packages.
  const digests = new Map();
  for (const sums of files.filter((file) => file.kind.endsWith(".sha256"))) {
    sums.path = path.join(work, sums.name);
    sums.sha256 = (await download(github(sums.name), sums.path, sums.size, null)).sha256;
    for (const line of fs.readFileSync(sums.path, "utf8").split("\n").filter((text) => text.trim())) {
      const [, digest, name] = /^([\da-f]{64}) [ *](.+)$/i.exec(line.trimEnd()) ?? [];
      if (!digest) throw new Error(`${sums.name} on release ${tag} has a line that is not '<SHA-256>  <file>'`);
      if (digests.has(name) && digests.get(name) !== digest.toLowerCase()) {
        throw new Error(`the .sha256 files of release ${tag} give ${name} two different SHA-256`);
      }
      digests.set(name, digest.toLowerCase());
    }
  }
  for (const file of files.filter((item) => !item.kind.endsWith(".sha256"))) {
    file.sha256 = digests.get(file.name);
    if (!file.sha256) throw new Error(`no .sha256 file of release ${tag} lists ${file.name}`);
  }
  const objects = files.map((file) => {
    const objectKey = `${RELEASES}${tag}/${file.name}`;
    return { ...file, key: objectKey, url: `${publicBase}/${encodeKey(objectKey)}`, github: github(file.name) };
  });
  const catalog = (mirror) => Buffer.from(JSON.stringify({
    schema: 1, channel: "stable", tag, version: manifest.version, sequence: manifest.sequence, mirror,
    release: manifest.notesUrl ?? null,
    files: objects.map(({ name, kind, size, sha256, url, github: fallback }) => ({ name, kind, size, sha256, url: mirror ? url : fallback, github: fallback })),
  }, null, 2) + "\n");
  log(`release: ${repo} ${tag}, ${objects.length} files, ${bytesOf(objects.reduce((sum, item) => sum + item.size, 0))}`);
  return { decision, tag, objects, active: catalog(true), fallback: catalog(false) };
}

/** Takes the bucket's lock for run `run`: `check()` fails once another run has taken it over, and
 *  `release()` deletes it while it is still this run's. */
async function takeLock(store, run, log) {
  const body = Buffer.from(`${JSON.stringify({ run, since: new Date().toISOString() })}\n`);
  const headers = { "content-type": "application/json", "cache-control": "no-store" };
  let response = await store.put(LOCK_KEY, body, { ...headers, "if-none-match": "*" });
  if (response.status === 412 || response.status === 409) {
    // Held: by a running run, or left by one that ended without releasing it (judged by the
    // object's age, whatever it holds).
    const head = await store.head(LOCK_KEY);
    let held = null;
    try {
      held = JSON.parse((await store.get(LOCK_KEY))?.toString("utf8") ?? "null");
    } catch {
      // Not a lock this tool wrote: its age still decides.
    }
    const holder = `${held?.run ?? "an unknown run"} since ${head?.lastModified ?? "an unknown time"}`;
    if (head && !(Date.now() - Date.parse(head.lastModified) > LOCK_LEASE_MS)) {
      throw new Error(`another run holds ${LOCK_KEY} (${holder}): run again once it has finished. Nothing was written`);
    }
    response = await store.put(LOCK_KEY, body, { ...headers, ...(head ? { "if-match": head.etag } : { "if-none-match": "*" }) });
    if (response.status === 412 || response.status === 409) throw new Error(`another run took ${LOCK_KEY} first. Nothing was written`);
    if (head) log(`lock: took over ${LOCK_KEY}, left by ${holder}`);
  }
  store.ok(`taking ${LOCK_KEY}`, response);
  const ours = async () => (await store.get(LOCK_KEY))?.equals(body) ?? false;
  return {
    async check() {
      if (!(await ours())) throw new Error(`${LOCK_KEY} now belongs to another run, which took it over: this run stops here`);
    },
    async release() {
      if (await ours()) await store.remove(LOCK_KEY);
    },
  };
}

/** Puts `catalog` (the GitHub form for sequence `sequence`) on the `tauri-stable` release of `repo`
 *  unless that already lists it or a newer sequence; with `dryRun`, only prints. */
function keepOnGitHub({ repo, catalog, sequence, tag, dryRun, work, log }) {
  const pointer = release(repo, "tauri-stable", "assets");
  if (!pointer) throw new Error(`${repo} has no tauri-stable release to keep ${CATALOG_NAME} on`);
  const where = `${repo} tauri-stable ${CATALOG_NAME}`;
  const kept = uploaded(pointer.assets).some((asset) => asset.name === CATALOG_NAME)
    ? downloadAsset(repo, "tauri-stable", CATALOG_NAME, path.join(work, "github-catalog")).bytes : null;
  if (kept?.equals(catalog)) return log(`unchanged: ${where} lists #${sequence}`);
  const listed = catalogOf(kept)?.sequence;
  if (listed > sequence) return log(`skip: ${where} lists #${listed}, newer than #${sequence}`);
  log(`github: ${where} -> #${sequence}, ${tag}`);
  if (dryRun) return undefined;
  const file = path.join(work, CATALOG_NAME);
  fs.writeFileSync(file, catalog);
  gh(["release", "upload", "tauri-stable", file, "--repo", repo, "--clobber"]);
  return undefined;
}

/** Mirrors the channel's current release; with `dryRun`, only prints. */
export async function mirrorRelease({ repo, sources = SOURCES, pubkeyFile, store, bucket, publicBase, githubBase = "https://github.com",
  budget, dryRun = false, run = process.env.GITHUB_RUN_ID ? `workflow run ${process.env.GITHUB_RUN_ID}` : `local ${randomUUID()}`,
  log = (line) => console.log(inert(line)) }) {
  let key;
  try {
    key = publicKey(fs.readFileSync(pubkeyFile, "utf8"));
  } catch (error) {
    throw new Error(`the update public key ${pubkeyFile} ${error.message}`);
  }
  const work = fs.mkdtempSync(path.join(os.tmpdir(), "r2-release-"));
  let lock = null;
  try {
    const { decision, tag, objects, active, fallback } = await readRelease({ repo, sources, key, githubBase, publicBase, work, log });
    const sequence = decision.manifest.sequence;
    const nothing = () => log(dryRun ? "dry run: nothing was written" : "done: nothing was written");
    // GitHub keeps the website's way to this release, whatever happens to the bucket.
    keepOnGitHub({ repo, catalog: fallback, sequence, tag, dryRun, work, log });
    if (!dryRun) lock = await takeLock(store, run, log);
    /** Fails once another run has taken the lock over. */
    const holding = async () => lock?.check();
    let checks = 0;
    /** Why the pointers now carry a newer decision than this run's, or null. */
    const superseded = () => {
      const now = currentDecision(sources, key, path.join(work, `pointers-again-${checks++}`));
      return now && now.manifest.sequence > sequence ? `${now.where} carries #${now.manifest.sequence}` : null;
    };

    /** What the bucket's channel carries: its manifest (examined) and catalog. */
    const channel = async () => {
      const bytes = await store.get(MANIFEST_KEY);
      const catalogBytes = await store.get(CATALOG_KEY);
      return { manifest: bytes && examine({ bytes }, key, `${bucket} ${MANIFEST_KEY}`), catalogBytes, catalog: catalogOf(catalogBytes) };
    };
    /** Why the channel now belongs to a newer decision than this run's, or null. */
    const newer = ({ manifest, catalog }) => {
      if (manifest?.manifest && !manifest.manifest.prerelease && manifest.manifest.sequence > sequence) {
        return `${manifest.where} carries #${manifest.manifest.sequence}`;
      }
      return catalog?.sequence > sequence ? `${bucket} ${CATALOG_KEY} is for #${catalog.sequence}` : null;
    };
    const describeChannel = ({ manifest, catalog }) => {
      log(`found: ${describe(`${bucket} ${MANIFEST_KEY}`, manifest)}`);
      log(`found: ${bucket} ${CATALOG_KEY}: ${catalog ? `#${catalog.sequence}, ${catalog.tag}, ${catalog.mirror ? "mirror" : "GitHub"}` : "no catalog"}`);
    };

    const inventory = await store.list("");
    const usage = inventory.reduce((sum, item) => sum + item.size, 0);
    log(`bucket: ${bucket}, ${inventory.length} objects, ${bytesOf(usage)}`);
    let now = await channel();
    describeChannel(now);
    const ahead = newer(now);
    if (ahead) {
      log(`skip: ${ahead}, newer than #${sequence}; the mirror is left as it is`);
      return nothing();
    }
    if (now.manifest?.manifest?.sequence === sequence && !now.manifest.bytes.equals(decision.bytes)) {
      throw new Error(`${now.manifest.where} carries #${sequence} with other content than ${decision.where}; one sequence must `
        + "stay one signed manifest. Nothing was written");
    }

    const present = new Map(inventory.map((item) => [item.key, item]));
    const uploads = [];
    for (const object of objects) {
      const head = present.has(object.key) ? await store.head(object.key) : null;
      if (head?.size === object.size && head.sha256 === object.sha256) {
        log(`reuse: ${object.key}`);
      } else {
        uploads.push(object);
        log(`upload: ${object.key} (${bytesOf(object.size)}${head ? `, replacing ${bytesOf(head.size)} with SHA-256 ${head.sha256 ?? "unknown"}` : ""})`);
      }
    }
    const planned = new Set(objects.map((object) => object.key));
    const isStale = ({ key: objectKey }) => {
      const dir = /^tauri\/releases\/([^/]+)\/[^/]+$/.exec(objectKey)?.[1];
      return Boolean(dir && tagVersion(dir)) && !planned.has(objectKey);
    };
    const stale = inventory.filter(isStale);
    const added = uploads.reduce((sum, object) => sum + object.size - (present.get(object.key)?.size ?? 0), 0);
    const peak = usage + uploads.reduce((sum, object) => sum + object.size, 0) + active.length + decision.bytes.length;
    const after = usage + added - stale.reduce((sum, item) => sum + item.size, 0);
    log(`budget: ${bytesOf(peak)} at most while the release is added, ${bytesOf(after)} after the old files are deleted; `
      + `budget ${bytesOf(budget)}`);
    for (const item of stale) log(`delete after switching: ${item.key}`);
    const switched = now.manifest?.bytes.equals(decision.bytes) && now.catalogBytes?.equals(active);
    const overBudget = uploads.length > 0 && peak > budget;
    if (dryRun) {
      if (overBudget) log(`over budget: a run would point the catalog at GitHub for #${sequence} and upload nothing`);
      else if (!switched || uploads.length) log(`switch: ${MANIFEST_KEY} and ${CATALOG_KEY} to #${sequence} once every file is checked`);
      else log(`unchanged: the mirror carries #${sequence}`);
      return nothing();
    }

    let wrote = false;
    /** Writes channel object `objectKey` unless a newer decision has reached the channel; reads it
     *  back, and fails unless it holds `bytes`. */
    const write = async (objectKey, bytes, what) => {
      await holding();
      const before = await channel();
      const reason = newer(before);
      if (reason) return reason;
      let failure = null;
      try {
        const response = await store.put(objectKey, bytes, { "content-type": "application/json", "cache-control": "no-cache" });
        store.ok(`writing ${objectKey}`, response);
      } catch (error) {
        failure = error;
      }
      const back = await store.get(objectKey).catch(() => null);
      if (!back?.equals(bytes)) throw failure ?? new Error(`${objectKey} does not read back as written`);
      if (failure) log(`note: writing ${objectKey} reported an error, but it reads back as written: ${failure.message}`);
      log(what);
      wrote = true;
      return null;
    };
    /** Points the catalog at GitHub for this release unless it already does: null when it does
     *  now, else the newer decision that stopped it. */
    const toGitHub = async () => {
      if (now.catalogBytes?.equals(fallback)) return null;
      const reason = await write(CATALOG_KEY, fallback, `fallback: ${CATALOG_KEY} -> GitHub for #${sequence}, ${tag}`);
      if (!reason) now = { ...now, catalogBytes: fallback };
      return reason;
    };
    /** The error of a run stopped by `why` before switching, once the catalog points at GitHub. */
    const failed = async (why) => {
      let state;
      try {
        const reason = await toGitHub();
        state = reason ? `${reason}, so the catalog is left to that decision` : `the website's catalog points at GitHub for #${sequence}`;
      } catch (error) {
        state = `pointing the website's catalog at GitHub failed too (${error.message})`;
      }
      return new Error(`${why}; ${state}: run again`);
    };

    if (overBudget) {
      throw await failed(`adding ${tag} would take the bucket to ${bytesOf(peak)}, over the budget of ${bytesOf(budget)}: nothing was uploaded`);
    }
    // Until every file is in place, the website takes them from GitHub.
    if (uploads.length > 0 || !now.catalogBytes?.equals(active)) {
      const reason = await toGitHub();
      if (reason) {
        log(`skip: ${reason}, newer than #${sequence}; the mirror is left as it is`);
        return nothing();
      }
    }
    for (const object of uploads) {
      await holding();
      const file = path.join(work, object.name);
      try {
        if (!fs.existsSync(file)) {
          const { blake2b } = await download(object.github, file, object.size, object.sha256);
          const problem = object.signature && packageSignatureProblem(object.signature,
            { digest: blake2b, read: () => fs.readFileSync(file) }, key, decision.manifest.version);
          if (problem) throw new Error(`${object.name} ${problem}`);
        }
        let failure = null;
        try {
          const response = await store.put(object.key, { file, size: object.size, sha256: object.sha256 }, {
            "content-type": "application/octet-stream", "content-disposition": `attachment; filename="${object.name}"`,
            "cache-control": "public, max-age=3600",
          });
          store.ok(`uploading ${object.key}`, response);
        } catch (error) {
          failure = error;
        }
        const head = await store.head(object.key).catch(() => null);
        if (head?.size !== object.size || head.sha256 !== object.sha256) {
          throw failure ?? new Error(`${object.key} reads back as ${head ? bytesOf(head.size) : "missing"}`);
        }
        if (failure) log(`note: uploading ${object.key} reported an error, but it reads back as uploaded: ${failure.message}`);
        wrote = true;
        log(`uploaded: ${object.key}`);
      } catch (error) {
        throw await failed(`${error.message}; ${object.name} is not in the mirror`);
      } finally {
        fs.rmSync(file, { force: true });
      }
    }
    const unreachable = [];
    for (const object of objects) {
      const problem = await publicProblem(object.url, object.size);
      if (problem) unreachable.push(`${object.url} (${problem})`);
    }
    if (unreachable.length) throw await failed(`the public address does not serve ${unreachable.join(", ")}`);

    const later = superseded();
    if (later) {
      log(`skip: ${later}, newer than #${sequence}; the mirror is left to that decision`);
      return log("done: the run of the newer decision switches the mirror and deletes old files");
    }
    for (const [objectKey, bytes] of [[MANIFEST_KEY, decision.bytes], [CATALOG_KEY, active]]) {
      const current = objectKey === MANIFEST_KEY ? now.manifest?.bytes : now.catalogBytes;
      if (current?.equals(bytes)) continue;
      let reason;
      try {
        reason = await write(objectKey, bytes, `switch: ${objectKey} -> #${sequence}, ${tag}`);
      } catch (error) {
        throw new Error(`${error.message}; the website's catalog stays on GitHub for #${sequence}: run again`);
      }
      if (reason) {
        log(`skip: ${reason}, newer than #${sequence}; the mirror is left to that decision`);
        return log("done: the run of the newer decision switches the mirror and deletes old files");
      }
    }

    // Only the files of this release are referenced now: the others under tauri/releases/ go.
    now = await channel();
    if (!now.manifest?.bytes.equals(decision.bytes) || !now.catalogBytes?.equals(active)) {
      throw new Error(`the channel changed while switching to #${sequence}; nothing was deleted: run again`);
    }
    const overtaken = superseded();
    if (overtaken) {
      log(`skip: ${overtaken}, newer than #${sequence}; the old files are left to the run of that decision`);
      return log(`done: the mirror carries #${sequence}, ${tag}`);
    }
    const undeleted = [];
    for (const item of (await store.list(RELEASES)).filter(isStale)) {
      await holding();
      try {
        await store.remove(item.key);
        log(`deleted: ${item.key}`);
        wrote = true;
      } catch (error) {
        undeleted.push(`${item.key} (${error.message})`);
      }
    }
    if (undeleted.length) throw new Error(`the mirror carries #${sequence}, but deleting old files failed: ${undeleted.join(", ")}; run again`);
    log(wrote ? `done: the mirror carries #${sequence}, ${tag}` : `unchanged: the mirror carries #${sequence}, ${tag}`);
    return undefined;
  } finally {
    try {
      await lock?.release();
    } catch (error) {
      log(`warning: releasing ${LOCK_KEY} failed (${error.message}); the next run takes it over after three hours`);
    }
    fs.rmSync(work, { recursive: true, force: true });
  }
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const usage = "usage: node tools/r2-release.mjs --update-pubkey <file> --endpoint <url> --bucket <name> --public-base <url> "
    + "--budget <bytes> [--repo <owner/name>] [--sources <owner/name>,...] [--region <name>] [--github-base <url>] [--dry-run]";
  const options = { repo: process.env.GITHUB_REPOSITORY, region: "auto", "github-base": "https://github.com", dryRun: false };
  const argv = process.argv.slice(2);
  const names = ["--update-pubkey", "--endpoint", "--bucket", "--public-base", "--budget", "--repo", "--sources", "--region", "--github-base"];
  for (let i = 0; i < argv.length; i++) {
    if (argv[i] === "--dry-run") options.dryRun = true;
    else if (names.includes(argv[i]) && i + 1 < argv.length) options[argv[i].slice(2)] = argv[++i];
    else {
      console.error(usage);
      process.exit(2);
    }
  }
  const budget = Number(options.budget);
  const base = (name) => options[name]?.replace(/\/+$/, "");
  const { R2_ACCESS_KEY_ID: accessKeyId, R2_SECRET_ACCESS_KEY: secretAccessKey } = process.env;
  if (!options["update-pubkey"] || !options.endpoint || !options.bucket || !options["public-base"] || !options.repo
      || !Number.isSafeInteger(budget) || budget <= 0) {
    console.error(usage);
    process.exit(2);
  }
  try {
    if (!accessKeyId || !secretAccessKey) throw new Error("set R2_ACCESS_KEY_ID and R2_SECRET_ACCESS_KEY to the bucket's access key");
    for (const name of ["public-base", "github-base"]) {
      if (!/^https?:\/\/[^/?#\s]+(\/[^?#\s]*)?$/.test(options[name])) throw new Error(`--${name} must be a web address without a query`);
    }
    await mirrorRelease({
      repo: options.repo,
      sources: options.sources ? options.sources.split(",") : SOURCES,
      pubkeyFile: options["update-pubkey"],
      store: objectStore({ endpoint: options.endpoint, bucket: options.bucket, region: options.region, accessKeyId, secretAccessKey }),
      bucket: options.bucket,
      publicBase: base("public-base"),
      githubBase: base("github-base"),
      budget,
      dryRun: options.dryRun,
    });
  } catch (error) {
    console.error(inert(`r2-release: ${error.message}`));
    process.exit(1);
  }
}
