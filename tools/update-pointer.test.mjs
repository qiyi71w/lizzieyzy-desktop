// The pointer step (tools/update-pointer.mjs) against a stand-in `gh` that keeps the releases of
// one repository in a JSON file.
// Run with: npm test

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const SCRIPT = fileURLToPath(new URL("./update-pointer.mjs", import.meta.url));
const MANIFEST = "lizzieyzy-tauri-update.json";
const REPO = "owner/lizzieyzy-desktop";

// `gh release view|download|create|upload` on the releases of $FAKE_GH_STATE; every call is kept.
// `upload --clobber` deletes an asset of the same name before uploading, as the gh manual says
// ("Delete and re-upload existing assets of the same name"); each of the next `failUploads`
// uploads fails after that deletion, as a network error during the transfer would.
const FAKE_GH = `#!/usr/bin/env node
const fs = require("fs"), path = require("path");
const file = process.env.FAKE_GH_STATE;
const state = JSON.parse(fs.readFileSync(file, "utf8"));
const args = process.argv.slice(2);
state.calls.push(args);
const save = () => fs.writeFileSync(file, JSON.stringify(state));
const option = (name) => args[args.indexOf(name) + 1];
const fail = (message) => { save(); process.stderr.write(message + "\\n"); process.exit(1); };
const [, command, tag] = args;
const release = state.releases[tag];
if (command === "create") {
  state.releases[tag] = { isDraft: false, isPrerelease: args.includes("--prerelease"), latest: !args.includes("--latest=false"), assets: {} };
} else if (!release) {
  fail("release not found");
} else if (command === "view") {
  const view = {};
  for (const field of option("--json").split(",")) {
    view[field] = field === "assets" ? Object.keys(release.assets).map((name) => ({ name })) : release[field];
  }
  process.stdout.write(JSON.stringify(view));
} else if (command === "download") {
  const name = option("--pattern");
  if (!(name in release.assets)) fail("no assets match the file pattern");
  fs.writeFileSync(path.join(option("--dir"), name), release.assets[name]);
} else if (command === "upload") {
  const name = path.basename(args[3]);
  if (name in release.assets && !args.includes("--clobber")) fail("asset under the same name already exists");
  delete release.assets[name];
  if (state.failUploads > 0) {
    state.failUploads -= 1;
    fail("HTTP 502: upload failed");
  }
  release.assets[name] = fs.readFileSync(args[3], "utf8");
}
save();
`;

function manifest(version, prerelease) {
  const platforms = { "linux-x86_64-appimage": { url: "https://example.test/a.AppImage", signature: "c2ln", size: 1 } };
  return JSON.stringify({ version, prerelease, platforms });
}

/** A repository with `releases` ({ tag: { isDraft, isPrerelease, assets: { name: text } } }) whose
 *  next `failUploads` uploads fail. */
function repository(t, releases, failUploads = 0) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "update-pointer-test-"));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  fs.mkdirSync(path.join(dir, "bin"));
  fs.writeFileSync(path.join(dir, "bin/gh"), FAKE_GH, { mode: 0o755 });
  const state = path.join(dir, "state.json");
  fs.writeFileSync(state, JSON.stringify({ releases, calls: [], failUploads }));
  return {
    run(...args) {
      const env = { ...process.env, PATH: `${path.join(dir, "bin")}${path.delimiter}${process.env.PATH}`, FAKE_GH_STATE: state };
      delete env.GITHUB_REPOSITORY;
      return spawnSync(process.execPath, [SCRIPT, ...args], { encoding: "utf8", env });
    },
    state: () => JSON.parse(fs.readFileSync(state, "utf8")),
  };
}

const writes = (calls) => calls.filter(([, command]) => command === "create" || command === "upload");

