// The pointer step (tools/update-pointer.mjs) against a stand-in `gh` that keeps the releases of
// two repositories (tools/update-test-support.mjs).
// Run with: npm test

import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { releaseTag } from "./release-version.mjs";
import { MANIFEST, PACKAGE_SIGNATURE, PREVIOUS, envelope, standIn, testKey, writes } from "./update-test-support.mjs";

const SCRIPT = fileURLToPath(new URL("./update-pointer.mjs", import.meta.url));
const A = "owner/lizzieyzy-desktop";
const B = "other/lizzieyzy-next";
const KEY = testKey();
const PACKAGE = "next-linux-x64.AppImage";
const SIZE = 7;

/** The manifest of release `version` (tag `tag`), sequence `sequence`, signed with `key`; its
 *  package is on the release in `repo`. */
function manifest(version, sequence, { prerelease = false, key = KEY, repo = A, tag = releaseTag(version),
  date = "2026-12-20T00:00:00Z", ...fields } = {}) {
  return envelope(key, {
    version, sequence, prerelease, pub_date: date, notesUrl: `https://github.com/${repo}/releases/tag/${tag}`,
    platforms: { "linux-x86_64-appimage": {
      url: `https://github.com/${repo}/releases/download/${tag}/${PACKAGE}`, signature: PACKAGE_SIGNATURE, size: SIZE } },
    ...fields,
  });
}

/** A published release carrying `text` as its manifest, and the package the manifests list. */
const published = (text) => ({ isDraft: false, assets: { ...(text && { [MANIFEST]: text }), [PACKAGE]: "x".repeat(SIZE) } });
/** A pointer release carrying `current` as its manifest and `previous` as the one it replaced. */
const pointer = (current, previous) => ({ isDraft: false, isPrerelease: true, latest: false,
  assets: { ...(current && { [MANIFEST]: current }), ...(previous && { [PREVIOUS]: previous }) } });

/** The stand-in with `repos`, and `publish(version, options)` running the step for that release. */
function setup(t, repos, failUploads) {
  const gh = standIn(t, repos, failUploads);
  const key = path.join(gh.dir, "update.key.pub");
  fs.writeFileSync(key, KEY.pubkey);
  gh.publish = (version, { repo = A, dryRun = false, args = ["--update-pubkey", key] } = {}) =>
    gh.run(SCRIPT, ["--tag", releaseTag(version), "--repo", repo, "--sources", `${B},${A}`, ...args, ...(dryRun ? ["--dry-run"] : [])]);
  gh.asset = (repo, tag, name = MANIFEST) => gh.state().repos[repo]?.[tag]?.assets[name];
  return gh;
}

const lines = (output) => output.split("\n");

test("a newer release sequence replaces the pointer and keeps the one it replaced; the dry run writes nothing", (t) => {
  const [first, second] = [manifest("2612.20.1", 1), manifest("2612.20.2", 2)];
  const gh = setup(t, { [A]: {
    [releaseTag("2612.20.1")]: published(first), [releaseTag("2612.20.2")]: published(second), "tauri-stable": pointer(first),
  } });
  const before = gh.state().repos;
  const dry = gh.publish("2612.20.2", { dryRun: true });
  assert.equal(dry.status, 0, dry.stderr);
  for (const line of [
    `release: ${A} tauri-next-2026-12-20.2, version 2612.20.2, release #2`,
    `target: ${A} tauri-stable`,
    `found: ${A} tauri-stable: #1, version 2612.20.1`,
    `found: ${B} tauri-stable: no release`,
    `keep: #1 (version 2612.20.1) as ${PREVIOUS} on tauri-stable`,
    `replace: ${MANIFEST} on tauri-stable, #1 (version 2612.20.1) -> #2 (version 2612.20.2)`,
    "dry run: nothing was written",
  ]) assert.ok(lines(dry.stdout).includes(line), `${line}\n${dry.stdout}`);
  assert.match(dry.stdout, /^dry run, not run: gh release upload tauri-stable \S+lizzieyzy-tauri-update\.previous\.json --repo owner\/lizzieyzy-desktop --clobber$/m);
  assert.match(dry.stdout, /^dry run, not run: gh release upload tauri-stable \S+lizzieyzy-tauri-update\.json --repo owner\/lizzieyzy-desktop --clobber$/m);
  assert.deepEqual(writes(gh.state().calls), []);
  assert.deepEqual(gh.state().repos, before);

  const run = gh.publish("2612.20.2");
  assert.equal(run.status, 0, run.stderr);
  assert.ok(lines(run.stdout).includes("done: tauri-stable carries #2 (version 2612.20.2)"), run.stdout);
  assert.equal(gh.asset(A, "tauri-stable"), second);
  assert.equal(gh.asset(A, "tauri-stable", PREVIOUS), first);
  assert.deepEqual(writes(gh.state().calls).map((call) => path.basename(call[3])), [PREVIOUS, MANIFEST]);
});

