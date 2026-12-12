// The GitHub releases that carry update manifests, read and written with the GitHub CLI `gh`
// (authenticated through GH_TOKEN or `gh auth login`). Shared by tools/update-manifest.mjs and
// tools/update-pointer.mjs (docs/updates.md#publishing-a-release-maintainers).

import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { MANIFEST_NAME, openManifest } from "./update-manifest-format.mjs";

/** The repositories whose pointer releases the program reads (MANIFEST_SOURCES in
 *  crates/lizzie-core/src/update.rs). */
export const SOURCES = ["wimi321/lizzieyzy-next", "qiyi71w/lizzieyzy-desktop"];

/** A pointer release keeps the manifest it last replaced under this name, so the decision it
 *  carried stays known while a failed replacement leaves the pointer without a manifest. */
export const PREVIOUS_NAME = "lizzieyzy-tauri-update.previous.json";

/** The pointer release of a channel: `tauri-beta` for test releases, `tauri-stable` for releases. */
export const pointerOf = (prerelease) => (prerelease ? "tauri-beta" : "tauri-stable");

/** `gh` with `args`; throws with its own error lines when it fails. */
export function gh(args) {
  const run = spawnSync("gh", args, { encoding: "utf8" });
  if (run.error) throw new Error(`gh could not run: ${run.error.message}`);
  if (run.status !== 0) throw new Error(`gh ${args.slice(0, 2).join(" ")} failed: ${run.stderr.trim()}`);
  return run.stdout;
}

/** The release `tag` of `repo` with `fields`, or null when the repository has no such release. */
export function release(repo, tag, fields) {
  const run = spawnSync("gh", ["release", "view", tag, "--repo", repo, "--json", fields], { encoding: "utf8" });
  if (run.error) throw new Error(`gh could not run: ${run.error.message}`);
  if (run.status === 0) return JSON.parse(run.stdout);
  if (/release not found/i.test(run.stderr)) return null;
  throw new Error(`gh release view ${tag} --repo ${repo} failed: ${run.stderr.trim()}`);
}

/** Asset `name` of release `tag` of `repo`, downloaded into the directory `dir`: its file and bytes. */
export function downloadAsset(repo, tag, name, dir) {
  fs.mkdirSync(dir, { recursive: true });
  gh(["release", "download", tag, "--repo", repo, "--pattern", name, "--dir", dir]);
  const file = path.join(dir, name);
  return { file, bytes: fs.readFileSync(file) };
}

/** The downloaded manifest `asset` found at `where`, with its manifest when it verifies with `key`,
 *  otherwise why it is not usable (`invalid`). */
export function examine(asset, key, where) {
  try {
    return { ...asset, where, manifest: openManifest(asset.bytes, key) };
  } catch (error) {
    return { ...asset, where, invalid: error.message };
  }
}

/** One line on what `found` (an examined manifest, or null) is. */
export function describe(where, found) {
  if (!found) return `${where}: no manifest`;
  if (!found.manifest) return `${where}: not usable: it ${found.invalid}`;
  const { sequence, version, prerelease } = found.manifest;
  return `${where}: #${sequence}, version ${version}${prerelease ? ", test release" : ""}`;
}

/** The assets of a release view that are uploaded: a failed upload can leave one that is listed
 *  but cannot be downloaded. */
export const uploaded = (assets) => assets.filter((asset) => (asset.state ?? "uploaded") === "uploaded");

/** The pointer release `pointer` of `repo`, its assets downloaded under `dir`: null when there is
 *  none, else `{ current, previous }`, each an examined manifest or null when absent; `previous`
 *  is not read (null) when `withPrevious` is false. */
export function readPointer(repo, pointer, key, dir, { withPrevious = true } = {}) {
  const found = release(repo, pointer, "assets");
  if (!found) return null;
  const assets = uploaded(found.assets);
  const read = (name, where) => (assets.some((asset) => asset.name === name)
    ? examine(downloadAsset(repo, pointer, name, path.join(dir, name)), key, where)
    : null);
  return {
    current: read(MANIFEST_NAME, `${repo} ${pointer}`),
    previous: withPrevious ? read(PREVIOUS_NAME, `${repo} ${pointer} (previous)`) : null,
  };
}

/** Every manifest that verifies with `key` on a release `tauri-next-*` of `repos`, drafts
 *  included, downloaded under `dir`; each also names its `tag`. A manifest is uploaded to its
 *  release right after signing, so these are all the decisions signed so far. Every release is
 *  listed, page by page; GitHub lists drafts only to accounts with push access, so a repository
 *  without it fails rather than give an incomplete history. */
export function releaseManifests(repos, key, dir) {
  const found = [];
  let read = 0;
  for (const repo of repos) {
    if (gh(["api", `repos/${repo}`, "--jq", ".permissions.push"]).trim() !== "true") {
      throw new Error(`the GitHub account in use has no push access to ${repo}, so it cannot see the draft releases there `
        + "that may hold a signed manifest: sign with an account or GH_TOKEN that has push access to every repository read");
    }
    const tags = gh(["api", "--paginate", `repos/${repo}/releases?per_page=100`, "--jq", ".[].tag_name"]).split("\n");
    for (const tag of tags) {
      if (!tag.startsWith("tauri-next-")) continue;
      const view = release(repo, tag, "assets");
      if (!view || !uploaded(view.assets).some((asset) => asset.name === MANIFEST_NAME)) continue;
      const item = examine(downloadAsset(repo, tag, MANIFEST_NAME, path.join(dir, String(read++))), key, `release ${tag} in ${repo}`);
      if (item.manifest) found.push({ ...item, tag });
    }
  }
  return found;
}

/** The verified manifests of the channel `prerelease` among `found` (examined manifests or null). */
export function decisions(found, prerelease) {
  return found.filter((item) => item?.manifest && item.manifest.prerelease === prerelease);
}

/** The decision of `list` with the highest sequence, or null; throws when two of them have the same
 *  sequence and different content, which is never published. */
export function latest(list) {
  let top = null;
  for (const [i, item] of list.entries()) {
    const other = list.slice(i + 1).find((o) => o.manifest.sequence === item.manifest.sequence && !o.bytes.equals(item.bytes));
    if (other) {
      throw new Error(`${item.where} and ${other.where} carry release sequence #${item.manifest.sequence} with different `
        + "content; one sequence must stay one signed manifest");
    }
    if (!top || item.manifest.sequence > top.manifest.sequence) top = item;
  }
  return top;
}
