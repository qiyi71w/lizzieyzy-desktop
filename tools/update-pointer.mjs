#!/usr/bin/env node
// Copies a published release's update manifest to the pointer release the program reads
// (.github/workflows/update-pointer.yml, docs/updates.md#the-pointer-releases).
//
//   node tools/update-pointer.mjs --tag <release tag> [--repo <owner/name>] [--dry-run]
//
// The release must be published and carry `lizzieyzy-tauri-update.json`, the manifest the
// maintainer uploaded with the signed packages; this step neither writes nor changes manifests.
// The manifest's `prerelease` mark decides the pointer: `tauri-beta` for a test release, else
// `tauri-stable`, in the same repository (--repo, default $GITHUB_REPOSITORY). The manifest there
// is replaced; a missing pointer release is created as a pre-release that is not the latest
// release. --dry-run reads the releases and prints what it would do without writing.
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

/** The manifest on release `tag`, downloaded into `dir`. */
function download(repo, tag, dir) {
  fs.mkdirSync(dir, { recursive: true });
  gh(["release", "download", tag, "--repo", repo, "--pattern", MANIFEST_NAME, "--dir", dir]);
  const file = path.join(dir, MANIFEST_NAME);
  let manifest;
  try {
    manifest = JSON.parse(fs.readFileSync(file, "utf8"));
  } catch (error) {
    throw new Error(`${MANIFEST_NAME} on ${tag} is not JSON: ${error.message}`);
  }
  if (typeof manifest !== "object" || manifest === null || typeof manifest.version !== "string") {
    throw new Error(`${MANIFEST_NAME} on ${tag} has no version`);
  }
  if (!["boolean", "undefined"].includes(typeof manifest.prerelease) && manifest.prerelease !== null) {
    throw new Error(`${MANIFEST_NAME} on ${tag} has a prerelease mark that is not true or false`);
  }
  return { file, version: manifest.version.trim().replace(/^v/, ""), prerelease: manifest.prerelease === true };
}

const quote = (arg) => (/^[\w@%+=:,./-]+$/.test(arg) ? arg : `'${arg.replaceAll("'", "'\\''")}'`);

/** Copies the manifest of release `tag` to its pointer release; with `dryRun`, only prints. */
export function updatePointer({ tag, repo, dryRun = false, log = console.log }) {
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
    const commands = [];
    if (!current) {
      log(`create: release ${pointer} (pre-release, not latest)`);
      commands.push(["release", "create", pointer, "--repo", repo, "--prerelease", "--latest=false",
        "--title", pointer, "--notes", NOTES]);
    }
    if (current?.assets.some((asset) => asset.name === MANIFEST_NAME)) {
      let previous;
      try {
        previous = download(repo, pointer, path.join(work, "pointer")).version;
      } catch (error) {
        previous = `unreadable (${error.message})`;
      }
      log(`replace: ${MANIFEST_NAME} on ${pointer}, version ${previous} -> ${version}`);
    } else {
      log(`upload: ${MANIFEST_NAME} to ${pointer}, version ${version}`);
    }
    commands.push(["release", "upload", pointer, manifest.file, "--repo", repo, "--clobber"]);
    for (const args of commands) {
      if (dryRun) log(`dry run, not run: gh ${args.map(quote).join(" ")}`);
      else gh(args);
    }
    log(dryRun ? "dry run: nothing was written" : `done: ${pointer} carries version ${version}`);
    return { version, pointer, created: !current };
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
    console.error(`update-pointer: ${error.message}`);
    process.exit(1);
  }
}
