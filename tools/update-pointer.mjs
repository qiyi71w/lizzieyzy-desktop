#!/usr/bin/env node
// Copies a published release's update manifest to the pointer release the program reads
// (.github/workflows/update-pointer.yml, docs/updates.md#the-pointer-releases).
//
//   node tools/update-pointer.mjs --tag <release tag> [--repo <owner/name>] [--dry-run]
//
// The release must be published and carry `lizzieyzy-tauri-update.json`, the manifest the
// maintainer uploaded with the signed packages, with platforms the program accepts (each with a
// web address, a signature and a size); this step neither writes nor changes manifests.
// The manifest's `prerelease` mark decides the pointer: `tauri-beta` for a test release, else
// `tauri-stable`, in the same repository (--repo, default $GITHUB_REPOSITORY). The manifest there
// is replaced, unless it is of a newer version: then the step changes nothing and succeeds,
// saying it skipped. A manifest there that cannot be read is replaced. If the replacement upload
// fails, the previous manifest is put back and the step fails. A missing pointer release is
// created as a pre-release that is not the latest release. --dry-run reads the releases and
// prints what it would do without writing. Output lines that a GitHub runner would read as
// workflow commands (`::` or `##[`, from a tag, a manifest or `gh`) are printed after `> `.
// Uses the GitHub CLI `gh`, authenticated through GH_TOKEN or `gh auth login`.

import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { tagVersion } from "./release-version.mjs";

export const MANIFEST_NAME = "lizzieyzy-tauri-update.json";
const NOTES = `Pointer release: ${MANIFEST_NAME} here is the update manifest of the newest release of this channel, `
  + "read by LizzieYzy Next's Check for updates. It is replaced on every release; download packages from the release itself.";

/** `gh` with `args`; throws with its own error lines when it fails. */
function gh(args) {
  const run = spawnSync("gh", args, { encoding: "utf8" });
  if (run.error) throw new Error(`gh could not run: ${run.error.message}`);
  if (run.status !== 0) throw new Error(`gh ${args.slice(0, 2).join(" ")} failed: ${run.stderr.trim()}`);
  return run.stdout;
}

/** The release `tag` of `repo` with `fields`, or null when the repository has no such release. */
function release(repo, tag, fields) {
  const run = spawnSync("gh", ["release", "view", tag, "--repo", repo, "--json", fields], { encoding: "utf8" });
  if (run.error) throw new Error(`gh could not run: ${run.error.message}`);
  if (run.status === 0) return JSON.parse(run.stdout);
  if (/release not found/i.test(run.stderr)) return null;
  throw new Error(`gh release view ${tag} failed: ${run.stderr.trim()}`);
}

/** What was read is not a usable manifest (as opposed to `gh` failing to read it). */
class ManifestError extends Error {}

/** The manifest on release `tag`, downloaded into `dir`; `gh` failures throw an Error, an asset
 *  that is not a manifest a ManifestError (its `file` still downloaded). */
function download(repo, tag, dir) {
  fs.mkdirSync(dir, { recursive: true });
  gh(["release", "download", tag, "--repo", repo, "--pattern", MANIFEST_NAME, "--dir", dir]);
  const file = path.join(dir, MANIFEST_NAME);
  let manifest;
  try {
    manifest = JSON.parse(fs.readFileSync(file, "utf8"));
  } catch (error) {
    throw new ManifestError(`${MANIFEST_NAME} on ${tag} is not JSON: ${error.message}`);
  }
  if (typeof manifest !== "object" || manifest === null || typeof manifest.version !== "string") {
    throw new ManifestError(`${MANIFEST_NAME} on ${tag} has no version`);
  }
  if (!["boolean", "undefined"].includes(typeof manifest.prerelease) && manifest.prerelease !== null) {
    throw new ManifestError(`${MANIFEST_NAME} on ${tag} has a prerelease mark that is not true or false`);
  }
  const problem = platformsProblem(manifest.platforms);
  if (problem) throw new ManifestError(`${MANIFEST_NAME} on ${tag} ${problem}`);
  return { file, version: manifest.version.trim().replace(/^v/, ""), prerelease: manifest.prerelease === true };
}

const httpUrl = (value) => {
  if (typeof value !== "string") return false;
  try {
    const url = new URL(value.trim());
    return (url.protocol === "https:" || url.protocol === "http:") && url.hostname !== "";
  } catch {
    return false;
  }
};

/** Why the manifest's `platforms` would make the program refuse the whole manifest, as
 *  lizzie_core::update::parse_release does; null when every entry is usable. */
function platformsProblem(platforms) {
  if (typeof platforms !== "object" || platforms === null || Array.isArray(platforms) || Object.keys(platforms).length === 0) {
    return "has no platforms";
  }
  for (const [key, entry] of Object.entries(platforms)) {
    const text = (name) => (typeof entry?.[name] === "string" ? entry[name].trim() : "");
    if (!httpUrl(text("url"))) return `has no valid url for ${key}`;
    if (text("signature") === "") return `has no signature for ${key}`;
    if (!Number.isSafeInteger(entry.size) || entry.size <= 0) return `has no size for ${key}`;
    if (entry.mirrors !== undefined && !(Array.isArray(entry.mirrors) && entry.mirrors.every(httpUrl))) {
      return `has an invalid mirror for ${key}`;
    }
  }
  return null;
}

/** `text` with every line that a GitHub runner would read as a workflow command (`::name::` or
 *  `##[name]`, after any leading space) prefixed by `> `: tags, `gh` errors and manifest text
 *  come from outside and are printed as they are otherwise. */
