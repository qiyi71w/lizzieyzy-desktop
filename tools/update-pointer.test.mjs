// The pointer step (tools/update-pointer.mjs) against a stand-in `gh` that keeps the releases of
// one repository in a JSON file.
// Run with: npm test

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";

const SCRIPT = fileURLToPath(new URL("./update-pointer.mjs", import.meta.url));
const MANIFEST = "lizzieyzy-tauri-update.json";
const REPO = "owner/lizzieyzy-desktop";

// `gh release view|download|create|upload` on the releases of $FAKE_GH_STATE; every call is kept.
// `upload --clobber` deletes an asset of the same name before uploading, as the gh manual says
// ("Delete and re-upload existing assets of the same name"); each of the next `failUploads`
// uploads fails after that deletion, as a network error during the transfer would.
// It runs as the script of `node fake-gh.cjs <args>`, or preloaded into a Node named gh.exe
// (`gh.exe <args>`, whose first argument Node has taken for the script path); preloaded into any
// other Node it does nothing.
const FAKE_GH = `const fs = require("fs"), path = require("path");
const preloaded = path.basename(process.execPath).toLowerCase() === "gh.exe";
if (require.main === module || preloaded) {
  const file = process.env.FAKE_GH_STATE;
  const state = JSON.parse(fs.readFileSync(file, "utf8"));
  const args = preloaded ? [path.basename(process.argv[1]), ...process.argv.slice(2)] : process.argv.slice(2);
  state.calls.push(args);
  const save = () => fs.writeFileSync(file, JSON.stringify(state));
  const option = (name) => args[args.indexOf(name) + 1];
  const fail = (message) => { save(); fs.writeSync(2, message + "\\n"); process.exit(1); };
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
    fs.writeSync(1, JSON.stringify(view));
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
  process.exit(0);
}
`;

// The stand-in is the only `gh` the step can find: its PATH holds just the stand-in's directory.
// Elsewhere `gh` is a shell script running FAKE_GH with this Node. Windows starts only .exe and
// .com files without a shell, so there `gh.exe` is this Node under that name, loading FAKE_GH
// through NODE_OPTIONS.
const STAND_IN = fs.mkdtempSync(path.join(os.tmpdir(), "update-pointer-gh-"));
after(() => fs.rmSync(STAND_IN, { recursive: true, force: true }));
const BIN = path.join(STAND_IN, "bin");
fs.mkdirSync(BIN);
const FAKE_GH_FILE = path.join(STAND_IN, "fake-gh.cjs");
fs.writeFileSync(FAKE_GH_FILE, FAKE_GH);
const GH_ENV = {};
if (process.platform === "win32") {
  const exe = path.join(BIN, "gh.exe");
  try {
    fs.linkSync(process.execPath, exe);
  } catch {
    fs.copyFileSync(process.execPath, exe);
  }
  // NODE_OPTIONS reads backslashes in double quotes as escapes, as JSON writes them.
  GH_ENV.NODE_OPTIONS = `--require ${JSON.stringify(FAKE_GH_FILE)}`;
} else {
  const sh = (arg) => `'${arg.replaceAll("'", "'\\''")}'`;
  fs.writeFileSync(path.join(BIN, "gh"), `#!/bin/sh\nexec ${sh(process.execPath)} ${sh(FAKE_GH_FILE)} "$@"\n`, { mode: 0o755 });
}

// Structurally valid fixture for the pointer's shape checks. Discovery tests use real signatures.
const PACKAGE_SIGNATURE = Buffer.from([
  "untrusted comment: fixture",
  Buffer.concat([Buffer.from("ED"), Buffer.alloc(72)]).toString("base64"),
  "trusted comment: version:2612.20.1",
  Buffer.alloc(64).toString("base64"),
].join("\n")).toString("base64");

function manifest(version, prerelease) {
  const platforms = { "linux-x86_64-appimage": { url: "https://example.test/a.AppImage", signature: PACKAGE_SIGNATURE, size: 1 } };
  return signedShape({ version, prerelease, sequence: 42, platforms });
}

// The pointer step copies the exact signed artifact; the client's cryptographic checks use real keys.
const signedShape = (payload) => JSON.stringify({ payload: JSON.stringify(payload), signature: "c2ln" });

/** A repository with `releases` ({ tag: { isDraft, isPrerelease, assets: { name: text } } }) whose
 *  next `failUploads` uploads fail. */