test("a release older than the pointer's leaves the pointer as it is; the same or a newer one replaces it", (t) => {
  const newest = manifest("2612.20.2", false);
  const releases = () => ({
    "tauri-next-2026-12-20.1": { isDraft: false, assets: { [MANIFEST]: manifest("2612.20.1", false) } },
    "tauri-next-2026-12-20.2": { isDraft: false, assets: { [MANIFEST]: newest } },
    "tauri-next-2026-12-21.1": { isDraft: false, assets: { [MANIFEST]: manifest("2612.21.1", false) } },
    "tauri-stable": { isDraft: false, isPrerelease: true, assets: { [MANIFEST]: newest } },
  });
  for (const mode of [[], ["--dry-run"]]) {
    const repo = repository(t, releases());
    const run = repo.run("--tag", "tauri-next-2026-12-20.1", "--repo", REPO, ...mode);
    assert.equal(run.status, 0, run.stderr);
    assert.ok(run.stdout.split("\n").includes(
      "skip: tauri-stable already carries version 2612.20.2, newer than 2612.20.1; it is left as it is"), run.stdout);
    assert.deepEqual(writes(repo.state().calls), []);
    assert.equal(repo.state().releases["tauri-stable"].assets[MANIFEST], newest);
  }
  for (const [tag, version] of [["tauri-next-2026-12-20.2", "2612.20.2"], ["tauri-next-2026-12-21.1", "2612.21.1"]]) {
    const repo = repository(t, releases());
    const run = repo.run("--tag", tag, "--repo", REPO);
    assert.equal(run.status, 0, run.stderr);
    assert.ok(run.stdout.includes(`done: tauri-stable carries version ${version}`), run.stdout);
    assert.equal(repo.state().releases["tauri-stable"].assets[MANIFEST], repo.state().releases[tag].assets[MANIFEST]);
  }
});

test("an unreadable manifest on the pointer is replaced", (t) => {
  const tag = "tauri-next-2026-12-20.1";
  const repo = repository(t, {
    [tag]: { isDraft: false, assets: { [MANIFEST]: manifest("2612.20.1", false) } },
    "tauri-stable": { isDraft: false, isPrerelease: true, assets: { [MANIFEST]: "<html>" } },
  });
  const run = repo.run("--tag", tag, "--repo", REPO);
  assert.equal(run.status, 0, run.stderr);
  assert.match(run.stdout, /^replace: lizzieyzy-tauri-update\.json on tauri-stable, version unreadable \(.*is not JSON.*\) -> 2612\.20\.1$/m);
  assert.equal(repo.state().releases["tauri-stable"].assets[MANIFEST], manifest("2612.20.1", false));
});

test("a failed replacement upload puts the previous manifest back and fails", (t) => {
  const tag = "tauri-next-2026-12-20.2";
  const old = manifest("2612.20.1", true);
  const repo = repository(t, {
    [tag]: { isDraft: false, assets: { [MANIFEST]: manifest("2612.20.2", true) } },
    "tauri-beta": { isDraft: false, isPrerelease: true, assets: { [MANIFEST]: old } },
  }, 1);
  const run = repo.run("--tag", tag, "--repo", REPO);
  assert.equal(run.status, 1);
  assert.match(run.stderr, /HTTP 502: upload failed\nthe previous lizzieyzy-tauri-update\.json was put back on tauri-beta/);
  assert.doesNotMatch(run.stdout, /done:/);
  assert.equal(repo.state().releases["tauri-beta"].assets[MANIFEST], old);

  // When putting it back fails too, the failure says the pointer may have lost its manifest.
  const worse = repository(t, {
    [tag]: { isDraft: false, assets: { [MANIFEST]: manifest("2612.20.2", true) } },
    "tauri-beta": { isDraft: false, isPrerelease: true, assets: { [MANIFEST]: old } },
  }, 2);
  const lost = worse.run("--tag", tag, "--repo", REPO);
  assert.equal(lost.status, 1);
  assert.match(lost.stderr, /also failed, so tauri-beta may have no manifest until this step runs again/);
});

test("a release replaces the manifest on tauri-stable; the dry run only says so", (t) => {
  const tag = "tauri-next-2026-12-20.1";
  const text = manifest("2612.20.1", false);
  const old = manifest("2612.13.1", false);
  const repo = repository(t, {
    [tag]: { isDraft: false, isPrerelease: false, assets: { [MANIFEST]: text, "a.AppImage": "package" } },
    "tauri-stable": { isDraft: false, isPrerelease: true, assets: { [MANIFEST]: old } },
  });
  const dry = repo.run("--tag", tag, "--repo", REPO, "--dry-run");
  assert.equal(dry.status, 0, dry.stderr);
  const lines = dry.stdout.split("\n");
  assert.ok(lines.includes(`target: ${REPO} tauri-stable`), dry.stdout);
  assert.ok(lines.includes(`replace: ${MANIFEST} on tauri-stable, version 2612.13.1 -> 2612.20.1`), dry.stdout);
  assert.match(dry.stdout, /^dry run, not run: gh release upload tauri-stable \S+lizzieyzy-tauri-update\.json --repo owner\/lizzieyzy-desktop --clobber$/m);
  assert.doesNotMatch(dry.stdout, /create/);
  assert.deepEqual(writes(repo.state().calls), []);
  assert.equal(repo.state().releases["tauri-stable"].assets[MANIFEST], old);

  const run = repo.run("--tag", tag, "--repo", REPO);
  assert.equal(run.status, 0, run.stderr);
  const after = repo.state();
  assert.equal(after.releases["tauri-stable"].assets[MANIFEST], text);
  assert.deepEqual(Object.keys(after.releases["tauri-stable"].assets), [MANIFEST], "only the manifest is copied");
  assert.equal(after.releases["tauri-beta"], undefined);
});