function inert(text) {
  return text.replace(/^(\s*)(::|##\[)/gm, "$1> $2");
}

/** Whether release version `a` (`X.Y.Z`) is newer than `b`; null when either is not `X.Y.Z`. */
function newer(a, b) {
  const parts = (v) => /^(\d+)\.(\d+)\.(\d+)$/.exec(v)?.slice(1).map(Number);
  const [x, y] = [parts(a), parts(b)];
  if (!x || !y) return null;
  const i = x.findIndex((n, k) => n !== y[k]);
  return i >= 0 && x[i] > y[i];
}

const quote = (arg) => (/^[\w@%+=:,./-]+$/.test(arg) ? arg : `'${arg.replaceAll("'", "'\\''")}'`);

/** Copies the manifest of release `tag` to its pointer release; with `dryRun`, only prints. */
export function updatePointer({ tag, repo, dryRun = false, log = (line) => console.log(inert(line)) }) {
  const version = tagVersion(tag);
  if (!version) throw new Error(`${tag} is not a release tag (tauri-next-YYYY-MM-DD.N)`);
  const published = release(repo, tag, "isDraft,assets");
  if (!published) throw new Error(`${repo} has no release ${tag}`);
  if (published.isDraft) throw new Error(`release ${tag} is a draft: publish it first`);
  if (!published.assets.some((asset) => asset.name === MANIFEST_NAME)) {
    throw new Error(`release ${tag} has no ${MANIFEST_NAME}: upload the manifest written for it first`);
  }
  const work = fs.mkdtempSync(path.join(os.tmpdir(), "update-pointer-"));
  try {
    const manifest = download(repo, tag, path.join(work, "release"));
    if (manifest.version !== version) {
      throw new Error(`${MANIFEST_NAME} on ${tag} is for version ${manifest.version}, not ${version}`);
    }
    const pointer = manifest.prerelease ? "tauri-beta" : "tauri-stable";
    log(`release: ${repo} ${tag}, version ${version}, ${manifest.prerelease ? "test release" : "release"}`);
    log(`target: ${repo} ${pointer}`);
    const current = release(repo, pointer, "assets");
    // The manifest on the pointer now: { file, version } or { file, unreadable }; a `gh` failure
    // reading it stops the step before any write.
    let previous = null;
    if (current?.assets.some((asset) => asset.name === MANIFEST_NAME)) {
      const dir = path.join(work, "pointer");
      try {
        previous = download(repo, pointer, dir);
      } catch (error) {
        if (!(error instanceof ManifestError)) throw error;
        previous = { file: path.join(dir, MANIFEST_NAME), unreadable: error.message };
      }
    }
    if (previous?.version && newer(previous.version, version)) {
      log(`skip: ${pointer} already carries version ${previous.version}, newer than ${version}; it is left as it is`);
      log(dryRun ? "dry run: nothing was written" : "done: nothing was written");
      return { version, pointer, created: false, skipped: true };
    }
    const commands = [];
    if (!current) {
      log(`create: release ${pointer} (pre-release, not latest)`);
      commands.push(["release", "create", pointer, "--repo", repo, "--prerelease", "--latest=false",
        "--title", pointer, "--notes", NOTES]);
    }
    if (previous) {
      const was = previous.version ?? `unreadable (${previous.unreadable})`;
      log(`replace: ${MANIFEST_NAME} on ${pointer}, version ${was} -> ${version}`);
    } else {
      log(`upload: ${MANIFEST_NAME} to ${pointer}, version ${version}`);
    }
    const upload = (file) => ["release", "upload", pointer, file, "--repo", repo, "--clobber"];
    commands.push(upload(manifest.file));
    for (const args of commands) {
      if (dryRun) {
        log(`dry run, not run: gh ${args.map(quote).join(" ")}`);
        continue;
      }
      try {
        gh(args);
      } catch (error) {
        // --clobber deletes the asset before uploading: a failed upload can leave the pointer
        // without a manifest, so the one read above goes back.
        if (args[1] !== "upload" || !previous) throw error;
        try {
          gh(upload(previous.file));
        } catch (restoreError) {
          throw new Error(`${error.message}\nputting the previous ${MANIFEST_NAME} back on ${pointer} also failed, `
            + `so ${pointer} may have no manifest until this step runs again: ${restoreError.message}`);
        }
        throw new Error(`${error.message}\nthe previous ${MANIFEST_NAME} was put back on ${pointer}`);
      }
    }
    log(dryRun ? "dry run: nothing was written" : `done: ${pointer} carries version ${version}`);
    return { version, pointer, created: !current, skipped: false };
  } finally {
    fs.rmSync(work, { recursive: true, force: true });
  }
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const usage = "usage: node tools/update-pointer.mjs --tag <release tag> [--repo <owner/name>] [--dry-run]";
  const options = { repo: process.env.GITHUB_REPOSITORY, dryRun: false };
  const argv = process.argv.slice(2);
  for (let i = 0; i < argv.length; i++) {
    if (argv[i] === "--dry-run") options.dryRun = true;
    else if ((argv[i] === "--tag" || argv[i] === "--repo") && i + 1 < argv.length) options[argv[i].slice(2)] = argv[++i];
    else {
      console.error(usage);
      process.exit(2);
    }
  }
  if (!options.tag || !options.repo) {
    console.error(usage);
    process.exit(2);
  }
  try {
    updatePointer(options);
  } catch (error) {
    console.error(inert(`update-pointer: ${error.message}`));
    process.exit(1);
  }
}
