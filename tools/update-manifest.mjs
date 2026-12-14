#!/usr/bin/env node
// Signs a release manifest from the `<prefix>.update.json` fragments left by tools/package.mjs.
// Run on a trusted machine with the Tauri signer and a maintainer-controlled signing key
// (docs/updates.md#the-release-manifest):
//   node tools/update-manifest.mjs --tag <release tag> --update-pubkey <file> [--prerelease]
//                                  [--base-url <url>] [--out <file>] [--sources <owner/name>,...]
//                                  <prefix>.update.json...
// or, to make an earlier release of a channel its current one again (docs/updates.md#withdrawing-a-release):
//   node tools/update-manifest.mjs --withdraw --tag <release tag> --update-pubkey <file> [--out <file>]
//                                  [--sources <owner/name>,...]
//
// The tool reads, with `gh` (tools/update-github.mjs), every manifest of the channel that verifies
// with the update public key in the repositories the program reads (--sources, default both): on
// their pointer releases and on their `tauri-next-*` releases, drafts included. The release
// sequence is one more than the highest of them, so a manifest uploaded to its release right
// after signing holds its sequence. A release is signed once: the tool refuses a tag whose release
// already carries a manifest signed for it, and a version that is not newer than every one signed
// for the channel. --withdraw signs the manifest already on the tag's release again, unchanged
// but for the new sequence and date, so the channel's newest decision goes back to that release;
// its version must be older than the one the channel's pointers carry.

import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { tagVersion } from "./release-version.mjs";
import {
  MANIFEST_NAME, MANIFEST_PURPOSE, MAX_MANIFEST_BYTES, compareVersions, envelopeText, isObject, openManifest, packageFileProblem, publicKey,
  validatePayload, webUrl,
} from "./update-manifest-format.mjs";
import { SOURCES, decisions, latest, pointerOf, readPointer, releaseManifests } from "./update-github.mjs";

const REPOSITORY = "https://github.com/qiyi71w/lizzieyzy-desktop";
const TAURI_CLI = fileURLToPath(new URL("../node_modules/@tauri-apps/cli/tauri.js", import.meta.url));

function optionsFrom(argv) {
  const options = { prerelease: false, withdraw: false, out: MANIFEST_NAME, fragments: [] };
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i];
    if (arg === "--prerelease" || arg === "--withdraw") options[arg.slice(2)] = true;
    else if (["--tag", "--base-url", "--out", "--sources", "--update-pubkey"].includes(arg)) {
      const value = argv[++i];
      if (!value || value.startsWith("--")) throw new Error(`${arg} needs a value`);
      options[arg.slice(2)] = value;
    } else {
      if (arg.startsWith("--")) throw new Error(`unknown argument ${arg}`);
      options.fragments.push(arg);
    }
  }
  return options;
}

function checkSigningKey() {
  if (!process.env.TAURI_SIGNING_PRIVATE_KEY_PATH && !process.env.TAURI_SIGNING_PRIVATE_KEY) {
    throw new Error("set TAURI_SIGNING_PRIVATE_KEY_PATH or TAURI_SIGNING_PRIVATE_KEY to sign the manifest");
  }
}

function signedPayload(payload) {
  checkSigningKey();
  const work = fs.mkdtempSync(path.join(os.tmpdir(), "update-manifest-"));
  try {
    const file = path.join(work, "manifest-payload.json");
    fs.writeFileSync(file, payload);
    const run = spawnSync(process.execPath, [TAURI_CLI, "signer", "sign", "--app-version", MANIFEST_PURPOSE, file], {
      stdio: "ignore",
    });
    if (run.error) throw run.error;
    if (run.status !== 0) throw new Error("Tauri signer failed; check the CLI installation, signing key and password");
    return fs.readFileSync(`${file}.sig`, "utf8").trim();
  } finally {
    fs.rmSync(work, { recursive: true, force: true });
  }
}

/** The platforms of `options.fragments` for release `version`, at `options["base-url"]` or the
 *  release's GitHub download address. */
