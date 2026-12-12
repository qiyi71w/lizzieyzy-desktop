#!/usr/bin/env node
// Copies a published release's update manifest to the pointer release the program reads
// (.github/workflows/update-pointer.yml, docs/updates.md#the-pointer-releases).
//
//   node tools/update-pointer.mjs --tag <release tag> --update-pubkey <file> [--repo <owner/name>]
//                                 [--sources <owner/name>,...] [--dry-run]
//
// The release must be published and carry `lizzieyzy-tauri-update.json`, the signed manifest
// uploaded with its packages. This step has no signing key: it verifies that manifest with the
// update public key (the `.key.pub` file) as the program does, checks that it is byte for byte in
// the form tools/update-manifest.mjs writes, for the tag's version, and that every package it lists
// is on that release at its GitHub address, named for its platform and version, with its size,
// and copies the file unchanged. Its signed channel mark decides the pointer: `tauri-beta` for a
// test release, else `tauri-stable`, in the same repository (--repo, default $GITHUB_REPOSITORY).
//
// Pointers are compared by release sequence, never by version: a newer sequence that withdraws a
// release to an older version replaces the pointer like any other. Before writing, the step reads
// the pointer and the same pointer in the other repositories the program reads (--sources, default
// both of them). It changes nothing and succeeds when the pointer already carries this manifest, or
// when it or another repository's carries a newer sequence (`skip:`). It fails without writing when
// any of them carries this sequence with other content. A manifest there that does not verify
// counts for nothing and is replaced; an upload left unfinished counts as no file. The newest
// decision of the channel the pointer carried stays on it as `lizzieyzy-tauri-update.previous.json`.
// If uploading the new manifest reports an error, the step reads the pointer again: the new one
// arrived after all, or a verified replaced one of this channel is put back and the step fails.
// A missing pointer release is created as a pre-release that is not the latest release. --dry-run
// reads the releases and prints what it would do without writing.
// Output lines that a GitHub runner would read as workflow commands (`::` or `##[`, from a tag, a
// manifest or `gh`) are printed after `> `. Uses the GitHub CLI `gh` (tools/update-github.mjs).

import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { tagVersion } from "./release-version.mjs";
import { MANIFEST_NAME, checkPublishable, packageEnding, publicKey } from "./update-manifest-format.mjs";
import {
  PREVIOUS_NAME, SOURCES, decisions, describe, downloadAsset, examine, gh, latest, pointerOf, readPointer, release, uploaded,
} from "./update-github.mjs";

export { MANIFEST_NAME };
const NOTES = `Pointer release: ${MANIFEST_NAME} here is the update manifest of the newest release of this channel, `
  + "read by LizzieYzy Next's Check for updates. It is replaced on every release; download packages from the release itself.";

/** `text` with every line that a GitHub runner would read as a workflow command (`::name::` or
 *  `##[name]`, after any leading space) prefixed by `> `: tags, `gh` errors and manifest text
 *  come from outside and are printed as they are otherwise. */