test("a test release goes to tauri-beta, created as a pre-release that is not the latest; other releases stay as they are", (t) => {
  const stable = manifest("2612.20.1", 7);
  const test = manifest("2612.20.2", 1, { prerelease: true });
  const gh = setup(t, { [A]: {
    // LizzieYzy Next (Java)'s own releases in a repository both programs publish in.
    "next-2026-12-01.1": { isDraft: false, isPrerelease: false, latest: true, assets: { "lizzieyzy-next-windows.zip": "java" } },
    "channel-beta": { isDraft: false, isPrerelease: true, latest: false, assets: { "latest.json": "{\"java\":true}" } },
    [releaseTag("2612.20.1")]: published(stable),
    [releaseTag("2612.20.2")]: { ...published(test), isPrerelease: true },
    "tauri-stable": pointer(stable),
  } });
  const dry = gh.publish("2612.20.2", { dryRun: true });
  assert.equal(dry.status, 0, dry.stderr);
  for (const line of [
    `target: ${A} tauri-beta`,
    `found: ${A} tauri-beta: no release`,
    "create: release tauri-beta (pre-release, not latest)",
    `upload: ${MANIFEST} to tauri-beta, #1 (version 2612.20.2)`,
  ]) assert.ok(lines(dry.stdout).includes(line), `${line}\n${dry.stdout}`);
  assert.match(dry.stdout, /^dry run, not run: gh release create tauri-beta --repo owner\/lizzieyzy-desktop --prerelease --latest=false /m);
  assert.deepEqual(writes(gh.state().calls), []);

  const before = gh.state().repos[A];
  const run = gh.publish("2612.20.2");
  assert.equal(run.status, 0, run.stderr);
  const after = gh.state().repos[A];
  assert.deepEqual(after["tauri-beta"], { isDraft: false, isPrerelease: true, latest: false, assets: { [MANIFEST]: test } });
  const { "tauri-beta": _, ...rest } = after;
  assert.deepEqual(rest, before, "tauri-stable, the release and Java's releases are unchanged");
});

