#!/usr/bin/env node
// The release's version, for .github/workflows/release.yml (docs/development.md#release-workflow).
//
//   node tools/release-version.mjs [--tag <tag>]
//
// Reads the program version from src-tauri/tauri.conf.json, checks that package.json and
// src-tauri/Cargo.toml carry the same version, and prints `version=<YYMM.D.N>` and
// `display=<next-YYYY-MM-DD.N>` lines for $GITHUB_OUTPUT. With --tag, fails unless the tag is a
// release tag `tauri-next-YYYY-MM-DD.N` and that of the version, so an undated version has none.

import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

/** The program's SemVer `YYMM.D.N` as users see it, `next-YYYY-MM-DD.N`; any other version as it is.
 *  The same mapping as lizzie_core::version::display_version. */
export function displayVersion(version) {
  const parts = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/.exec(version);
  if (!parts) return version;
  const [major, day, serial] = parts.slice(1).map(Number);
  const year = 2000 + Math.floor(major / 100);
  const month = major % 100;
  const date = new Date(Date.UTC(year, month - 1, day));
  const valid = major >= 101 && major <= 9912 && serial >= 1 && serial <= 99 && month >= 1 && month <= 12
    && date.getUTCMonth() === month - 1 && date.getUTCDate() === day;
  return valid ? `next-${year}-${String(month).padStart(2, "0")}-${String(day).padStart(2, "0")}.${serial}` : version;
}

/** The release tag of `version`: `tauri-` followed by its display version. */
export function releaseTag(version) {
  return `tauri-${displayVersion(version)}`;
}

/** The version `YYMM.D.N` whose release tag is `tag` (`tauri-next-YYYY-MM-DD.N`), or null when `tag`
 *  is not such a release tag. */
export function tagVersion(tag) {
  const parts = /^tauri-next-(\d{4})-(\d{2})-(\d{2})\.(\d+)$/.exec(tag);
  if (!parts) return null;
  const [year, month, day, serial] = parts.slice(1).map(Number);
  const version = `${(year - 2000) * 100 + month}.${day}.${serial}`;
  return releaseTag(version) === tag ? version : null;
}

/** The version of the checkout at `root` and its display form; throws when the manifests disagree
 *  or, with `tag`, when the tag is not the release tag `tauri-next-YYYY-MM-DD.N` of the version. */
export function releaseVersion(root, tag) {
  const read = (file) => fs.readFileSync(path.join(root, file), "utf8");
  const version = JSON.parse(read("src-tauri/tauri.conf.json")).version;
  const others = {
    "package.json": JSON.parse(read("package.json")).version,
    "src-tauri/Cargo.toml": /^\[package\]$[^[]*?^version\s*=\s*"([^"]*)"/m.exec(read("src-tauri/Cargo.toml"))?.[1],
  };
  for (const [file, other] of Object.entries(others)) {
    if (other !== version) throw new Error(`${file} has version ${other}, src-tauri/tauri.conf.json has ${version}`);
  }
  const display = displayVersion(version);
  if (tag !== undefined) {
    const tagged = tagVersion(tag);
    if (tagged === null) throw new Error(`tag ${tag} is not a release tag (tauri-next-YYYY-MM-DD.N)`);
    if (tagged !== version) {
      throw new Error(`tag ${tag} does not match version ${version}: `
        + (display === version ? "it is not a dated version YYMM.D.N" : `its release tag is ${releaseTag(version)}`));
    }
  }
  return { version, display };
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const argv = process.argv.slice(2);
  let tag;
  if (argv[0] === "--tag" && argv.length === 2) tag = argv[1];
  else if (argv.length > 0) {
    console.error("usage: node tools/release-version.mjs [--tag <tag>]");
    process.exit(2);
  }
  try {
    const { version, display } = releaseVersion(path.join(path.dirname(fileURLToPath(import.meta.url)), ".."), tag);
    console.log(`version=${version}\ndisplay=${display}`);
  } catch (error) {
    console.error(`release-version: ${error.message}`);
    process.exit(1);
  }
}