test("a test release goes to tauri-beta, created as a pre-release that is not the latest", (t) => {
  const tag = "tauri-next-2026-12-20.2";
  const text = manifest("2612.20.2", true);
  const repo = repository(t, {
    [tag]: { isDraft: false, isPrerelease: true, assets: { [MANIFEST]: text } },
    "tauri-stable": { isDraft: false, isPrerelease: true, assets: { [MANIFEST]: manifest("2612.20.1", false) } },
  });
  const dry = repo.run("--tag", tag, "--repo", REPO, "--dry-run");
  assert.equal(dry.status, 0, dry.stderr);
  const lines = dry.stdout.split("\n");
  for (const line of [
    `target: ${REPO} tauri-beta`,
    "create: release tauri-beta (pre-release, not latest)",
    `upload: ${MANIFEST} to tauri-beta, version 2612.20.2`,
  ]) assert.ok(lines.includes(line), `${line}\n${dry.stdout}`);
  assert.match(dry.stdout, /^dry run, not run: gh release create tauri-beta --repo owner\/lizzieyzy-desktop --prerelease --latest=false /m);
  assert.deepEqual(writes(repo.state().calls), []);
  assert.equal(repo.state().releases["tauri-beta"], undefined);

  const run = repo.run("--tag", tag, "--repo", REPO);
  assert.equal(run.status, 0, run.stderr);
  const beta = repo.state().releases["tauri-beta"];
  assert.deepEqual({ ...beta, assets: Object.keys(beta.assets) }, { isDraft: false, isPrerelease: true, latest: false, assets: [MANIFEST] });
  assert.equal(beta.assets[MANIFEST], text);
  assert.equal(repo.state().releases["tauri-stable"].assets[MANIFEST], manifest("2612.20.1", false));
});

test("a tag that is not a release tag fails before anything is read", (t) => {
  const repo = repository(t, {});
  for (const tag of ["v0.1.0", "tauri-0.1.0", "next-2026-12-20.1", "tauri-next-2026-13-01.1", "tauri-stable"]) {
    const run = repo.run("--tag", tag, "--repo", REPO, "--dry-run");
    assert.equal(run.status, 1, tag);
    assert.match(run.stderr, /is not a release tag/, tag);
  }
  assert.deepEqual(repo.state().calls, []);
});

test("a release that is missing, a draft, without its manifest or with another version's fails without writing", (t) => {
  const tag = "tauri-next-2026-12-20.1";
  for (const [releases, error] of [
    [{}, /has no release tauri-next-2026-12-20\.1/],
    [{ [tag]: { isDraft: true, assets: { [MANIFEST]: manifest("2612.20.1", false) } } }, /is a draft/],
    [{ [tag]: { isDraft: false, assets: { "a.AppImage": "package" } } }, /has no lizzieyzy-tauri-update\.json/],
    [{ [tag]: { isDraft: false, assets: { [MANIFEST]: manifest("2612.20.2", false) } } }, /is for version 2612\.20\.2, not 2612\.20\.1/],
    [{ [tag]: { isDraft: false, assets: { [MANIFEST]: "<html>" } } }, /is not JSON/],
  ]) {
    for (const mode of [["--dry-run"], []]) {
      const repo = repository(t, releases);
      const run = repo.run("--tag", tag, "--repo", REPO, ...mode);
      assert.equal(run.status, 1, `${error} ${mode}`);
      assert.match(run.stderr, error);
      assert.deepEqual(writes(repo.state().calls), []);
    }
  }
});

test("the command needs a tag and a repository", (t) => {
  const repo = repository(t, {});
  assert.equal(repo.run("--tag", "tauri-next-2026-12-20.1").status, 2);
  assert.equal(repo.run("--repo", REPO).status, 2);
});