test("pointers compare release sequences, not versions: a withdrawal replaces, an older sequence is left alone", (t) => {
  // 2612.20.2 (#101) is withdrawn: 2612.20.1's release now carries its manifest signed again as #102.
  const [old, current, withdrawal] = [manifest("2612.19.1", 100), manifest("2612.20.2", 101), manifest("2612.20.1", 102)];
  const gh = setup(t, { [A]: {
    [releaseTag("2612.19.1")]: published(old),
    [releaseTag("2612.20.2")]: published(current),
    [releaseTag("2612.20.1")]: published(withdrawal),
    "tauri-stable": pointer(current, old),
  } });
  const run = gh.publish("2612.20.1");
  assert.equal(run.status, 0, run.stderr);
  assert.ok(lines(run.stdout).includes(`replace: ${MANIFEST} on tauri-stable, #101 (version 2612.20.2) -> #102 (version 2612.20.1)`), run.stdout);
  assert.equal(gh.asset(A, "tauri-stable"), withdrawal);
  assert.equal(gh.asset(A, "tauri-stable", PREVIOUS), current);

  // The run for the withdrawn release, arriving late or run again, and an older one write nothing.
  for (const [version, sequence] of [["2612.20.2", 101], ["2612.19.1", 100]]) {
    for (const dryRun of [true, false]) {
      const calls = writes(gh.state().calls).length;
      const late = gh.publish(version, { dryRun });
      assert.equal(late.status, 0, late.stderr);
      assert.ok(lines(late.stdout).includes(`skip: ${A} tauri-stable already carries #102 (version 2612.20.1), newer than `
        + `#${sequence}; ${A} tauri-stable is left as it is`), late.stdout);
      assert.equal(writes(gh.state().calls).length, calls);
    }
  }
  // The same release again: the same manifest is already there.
  const again = gh.publish("2612.20.1");
  assert.equal(again.status, 0, again.stderr);
  assert.ok(lines(again.stdout).includes(`unchanged: ${A} tauri-stable already carries this manifest, #102 (version 2612.20.1)`), again.stdout);
  assert.equal(writes(gh.state().calls).length, 2);
  assert.equal(gh.asset(A, "tauri-stable"), withdrawal);
});

