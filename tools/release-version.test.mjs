// The release workflow's version and tag check (tools/release-version.mjs).
// Run with: npm test

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { displayVersion, releaseTag, releaseVersion, tagVersion } from "./release-version.mjs";

const SCRIPT = fileURLToPath(new URL("./release-version.mjs", import.meta.url));

/** A checkout whose three manifests carry these versions. */
function checkout(t, { tauri, npm = tauri, cargo = tauri }) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "release-version-"));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  fs.mkdirSync(path.join(root, "src-tauri"));
  fs.writeFileSync(path.join(root, "src-tauri/tauri.conf.json"), JSON.stringify({ productName: "LizzieYzy Next", version: tauri }));
  fs.writeFileSync(path.join(root, "package.json"), JSON.stringify({ name: "lizzieyzy-tauri", version: npm }));
  fs.writeFileSync(
    path.join(root, "src-tauri/Cargo.toml"),
    `[package]\nname = "lizzieyzy-tauri"\nversion = "${cargo}"\nedition.workspace = true\n\n[dependencies]\nsemver = { version = "1" }\n`,
  );
  return root;
}

test("release dates show as their release name; other versions as they are", () => {
  for (const [version, name] of [
    ["2601.5.1", "next-2026-01-05.1"],
    ["2612.20.1", "next-2026-12-20.1"],
    ["2612.31.1", "next-2026-12-31.1"],
    ["2612.31.12", "next-2026-12-31.12"],
    ["2802.29.3", "next-2028-02-29.3"],
  ]) assert.equal(displayVersion(version), name, version);
  for (const version of ["0.1.0", "1.0.0", "2612.20.1-beta.1", "2613.1.1", "2602.30.1", "2702.29.1", "2601.0.1", "2601.5.0", "2601.5.100"]) {
    assert.equal(displayVersion(version), version);
  }
});

test("a release tag gives back its version; any other tag none", () => {
  for (const [tag, version] of [
    ["tauri-next-2026-01-05.1", "2601.5.1"],
    ["tauri-next-2026-12-20.1", "2612.20.1"],
    ["tauri-next-2028-02-29.12", "2802.29.12"],
  ]) {
    assert.equal(tagVersion(tag), version, tag);
    assert.equal(releaseTag(version), tag);
  }
  for (const tag of [
    "tauri-0.1.0", "v2612.20.1", "next-2026-12-20.1", "tauri-stable", "tauri-beta", "tauri-next-2026-12-20.1-x",
    "tauri-next-2026-13-01.1", "tauri-next-2026-02-30.1", "tauri-next-2027-02-29.1", "tauri-next-2026-12-00.1",
    "tauri-next-2026-12-20.0", "tauri-next-2026-12-20.100", "tauri-next-2026-12-20.01", "tauri-next-2000-12-20.1",
  ]) assert.equal(tagVersion(tag), null, tag);
});

test("a tag of tauri- and the display version passes", (t) => {
  for (const [version, display] of [["2601.5.1", "next-2026-01-05.1"], ["2612.20.1", "next-2026-12-20.1"]]) {
    const root = checkout(t, { tauri: version });
    assert.deepEqual(releaseVersion(root, `tauri-${display}`), { version, display });
    assert.deepEqual(releaseVersion(root), { version, display }, "no tag: a build without a release");
  }
});

test("any other tag fails", (t) => {
  const root = checkout(t, { tauri: "2612.20.1" });
  for (const tag of ["tauri-next-2026-12-20.2", "tauri-next-2026-12-21.1", "next-2026-12-20.1", "v2612.20.1", "tauri-2612.20.1", "tauri-next-2026-12-20.1-x"]) {
    assert.throws(() => releaseVersion(root, tag), /does not match version 2612\.20\.1/, tag);
  }
  const undated = checkout(t, { tauri: "0.1.0" });
  assert.throws(() => releaseVersion(undated, "tauri-next-2026-12-20.1"), /does not match version 0\.1\.0/);
});

test("manifests with another version fail", (t) => {
  assert.throws(() => releaseVersion(checkout(t, { tauri: "2612.20.1", npm: "0.1.0" }), "tauri-next-2026-12-20.1"), /package\.json has version 0\.1\.0/);
  assert.throws(() => releaseVersion(checkout(t, { tauri: "2612.20.1", cargo: "2612.20.2" })), /Cargo\.toml has version 2612\.20\.2/);
});

test("the command prints the workflow outputs and fails on a wrong tag", () => {
  const { version, display } = releaseVersion(path.dirname(path.dirname(SCRIPT)));
  const run = (...args) => spawnSync(process.execPath, [SCRIPT, ...args], { encoding: "utf8" });
  const ok = run("--tag", `tauri-${display}`);
  assert.equal(ok.status, 0, ok.stderr);
  assert.equal(ok.stdout, `version=${version}\ndisplay=${display}\n`);
  const wrong = run("--tag", `v${version}`);
  assert.equal(wrong.status, 1);
  assert.match(wrong.stderr, /^release-version: tag v/);
});
