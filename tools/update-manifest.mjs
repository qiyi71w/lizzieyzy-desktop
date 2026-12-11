#!/usr/bin/env node
// Signs a release manifest from the `<prefix>.update.json` fragments left by tools/package.mjs.
// Run offline with the Tauri signer and a maintainer-controlled signing key (docs/updates.md).
//   node tools/update-manifest.mjs --tag <release tag> --sequence <n> [--prerelease]
//                                  [--base-url <url>] [--out <file>] <prefix>.update.json...

import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { tagVersion } from "./release-version.mjs";
import { MANIFEST_NAME, MANIFEST_PURPOSE, MAX_MANIFEST_BYTES, isObject, validatePayload, webUrl } from "./update-manifest-format.mjs";

const REPOSITORY = "https://github.com/qiyi71w/lizzieyzy-desktop";
const TAURI_CLI = fileURLToPath(new URL("../node_modules/@tauri-apps/cli/tauri.js", import.meta.url));
const PACKAGE_SUFFIX = new Map([
  ["windows-x86_64-nsis", "-setup.exe"],
  ["windows-x86_64-zip", "-portable.zip"],
  ["darwin-aarch64-app", ".app.tar.gz"],
  ["darwin-x86_64-app", ".app.tar.gz"],
  ["linux-x86_64-appimage", ".AppImage"],
  ["linux-x86_64-deb", ".deb"],
]);

function optionsFrom(argv) {
  const options = { prerelease: false, out: MANIFEST_NAME, fragments: [] };
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i];
    if (arg === "--prerelease") options.prerelease = true;
    else if (["--tag", "--sequence", "--base-url", "--out"].includes(arg)) {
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

function signedPayload(payload) {
  if (!process.env.TAURI_SIGNING_PRIVATE_KEY_PATH && !process.env.TAURI_SIGNING_PRIVATE_KEY) {
    throw new Error("set TAURI_SIGNING_PRIVATE_KEY_PATH or TAURI_SIGNING_PRIVATE_KEY to sign the manifest");
  }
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

function generate(options) {
  const version = options.tag && tagVersion(options.tag);
  if (!version) throw new Error("--tag must be a release tag (tauri-next-YYYY-MM-DD.N)");
  if (options.fragments.length === 0) throw new Error("no <prefix>.update.json given");
  const base = (options["base-url"] ?? `${REPOSITORY}/releases/download/${options.tag}`).replace(/\/+$/, "");
  if (!webUrl(base) || /[?#]/.test(base)) throw new Error("--base-url must be a web address without a query or fragment");
  const platforms = {};
  for (const fragment of options.fragments) {
    const entry = JSON.parse(fs.readFileSync(fragment, "utf8"));
    if (entry?.version !== version) throw new Error(`${path.basename(fragment)} must be version ${version}`);
    if (!isObject(entry.platforms)) throw new Error(`${path.basename(fragment)} has no platforms`);
    for (const [key, item] of Object.entries(entry.platforms)) {
      const suffix = PACKAGE_SUFFIX.get(key);
      if (!suffix) throw new Error(`unknown update platform ${key}`);
      const file = item?.file;
      if (typeof file !== "string" || !/^[a-z\d][\w.-]*$/i.test(file) || !file.endsWith(suffix)) {
        throw new Error(`${key} requires a ${suffix} package file name`);
      }
      if (Object.hasOwn(platforms, key)) throw new Error(`${key} appears twice`);
      platforms[key] = { url: `${base}/${encodeURIComponent(file)}`, signature: item.signature,
        size: item.size, mirrors: item.mirrors };
    }
  }
  const manifest = {
    version,
    sequence: /^[1-9][0-9]*$/.test(options.sequence ?? "") ? Number(options.sequence) : NaN,
    prerelease: options.prerelease,
    pub_date: new Date().toISOString().replace(/\.\d+Z$/, "Z"),
    notesUrl: `${REPOSITORY}/releases/tag/${options.tag}`,
    platforms,
  };
  validatePayload(manifest);
  const payload = JSON.stringify(manifest);
  const signature = signedPayload(payload);
  const envelope = JSON.stringify({ payload, signature }, null, 2) + "\n";
  if (Buffer.byteLength(envelope) > MAX_MANIFEST_BYTES) throw new Error("manifest is unexpectedly large");
  fs.writeFileSync(options.out, envelope, { flag: "wx" });
  console.log(`update-manifest: ${version} (${options.prerelease ? "test" : "official"} #${manifest.sequence}), ${Object.keys(platforms).sort().join(", ")} -> ${options.out}`);
}

try {
  generate(optionsFrom(process.argv.slice(2)));
} catch (error) {
  console.error(`update-manifest: ${error.message}`);
  process.exitCode = 1;
}