test("one sequence with other content anywhere fails without writing", (t) => {
  const ours = manifest("2612.20.2", 5);
  const other = manifest("2612.20.2", 5, { date: "2026-12-21T00:00:00Z" });
  for (const [name, repos, clash] of [
    ["on the pointer", { "tauri-stable": pointer(other) }, {}, `${A} tauri-stable`],
    ["kept on the pointer", { "tauri-stable": pointer(manifest("2612.20.3", 6), other) }, {}, `${A} tauri-stable \\(previous\\)`],
    ["in the other repository", {}, { "tauri-stable": pointer(other) }, `${B} tauri-stable`],
  ].map(([name, here, there, where]) => [name, { [A]: { [releaseTag("2612.20.2")]: published(ours), ...here }, [B]: there }, where])) {
    for (const dryRun of [true, false]) {
      const gh = setup(t, repos);
      const before = gh.state().repos;
      const run = gh.publish("2612.20.2", { dryRun });
      assert.equal(run.status, 1, `${name}: ${run.stdout}`);
      assert.match(run.stderr, new RegExp(`${A} tauri-next-2026-12-20\\.2 and ${clash} carry release sequence #5 with different content`), name);
      assert.match(run.stderr, /Nothing was written; sign this release's manifest again/);
      assert.deepEqual(writes(gh.state().calls), [], name);
      assert.deepEqual(gh.state().repos, before, name);
    }
  }
});

test("both repositories' pointers of a channel carry the same signed bytes; a newer sequence in the other leaves this one", (t) => {
  const stable = manifest("2612.20.2", 5);
  const beta = manifest("2612.20.3", 2, { prerelease: true });
  // Each repository has the release with the same uploaded manifest; the packages are on A's.
  const releases = () => ({ [releaseTag("2612.20.2")]: published(stable), [releaseTag("2612.20.3")]: published(beta) });
  const gh = setup(t, { [A]: releases(), [B]: { [releaseTag("2612.20.2")]: { isDraft: false, assets: { [MANIFEST]: stable } },
    [releaseTag("2612.20.3")]: { isDraft: false, assets: { [MANIFEST]: beta } } } });
  for (const repo of [A, B]) {
    for (const version of ["2612.20.2", "2612.20.3"]) {
      const run = gh.publish(version, { repo });
      assert.equal(run.status, 0, run.stderr);
    }
  }
  for (const [name, text] of [["tauri-stable", stable], ["tauri-beta", beta]]) {
    assert.equal(gh.asset(A, name), text);
    assert.ok(Buffer.from(gh.asset(B, name)).equals(Buffer.from(gh.asset(A, name))), name);
    assert.equal(JSON.parse(JSON.parse(gh.asset(B, name)).payload).prerelease, name === "tauri-beta");
  }

  // A newer stable decision published in B first: A's run for #5 writes nothing.
  const later = setup(t, { [A]: releases(), [B]: { "tauri-stable": pointer(manifest("2612.20.4", 6)) } });
  const run = later.publish("2612.20.2");
  assert.equal(run.status, 0, run.stderr);
  assert.ok(lines(run.stdout).includes(`skip: ${B} tauri-stable already carries #6 (version 2612.20.4), newer than #5; `
    + `${A} tauri-stable is left as it is`), run.stdout);
  assert.deepEqual(writes(later.state().calls), []);
});

test("a manifest that does not verify is never published; on a pointer it counts for nothing and is replaced", (t) => {
  const ours = manifest("2612.20.2", 5);
  const { payload, signature } = JSON.parse(ours);
  const altered = JSON.stringify({ payload: payload.replace('"size":7', '"size":8'), signature });
  for (const [text, reason] of [
    [manifest("2612.20.2", 5, { key: testKey() }), /is signed with another key/],
    [altered, /has a signature that does not verify/],
    [manifest("2612.20.2", 5).replace(/"signature": "[^"]+"/, `"signature": "${KEY.sign(payload, "timestamp:1\tfile:x\tversion:2612.20.2")}"`),
      /is signed for another use than an update manifest/],
    [envelope(KEY, JSON.parse(payload), "timestamp:1\tfile:x\tversion:lizzieyzy-update-manifest-v1\tversion:2612.20.2"),
      /is signed for another use than an update manifest/],
    [JSON.stringify({ payload, signature: "c2ln" }), /has a malformed signature/],
    [payload, /is not a signed manifest envelope/],
    ["<html>", /is not JSON/],
    [Buffer.from([0xff, 0xfe]), /is not UTF-8 text/],
  ]) {
    const gh = setup(t, { [A]: { [releaseTag("2612.20.2")]: published(text) } });
    const run = gh.publish("2612.20.2");
    assert.equal(run.status, 1, run.stdout);
    assert.match(run.stderr, new RegExp(`${MANIFEST.replaceAll(".", "\\.")} on tauri-next-2026-12-20\\.2 ${reason.source}`));
    assert.deepEqual(writes(gh.state().calls), []);
  }

  for (const [text, reason] of [
    [manifest("2612.21.1", 99, { key: testKey() }), "is signed with another key"],
    [manifest("2612.21.1", 99, { prerelease: true }), null],
    ["<html>", "is not JSON"],
  ]) {
    const gh = setup(t, { [A]: { [releaseTag("2612.20.2")]: published(ours), "tauri-stable": pointer(text) } });
    const run = gh.publish("2612.20.2");
    assert.equal(run.status, 0, run.stderr);
    if (reason) assert.ok(lines(run.stdout).includes(`found: ${A} tauri-stable: not usable: it ${reason}`), run.stdout);
    assert.equal(gh.asset(A, "tauri-stable"), ours);
    // Only a decision of this channel is kept as the replaced one.
    assert.equal(gh.asset(A, "tauri-stable", PREVIOUS), undefined);
  }
});

test("a release that is missing, a draft, or without the manifest or packages for its tag fails without writing", (t) => {
  const tag = releaseTag("2612.20.1");
  const listing = (url, size = SIZE) => manifest("2612.20.1", 1, { platforms: { "linux-x86_64-appimage": { url, signature: PACKAGE_SIGNATURE, size } } });
  const at = (repo, release = tag, file = PACKAGE) => `https://github.com/${repo}/releases/download/${release}/${file}`;
  for (const [releases, error] of [
    [{}, /has no release tauri-next-2026-12-20\.1/],
    [{ [tag]: { ...published(manifest("2612.20.1", 1)), isDraft: true } }, /is a draft/],
    [{ [tag]: published(null) }, /has no lizzieyzy-tauri-update\.json/],
    [{ [tag]: published(manifest("2612.20.2", 1)) }, /is for version 2612\.20\.2, not 2612\.20\.1/],
    [{ [tag]: published(manifest("2612.20.1", 1, { platforms: {} })) }, /has no platforms/],
    [{ [tag]: published(manifest("2612.20.1", 0)) }, /has no valid release sequence/],
    [{ [tag]: published(listing("https://example.test/next-linux-x64.AppImage")) }, /lists linux-x86_64-appimage at https:\/\/example\.test\/\S+, not on a release in owner\/lizzieyzy-desktop or other\/lizzieyzy-next/],
    [{ [tag]: published(listing(at("someone/fork"))) }, /not on a release in/],
    [{ [tag]: published(listing(at(A, "tauri-next-2026-12-19.1"))) }, /lists linux-x86_64-appimage on release tauri-next-2026-12-19\.1/],
    [{ [tag]: published(listing(at(A, tag, "next-linux-x64.deb"))) }, /release tauri-next-2026-12-20\.1 in owner\/lizzieyzy-desktop has no next-linux-x64\.deb/],
    [{ [tag]: published(listing(at(A), SIZE + 1)) }, /next-linux-x64\.AppImage on tauri-next-2026-12-20\.1 in owner\/lizzieyzy-desktop has 7 bytes; its manifest says 8/],
    [{ [tag]: published(listing(at(B))) }, /release tauri-next-2026-12-20\.1 in other\/lizzieyzy-next has no next-linux-x64\.AppImage/],
  ]) {
    for (const dryRun of [true, false]) {
      const gh = setup(t, { [A]: releases });
      const run = gh.publish("2612.20.1", { dryRun });
      assert.equal(run.status, 1, `${error} ${run.stdout}`);
      assert.match(run.stderr, error);
      assert.deepEqual(writes(gh.state().calls), []);
    }
  }
});

test("a failed replacement puts the replaced manifest back; when that fails too, the kept one still guards the pointer", (t) => {
  const [older, replaced, ours] = [manifest("2612.20.1", 1), manifest("2612.20.2", 2), manifest("2612.20.3", 3)];
  const repos = () => ({ [A]: {
    [releaseTag("2612.20.1")]: published(older), [releaseTag("2612.20.3")]: published(ours), "tauri-stable": pointer(replaced, older),
  } });
  // Keeping the replaced manifest fails: the manifest on the pointer is untouched.
  const keep = setup(t, repos(), [true]);
  const kept = keep.publish("2612.20.3");
  assert.equal(kept.status, 1);
  assert.match(kept.stderr, /HTTP 502: upload failed\nlizzieyzy-tauri-update\.json on tauri-stable was not changed: run this step again/);
  assert.equal(keep.asset(A, "tauri-stable"), replaced);

  // The new manifest fails after --clobber deleted the old one: the old bytes go back.
  const back = setup(t, repos(), [false, true]);
  const restored = back.publish("2612.20.3");
  assert.equal(restored.status, 1);
  assert.match(restored.stderr, /HTTP 502: upload failed\nthe replaced lizzieyzy-tauri-update\.json was put back on tauri-stable: run this step again/);
  assert.doesNotMatch(restored.stdout, /done:/);
  assert.equal(back.asset(A, "tauri-stable"), replaced);
  assert.equal(back.asset(A, "tauri-stable", PREVIOUS), replaced);

  // Putting it back fails too: the pointer has no manifest, and the kept one still says #2.
  const lost = setup(t, repos(), [false, true, true]);
  const failed = lost.publish("2612.20.3");
  assert.equal(failed.status, 1);
  assert.match(failed.stderr, /putting the replaced lizzieyzy-tauri-update\.json back on tauri-stable also failed, so tauri-stable has no manifest until this step runs again; lizzieyzy-tauri-update\.previous\.json on it keeps #2 \(version 2612\.20\.2\), so no older release can take its place/);
  assert.equal(lost.asset(A, "tauri-stable"), undefined);
  assert.equal(lost.asset(A, "tauri-stable", PREVIOUS), replaced);
  // An older release meanwhile cannot take the empty place...
  const late = lost.publish("2612.20.1");
  assert.equal(late.status, 0, late.stderr);
  assert.match(late.stdout, /^skip: owner\/lizzieyzy-desktop tauri-stable \(previous\) already carries #2 \(version 2612\.20\.2\), newer than #1;/m);
  assert.equal(lost.asset(A, "tauri-stable"), undefined);
  // ...and running the step again completes it.
  const again = lost.publish("2612.20.3");
  assert.equal(again.status, 0, again.stderr);
  assert.equal(lost.asset(A, "tauri-stable"), ours);
  assert.equal(lost.asset(A, "tauri-stable", PREVIOUS), replaced);
});

test("text from the tag or a manifest never reaches the output as a workflow command", (t) => {
  const commands = (output) => output.split(/\r\n|\r|\n/).filter((line) => /^\s*(::|##\[)/.test(line));
  const gh = setup(t, {});
  const tag = gh.run(SCRIPT, ["--tag", "x\n::error::from the tag\r##[error]again", "--repo", A, "--update-pubkey", "k"]);
  assert.equal(tag.status, 1);
  assert.deepEqual(commands(tag.stderr), [], tag.stderr);
  assert.match(tag.stderr, /^> ::error::from the tag$/m);

  const release = releaseTag("2612.20.1");
  const wrong = setup(t, { [A]: { [release]: published(manifest("2612.20.1\n  ::warning::from the manifest", 1, { tag: release })) } });
  const failed = wrong.publish("2612.20.1");
  assert.equal(failed.status, 1);
  assert.deepEqual(commands(failed.stderr), [], failed.stderr);
  assert.match(failed.stderr, /^ {2}> ::warning::from the manifest/m);

  const pointed = setup(t, { [A]: { [release]: published(manifest("2612.20.1", 2)),
    "tauri-stable": pointer(manifest("1\n::set-env name=X::y", 1, { tag: release })) } });
  const replaced = pointed.publish("2612.20.1", { dryRun: true });
  assert.equal(replaced.status, 0, replaced.stderr);
  assert.deepEqual(commands(replaced.stdout), [], replaced.stdout);
  assert.match(replaced.stdout, /^> ::set-env name=X::y\) -> #2 \(version 2612\.20\.1\)$/m);
});

test("a tag that is not a release tag, or an unusable key, fails before anything is read", (t) => {
  const gh = setup(t, {});
  for (const tag of ["v0.1.0", "tauri-0.1.0", "next-2026-12-20.1", "tauri-next-2026-13-01.1", "tauri-stable"]) {
    const run = gh.run(SCRIPT, ["--tag", tag, "--repo", A, "--update-pubkey", path.join(gh.dir, "update.key.pub"), "--dry-run"]);
    assert.equal(run.status, 1, tag);
    assert.match(run.stderr, /is not a release tag/, tag);
  }
  fs.writeFileSync(path.join(gh.dir, "bad.pub"), "c2ln");
  const bad = gh.publish("2612.20.1", { args: ["--update-pubkey", "bad.pub"] });
  assert.equal(bad.status, 1);
  assert.match(bad.stderr, /the update public key bad\.pub is not a Minisign public key/);
  assert.deepEqual(gh.state().calls, []);
});

test("the command needs a tag, a repository and the update public key", (t) => {
  const gh = setup(t, {});
  assert.equal(gh.run(SCRIPT, ["--tag", "tauri-next-2026-12-20.1", "--update-pubkey", "k"]).status, 2);
  assert.equal(gh.run(SCRIPT, ["--repo", A, "--update-pubkey", "k"]).status, 2);
  assert.equal(gh.run(SCRIPT, ["--tag", "tauri-next-2026-12-20.1", "--repo", A]).status, 2);
});