function repository(t, releases, failUploads = 0) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "update-pointer-test-"));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const state = path.join(dir, "state.json");
  fs.writeFileSync(state, JSON.stringify({ releases, calls: [], failUploads }));
  return {
    run(...args) {
      // Windows keeps PATH under any letter case: every spelling goes.
      const env = Object.fromEntries(Object.entries(process.env).filter(([name]) =>
        !["PATH", "NODE_OPTIONS", "GITHUB_REPOSITORY"].includes(name.toUpperCase())));
      Object.assign(env, { PATH: BIN, FAKE_GH_STATE: state }, GH_ENV);
      return spawnSync(process.execPath, [SCRIPT, ...args], { cwd: dir, encoding: "utf8", env });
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

test("run after migration preserves a newer legacy pointer and accepts a same or newer signed release", (t) => {
  const version = "2612.20.2";
  const { platforms } = JSON.parse(JSON.parse(manifest(version, false)).payload);
  platforms["linux-x86_64-appimage"].signature = "c2ln";
  const legacy = JSON.stringify({ version: `v${version}`, platforms });
  const releases = () => ({
    "tauri-next-2026-12-20.1": { isDraft: false, assets: { [MANIFEST]: manifest("2612.20.1", false) } },
    "tauri-next-2026-12-20.2": { isDraft: false, assets: { [MANIFEST]: manifest(version, false) } },
    "tauri-next-2026-12-21.1": { isDraft: false, assets: { [MANIFEST]: manifest("2612.21.1", false) } },
    "tauri-stable": { isDraft: false, isPrerelease: true, assets: { [MANIFEST]: legacy } },
  });
  const older = repository(t, releases());
  const skipped = older.run("--tag", "tauri-next-2026-12-20.1", "--repo", REPO);
  assert.equal(skipped.status, 0, skipped.stderr);
  assert.match(skipped.stdout, /^skip: tauri-stable already carries version 2612\.20\.2/m);
  assert.deepEqual(writes(older.state().calls), []);
  assert.equal(older.state().releases["tauri-stable"].assets[MANIFEST], legacy);
  for (const tag of ["tauri-next-2026-12-20.2", "tauri-next-2026-12-21.1"]) {
    const repo = repository(t, releases());
    const updated = repo.run("--tag", tag, "--repo", REPO);
    assert.equal(updated.status, 0, updated.stderr);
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

test("a manifest on the pointer without usable platforms is replaced", (t) => {
  const tag = "tauri-next-2026-12-20.1";
  const repo = repository(t, {
    [tag]: { isDraft: false, assets: { [MANIFEST]: manifest("2612.20.1", false) } },
    "tauri-stable": { isDraft: false, isPrerelease: true, assets: { [MANIFEST]: signedShape({ version: "2612.21.1", prerelease: false, sequence: 42 }) } },
  });
  const run = repo.run("--tag", tag, "--repo", REPO);
  assert.equal(run.status, 0, run.stderr);
  assert.match(run.stdout, /^replace: lizzieyzy-tauri-update\.json on tauri-stable, version unreadable \(.*has no platforms\) -> 2612\.20\.1$/m);
  assert.equal(repo.state().releases["tauri-stable"].assets[MANIFEST], manifest("2612.20.1", false));
});

test("text from the tag or a manifest never reaches the output as a workflow command", (t) => {
  const commands = (output) => output.split(/\r\n|\r|\n/).filter((line) => /^\s*(::|##\[)/.test(line));
  const repo = repository(t, {});
  const tag = repo.run("--tag", "x\n::error::from the tag\r##[error]again", "--repo", REPO);
  assert.equal(tag.status, 1);
  assert.deepEqual(commands(tag.stderr), [], tag.stderr);
  assert.match(tag.stderr, /^> ::error::from the tag$/m);

  const release = "tauri-next-2026-12-20.1";
  const injected = (version) => signedShape({ ...JSON.parse(JSON.parse(manifest("2612.20.1", false)).payload), version });
  const wrong = repository(t, { [release]: { isDraft: false, assets: { [MANIFEST]: injected("2612.20.1\n  ::warning::from the manifest") } } });
  const failed = wrong.run("--tag", release, "--repo", REPO);
  assert.equal(failed.status, 1);
  assert.deepEqual(commands(failed.stderr), [], failed.stderr);
  assert.match(failed.stderr, /^ {2}> ::warning::from the manifest/m);

  const pointer = repository(t, {
    [release]: { isDraft: false, assets: { [MANIFEST]: manifest("2612.20.1", false) } },
    "tauri-stable": { isDraft: false, isPrerelease: true, assets: { [MANIFEST]: injected("1\n::set-env name=X::y") } },
  });
  const replaced = pointer.run("--tag", release, "--repo", REPO, "--dry-run");
  assert.equal(replaced.status, 0, replaced.stderr);
  assert.deepEqual(commands(replaced.stdout), [], replaced.stdout);
  assert.match(replaced.stdout, /^> ::set-env name=X::y -> 2612\.20\.1$/m);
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
    [{ [tag]: { isDraft: false, assets: { [MANIFEST]: JSON.parse(manifest("2612.20.1", false)).payload } } }, /is not a signed manifest envelope/],
    // Platforms the program would refuse the whole manifest for.
    ...[
      [undefined, /has no platforms/],
      [{}, /has no platforms/],
      [{ linux: { url: "https://example.test/a.AppImage", signature: " ", size: 1 } }, /invalid package signature for linux/],
      [{ linux: { url: "file:///a.AppImage", signature: PACKAGE_SIGNATURE, size: 1 } }, /has no valid url for linux/],
      [{ linux: { url: "https://example.test/a.AppImage", signature: PACKAGE_SIGNATURE, size: 0 } }, /has no size for linux/],
      [{ linux: { url: "https://example.test/a.AppImage", signature: PACKAGE_SIGNATURE, size: 1, mirrors: ["ftp://m.test/a"] } }, /has an invalid mirror for linux/],
    ].map(([platforms, error]) => [
      { [tag]: { isDraft: false, assets: { [MANIFEST]: signedShape({ version: "2612.20.1", prerelease: false, sequence: 42, platforms }) } } },
      error,
    ]),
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