function inert(text) {
  return text.replace(/^(\s*)(::|##\[)/gm, "$1> $2");
}

const quote = (arg) => (/^[\w@%+=:,./-]+$/.test(arg) ? arg : `'${arg.replaceAll("'", "'\\''")}'`);

/** Fails unless every package `manifest` lists is at the GitHub address of an asset of release
 *  `tag`, published in one of `repos`, named for its platform and version as tools/package.mjs
 *  names it and of the listed size; `assets` are those of `tag` in `repo`. */
function checkPackages(manifest, tag, repo, repos, assets) {
  const listed = new Map([[repo, uploaded(assets)]]);
  for (const [platform, { url, size }] of Object.entries(manifest.platforms)) {
    const [, owner, at, file] = /^https:\/\/github\.com\/([\w.-]+\/[\w.-]+)\/releases\/download\/([\w.-]+)\/([\w.-]+)$/.exec(url) ?? [];
    if (!owner || !repos.includes(owner)) {
      throw new Error(`${MANIFEST_NAME} on ${tag} lists ${platform} at ${url}, not on a release in ${repos.join(" or ")}`);
    }
    if (at !== tag) throw new Error(`${MANIFEST_NAME} on ${tag} lists ${platform} on release ${at}`);
    const ending = packageEnding(platform, manifest.version);
    if (!ending || !file.endsWith(ending)) {
      throw new Error(`${MANIFEST_NAME} on ${tag} lists ${file} for ${platform}, `
        + (ending ? `whose package is named <name>${ending}` : "which is not an update platform"));
    }
    if (!listed.has(owner)) {
      const other = release(owner, tag, "isDraft,assets");
      listed.set(owner, other && !other.isDraft ? uploaded(other.assets) : []);
    }
    const asset = listed.get(owner).find((item) => item.name === file);
    if (!asset) throw new Error(`release ${tag} in ${owner} has no ${file}, the ${platform} package its manifest lists`);
    if (asset.size !== size) throw new Error(`${file} on ${tag} in ${owner} has ${asset.size} bytes; its manifest says ${size}`);
  }
}

/** Copies the manifest of release `tag` to its pointer release; with `dryRun`, only prints.
 *  `pubkeyFile` is the update public key's `.key.pub` file. */
export function updatePointer({ tag, repo, pubkeyFile, sources = SOURCES, dryRun = false, log = (line) => console.log(inert(line)) }) {
  const version = tagVersion(tag);
  if (!version) throw new Error(`${tag} is not a release tag (tauri-next-YYYY-MM-DD.N)`);
  let key;
  try {
    key = publicKey(fs.readFileSync(pubkeyFile, "utf8"));
  } catch (error) {
    throw new Error(`the update public key ${pubkeyFile} ${error.message}`);
  }
  const published = release(repo, tag, "isDraft,assets");
  if (!published) throw new Error(`${repo} has no release ${tag}`);
  if (published.isDraft) throw new Error(`release ${tag} is a draft: publish it first`);
  if (!uploaded(published.assets).some((asset) => asset.name === MANIFEST_NAME)) {
    throw new Error(`release ${tag} has no ${MANIFEST_NAME}: upload the manifest written for it first`);
  }
  const work = fs.mkdtempSync(path.join(os.tmpdir(), "update-pointer-"));
  try {
    const found = examine(downloadAsset(repo, tag, MANIFEST_NAME, path.join(work, "release")), key, `${repo} ${tag}`);
    if (!found.manifest) throw new Error(`${MANIFEST_NAME} on ${tag} ${found.invalid}`);
    const { manifest } = found;
    try {
      checkPublishable(found.bytes, manifest);
    } catch (error) {
      throw new Error(`${MANIFEST_NAME} on ${tag} ${error.message}`);
    }
    if (manifest.version !== version) {
      throw new Error(`${MANIFEST_NAME} on ${tag} is for version ${manifest.version}, not ${version}`);
    }
    checkPackages(manifest, tag, repo, [...new Set([repo, ...sources])], published.assets);
    const pointer = pointerOf(manifest.prerelease);
    const decision = (item) => `#${item.manifest.sequence} (version ${item.manifest.version})`;
    log(`release: ${repo} ${tag}, version ${version}, ${manifest.prerelease ? "test release" : "release"} #${manifest.sequence}`);
    log(`target: ${repo} ${pointer}`);
    const here = readPointer(repo, pointer, key, path.join(work, "pointer"));
    const others = sources.filter((other) => other !== repo).map((other, i) => [other, readPointer(other, pointer, key, path.join(work, `other-${i}`))]);
    for (const [where, seen] of [[repo, here], ...others]) {
      if (!seen) log(`found: ${where} ${pointer}: no release`);
      else for (const item of [seen.current, seen.previous].filter(Boolean)) log(`found: ${describe(item.where, item)}`);
      if (seen && !seen.current) log(`found: ${describe(`${where} ${pointer}`, null)}`);
    }
    const mine = decisions([here?.current, here?.previous], manifest.prerelease);
    const theirs = decisions(others.flatMap(([, seen]) => [seen?.current, seen?.previous]), manifest.prerelease);
    try {
      latest([found, ...mine, ...theirs]);
    } catch (error) {
      throw new Error(`${error.message}. Nothing was written. To publish this release, sign it again, which takes the `
        + "next sequence: a withdrawal with tools/update-manifest.mjs --withdraw (its manifest stays on the release), any "
        + "other release with tools/update-manifest.mjs after deleting its manifest from the release; then upload the new file");
    }
    const newer = [latest(mine), latest(theirs)].find((item) => item && item.manifest.sequence > manifest.sequence);
    if (newer) {
      log(`skip: ${newer.where} already carries ${decision(newer)}, newer than #${manifest.sequence}; ${repo} ${pointer} is left as it is`);
      log(dryRun ? "dry run: nothing was written" : "done: nothing was written");
      return { version, sequence: manifest.sequence, pointer, created: false, written: false };
    }
    if (here?.current?.bytes.equals(found.bytes)) {
      log(`unchanged: ${repo} ${pointer} already carries this manifest, ${decision(found)}`);
      log(dryRun ? "dry run: nothing was written" : "done: nothing was written");
      return { version, sequence: manifest.sequence, pointer, created: false, written: false };
    }
    const upload = (file) => ["release", "upload", pointer, file, "--repo", repo, "--clobber"];
    const commands = [];
    if (!here) {
      log(`create: release ${pointer} (pre-release, not latest)`);
      commands.push(["release", "create", pointer, "--repo", repo, "--prerelease", "--latest=false",
        "--title", pointer, "--notes", NOTES]);
    }
    const replaced = here?.current;
    // The newest decision on this pointer stays kept as the previous one: a decision of this
    // channel being replaced is kept unless the kept one is already newer. Anything else there
    // counts for nothing.
    const newestHere = latest(mine);
    const keep = replaced !== undefined && replaced === newestHere;
    if (keep) {
      const kept = path.join(work, "kept", PREVIOUS_NAME);
      fs.mkdirSync(path.dirname(kept));
      fs.writeFileSync(kept, replaced.bytes);
      log(`keep: ${decision(replaced)} as ${PREVIOUS_NAME} on ${pointer}`);
      commands.push(upload(kept));
    }
    if (replaced) {
      const was = mine.includes(replaced) ? decision(replaced)
        : replaced.manifest ? `${decision(replaced)} of the other channel` : `unusable (it ${replaced.invalid})`;
      log(`replace: ${MANIFEST_NAME} on ${pointer}, ${was} -> ${decision(found)}`);
    } else {
      log(`upload: ${MANIFEST_NAME} to ${pointer}, ${decision(found)}`);
    }
    commands.push(upload(found.file));
    const done = () => {
      log(dryRun ? "dry run: nothing was written" : `done: ${pointer} carries ${decision(found)}`);
      return { version, sequence: manifest.sequence, pointer, created: !here, written: !dryRun };
    };
    for (const args of commands) {
      if (dryRun) {
        log(`dry run, not run: gh ${args.map(quote).join(" ")}`);
        continue;
      }
      try {
        gh(args);
      } catch (error) {
        if (args[3] !== found.file) {
          throw new Error(`${error.message}\n${MANIFEST_NAME} on ${pointer} was not changed: run this step again`);
        }
        // --clobber deletes the asset before uploading. Whether the new one arrived is read back
        // rather than assumed: a lost response can follow a stored upload.
        let now;
        try {
          now = readPointer(repo, pointer, key, path.join(work, "after"))?.current;
        } catch (readError) {
          throw new Error(`${error.message}\nreading ${pointer} again failed too, so what it carries now is unknown: `
            + `run this step again (${readError.message})`);
        }
        if (now?.bytes.equals(found.bytes)) {
          log(`note: the upload reported an error, but ${pointer} carries this manifest: ${error.message}`);
          return done();
        }
        if (now && replaced && now.bytes.equals(replaced.bytes)) {
          throw new Error(`${error.message}\n${MANIFEST_NAME} on ${pointer} was not changed: run this step again`);
        }
        if (now) {
          throw new Error(`${error.message}\n${pointer} now carries ${now.manifest ? decision(now) : "another file"}, `
            + "which this step does not replace now: run this step again");
        }
        // Put back only what counted: a verified manifest of this channel.
        if (!mine.includes(replaced)) {
          throw new Error(`${error.message}\n${pointer} has no manifest until this step runs again`
            + (replaced ? "; what it had was not a verified manifest of this channel, so it is not put back" : ""));
        }
        try {
          gh(upload(replaced.file));
        } catch (restoreError) {
          throw new Error(`${error.message}\nputting the replaced ${MANIFEST_NAME} back on ${pointer} also failed, so ${pointer} `
            + `has no manifest until this step runs again; ${PREVIOUS_NAME} on it keeps ${decision(newestHere)}, so no older `
            + `release can take its place: ${restoreError.message}`);
        }
        throw new Error(`${error.message}\nthe replaced ${MANIFEST_NAME} was put back on ${pointer}: run this step again`);
      }
    }
    return done();
  } finally {
    fs.rmSync(work, { recursive: true, force: true });
  }
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const usage = "usage: node tools/update-pointer.mjs --tag <release tag> --update-pubkey <file> [--repo <owner/name>] "
    + "[--sources <owner/name>,...] [--dry-run]";
  const options = { repo: process.env.GITHUB_REPOSITORY, dryRun: false };
  const argv = process.argv.slice(2);
  for (let i = 0; i < argv.length; i++) {
    if (argv[i] === "--dry-run") options.dryRun = true;
    else if (["--tag", "--repo", "--sources", "--update-pubkey"].includes(argv[i]) && i + 1 < argv.length) {
      options[argv[i].slice(2)] = argv[++i];
    } else {
      console.error(usage);
      process.exit(2);
    }
  }
  if (!options.tag || !options.repo || !options["update-pubkey"]) {
    console.error(usage);
    process.exit(2);
  }
  try {
    updatePointer({
      tag: options.tag,
      repo: options.repo,
      pubkeyFile: options["update-pubkey"],
      sources: options.sources ? options.sources.split(",") : SOURCES,
      dryRun: options.dryRun,
    });
  } catch (error) {
    console.error(inert(`update-pointer: ${error.message}`));
    process.exit(1);
  }
}