function platformsFrom(options, version) {
  if (options.fragments.length === 0) throw new Error("no <prefix>.update.json given");
  const base = (options["base-url"] ?? `${REPOSITORY}/releases/download/${options.tag}`).replace(/\/+$/, "");
  if (!webUrl(base) || /[?#]/.test(base)) throw new Error("--base-url must be a web address without a query or fragment");
  const platforms = {};
  for (const fragment of options.fragments) {
    const entry = JSON.parse(fs.readFileSync(fragment, "utf8"));
    if (entry?.version !== version) throw new Error(`${path.basename(fragment)} must be version ${version}`);
    if (!isObject(entry.platforms)) throw new Error(`${path.basename(fragment)} has no platforms`);
    for (const [key, item] of Object.entries(entry.platforms)) {
      const file = item?.file;
      const problem = packageFileProblem(key, version, file);
      if (problem) throw new Error(problem);
      if (Object.hasOwn(platforms, key)) throw new Error(`${key} appears twice`);
      platforms[key] = { url: `${base}/${encodeURIComponent(file)}`, signature: item.signature,
        size: item.size, mirrors: item.mirrors };
    }
  }
  return platforms;
}

function generate(options) {
  const { tag, withdraw } = options;
  const version = tag && tagVersion(tag);
  if (!version) throw new Error("--tag must be a release tag (tauri-next-YYYY-MM-DD.N)");
  if (withdraw && (options.fragments.length > 0 || options.prerelease || options["base-url"])) {
    throw new Error("--withdraw signs the manifest of the tag's release again: it takes no fragments, --prerelease or --base-url");
  }
  const platforms = withdraw ? null : platformsFrom(options, version);
  if (!withdraw) validatePayload({ version, sequence: 1, prerelease: options.prerelease, platforms });
  checkSigningKey();
  if (!options["update-pubkey"]) throw new Error("--update-pubkey <file> is needed to read the channel's current release");
  let key;
  try {
    key = publicKey(fs.readFileSync(options["update-pubkey"], "utf8"));
  } catch (error) {
    throw new Error(`the update public key ${options["update-pubkey"]} ${error.message}`);
  }
  const sources = options.sources ? options.sources.split(",") : SOURCES;
  const work = fs.mkdtempSync(path.join(os.tmpdir(), "update-manifest-"));
  try {
    // Every signed manifest: on the releases (the ones of this tag among them) and on the pointers.
    const signedReleases = releaseManifests(sources, key, path.join(work, "releases"));
    const signed = signedReleases.filter((item) => item.tag === tag && item.manifest.version === version)
      .sort((a, b) => b.manifest.sequence - a.manifest.sequence);
    if (!withdraw && signed.length > 0) {
      throw new Error(`${signed[0].where} already carries its signed manifest #${signed[0].manifest.sequence}: publish `
        + "that one, or delete it from the release to sign the release again");
    }
    if (withdraw && signed.length === 0) {
      throw new Error(`no release ${tag} in ${sources.join(" or ")} carries a signed manifest of version ${version} to withdraw to`);
    }
    const base = withdraw ? signed[0].manifest
      : { prerelease: options.prerelease, notesUrl: `${REPOSITORY}/releases/tag/${tag}`, platforms };
    for (const [key, { url }] of withdraw ? Object.entries(base.platforms) : []) {
      const problem = packageFileProblem(key, version, decodeURIComponent(new URL(url).pathname.split("/").pop()));
      if (problem) throw new Error(`${signed[0].where}: ${problem}`);
    }
    const pointer = pointerOf(base.prerelease);
    const published = decisions(sources.flatMap((repo, i) => {
      const found = readPointer(repo, pointer, key, path.join(work, `pointer-${i}`));
      return [found?.current, found?.previous];
    }), base.prerelease);
    // The channel's decision on the pointers; two of one sequence stop everything.
    const head = latest(published);
    const known = [...published, ...decisions(signedReleases, base.prerelease)];
    const newest = known.reduce((top, item) => (!top || item.manifest.sequence > top.manifest.sequence ? item : top), null);
    const carries = (item) => `${item.where} carries version ${item.manifest.version} (#${item.manifest.sequence})`;
    if (withdraw) {
      if (!head) throw new Error(`no ${pointer} carries a release of this channel yet: there is nothing to withdraw`);
      const order = compareVersions(version, head.manifest.version);
      if (order === 0) throw new Error(`${carries(head)}: it is already the current release`);
      if (order !== -1) {
        throw new Error(`${version} is not older than ${head.manifest.version}, which ${head.where} carries `
          + `(#${head.manifest.sequence}): a withdrawal goes back to an earlier release; publish a newer release instead`);
      }
    } else {
      const highest = known.reduce((top, item) => (!top || compareVersions(item.manifest.version, top.manifest.version) > 0 ? item : top), null);
      const order = highest && compareVersions(version, highest.manifest.version);
      if (order === 0) throw new Error(`${carries(highest)}: run the pointer step for ${tag} instead of signing it again`);
      if (highest && order !== 1) {
        throw new Error(`${carries(highest)}, newer than ${version}: a release is signed once and only newer releases follow; `
          + `to make ${tag} the current release again, use --withdraw`);
      }
    }
    const manifest = {
      version,
      sequence: (newest?.manifest.sequence ?? 0) + 1,
      prerelease: base.prerelease,
      pub_date: new Date().toISOString().replace(/\.\d+Z$/, "Z"),
      notesUrl: base.notesUrl,
      platforms: base.platforms,
    };
    validatePayload(manifest);
    const payload = JSON.stringify(manifest);
    const envelope = envelopeText(payload, signedPayload(payload));
    try {
      openManifest(Buffer.from(envelope), key);
    } catch (error) {
      throw new Error(`the signed manifest ${error.message} with ${options["update-pubkey"]}: sign with the key it belongs to`);
    }
    if (Buffer.byteLength(envelope) > MAX_MANIFEST_BYTES) throw new Error("manifest is unexpectedly large");
    fs.writeFileSync(options.out, envelope, { flag: "wx" });
    const channel = `${base.prerelease ? "test" : "official"} #${manifest.sequence}`;
    const after = newest ? `after #${newest.manifest.sequence}, version ${newest.manifest.version}` : "the channel's first";
    console.log(`update-manifest: ${version} (${channel}, ${withdraw ? "withdrawing to it " : ""}${after}), `
      + `${Object.keys(manifest.platforms).sort().join(", ")} -> ${options.out}`);
  } finally {
    fs.rmSync(work, { recursive: true, force: true });
  }
}

try {
  generate(optionsFrom(process.argv.slice(2)));
} catch (error) {
  console.error(`update-manifest: ${error.message}`);
  process.exitCode = 1;
}
