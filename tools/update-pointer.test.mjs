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

/** The AppImage update package of `version`, named as tools/package.mjs names it. */
const appImage = (version) => `lizzieyzy-next_${version}_linux-x64.AppImage`;

/** The manifest of release `version` (tag `tag`), sequence `sequence`, signed with `key`; its
 *  package is on the release in `repo`. */
function manifest(version, sequence, { prerelease = false, key = KEY, repo = A, tag = releaseTag(version),
  file = appImage(version), date = "2026-12-20T00:00:00Z", ...fields } = {}) {
  return envelope(key, {
    version, sequence, prerelease, pub_date: date, notesUrl: `https://github.com/${repo}/releases/tag/${tag}`,
    platforms: { "linux-x86_64-appimage": {
      url: `https://github.com/${repo}/releases/download/${tag}/${file}`, signature: PACKAGE_SIGNATURE, size: 7 } },
    ...fields,
  });
}

/** A published release carrying `text` as its manifest, and every package it lists as an asset of
 *  the listed size. */
function published(text) {
  const assets = text ? { [MANIFEST]: text } : {};
  try {
    for (const { url, size } of Object.values(JSON.parse(JSON.parse(text).payload).platforms)) {
      assets[url.split("/").pop()] = "x".repeat(size);
    }
  } catch {
    // Not a manifest: the release carries just that file.
  }
  return { isDraft: false, assets };
}
/** A pointer release carrying `current` as its manifest and `previous` as the one it replaced. */
const pointer = (current, previous) => ({ isDraft: false, isPrerelease: true, latest: false,
  assets: { ...(current && { [MANIFEST]: current }), ...(previous && { [PREVIOUS]: previous }) } });

/** `text`, a signed envelope, with its signature's text lines changed by `edit`. */
function resigned(text, edit) {
  const envelopeOf = JSON.parse(text);
  const lines = Buffer.from(envelopeOf.signature, "base64").toString().split("\n");
  return JSON.stringify({ ...envelopeOf, signature: Buffer.from(edit(lines).join("\n")).toString("base64") }, null, 2) + "\n";
}

/** The stand-in with `repos`, and `publish(version, options)` running the step for that release. */
function setup(t, repos, failUploads, failDownloads) {
  const gh = standIn(t, repos, failUploads, failDownloads);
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
  assert.match(dry.stdout, /^target: owner\/lizzieyzy-desktop tauri-stable$/m);
  assert.match(dry.stdout, /^found: owner\/lizzieyzy-desktop tauri-stable: #1\b/m);
  assert.match(dry.stdout, /^keep: #1\b/m);
  assert.match(dry.stdout, /^replace: .*#1\b.* -> #2\b/m);
  assert.match(dry.stdout, /^dry run, not run: gh release upload tauri-stable .*lizzieyzy-tauri-update\.previous\.json/m);
  assert.match(dry.stdout, /^dry run, not run: gh release upload tauri-stable .*lizzieyzy-tauri-update\.json/m);
  assert.deepEqual(writes(gh.state().calls), []);
  assert.deepEqual(gh.state().repos, before);

  const run = gh.publish("2612.20.2");
  assert.equal(run.status, 0, run.stderr);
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
  assert.match(dry.stdout, /^target: owner\/lizzieyzy-desktop tauri-beta$/m);
  assert.match(dry.stdout, /^create: release tauri-beta \(pre-release, not latest\)$/m);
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
  assert.equal(gh.asset(A, "tauri-stable"), withdrawal);
  assert.equal(gh.asset(A, "tauri-stable", PREVIOUS), current);

  // The run for the withdrawn release, arriving late or run again, and an older one write nothing.
  for (const version of ["2612.20.2", "2612.19.1"]) {
    for (const dryRun of [true, false]) {
      const calls = writes(gh.state().calls).length;
      const late = gh.publish(version, { dryRun });
      assert.equal(late.status, 0, late.stderr);
      assert.match(late.stdout, /^skip: owner\/lizzieyzy-desktop tauri-stable .*#102\b/m);
      assert.equal(writes(gh.state().calls).length, calls);
    }
  }
  // The same release again: the same manifest is already there.
  const again = gh.publish("2612.20.1");
  assert.equal(again.status, 0, again.stderr);
  assert.match(again.stdout, /^unchanged:/m);
  assert.equal(writes(gh.state().calls).length, 2);
  assert.equal(gh.asset(A, "tauri-stable"), withdrawal);
});

test("one sequence with other content anywhere fails without writing", (t) => {
  const ours = manifest("2612.20.2", 5);
  const other = manifest("2612.20.2", 5, { date: "2026-12-21T00:00:00Z" });
  for (const [name, repos] of [
    ["on the pointer", { "tauri-stable": pointer(other) }, {}],
    ["kept on the pointer", { "tauri-stable": pointer(manifest("2612.20.3", 6), other) }, {}],
    ["in the other repository", {}, { "tauri-stable": pointer(other) }],
  ].map(([name, here, there]) => [name, { [A]: { [releaseTag("2612.20.2")]: published(ours), ...here }, [B]: there }])) {
    for (const dryRun of [true, false]) {
      const gh = setup(t, repos);
      const before = gh.state().repos;
      const run = gh.publish("2612.20.2", { dryRun });
      assert.equal(run.status, 1, `${name}: ${run.stdout}`);
      assert.match(run.stderr, /carry release sequence #5 with different content/, name);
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
  assert.match(run.stdout, /^skip: other\/lizzieyzy-next tauri-stable .*#6\b/m);
  assert.deepEqual(writes(later.state().calls), []);
});

test("a manifest that does not verify is never published; on a pointer it counts for nothing and is replaced", (t) => {
  const ours = manifest("2612.20.2", 5);
  const { payload, signature } = JSON.parse(ours);
  const altered = JSON.stringify({ payload: payload.replace('"size":7', '"size":8'), signature }, null, 2) + "\n";
  for (const [text, reason] of [
    [manifest("2612.20.2", 5, { key: testKey() }), /is signed with another key/],
    [altered, /has a signature that does not verify/],
    [envelope(KEY, JSON.parse(payload), "timestamp:1\tfile:x\tversion:2612.20.2"), /is signed for another use than an update manifest/],
    [envelope(KEY, JSON.parse(payload), "timestamp:1\tfile:x\tversion:lizzieyzy-update-manifest-v1\tversion:2612.20.2"),
      /is signed for another use than an update manifest/],
    [JSON.stringify({ payload, signature: "c2ln" }, null, 2) + "\n", /has a malformed signature/],
    [payload, /is not a signed manifest envelope/],
    ["<html>", /is not JSON/],
    [Buffer.from([0xff, 0xfe]), /is not UTF-8 text/],
  ]) {
    const gh = setup(t, { [A]: { [releaseTag("2612.20.2")]: published(text) } });
    const run = gh.publish("2612.20.2");
    assert.equal(run.status, 1, run.stdout);
    assert.match(run.stderr, reason);
    assert.deepEqual(writes(gh.state().calls), []);
  }

  for (const [text, reason] of [
    [manifest("2612.21.1", 99, { key: testKey() }), /is signed with another key/],
    [manifest("2612.21.1", 99, { prerelease: true }), null],
    ["<html>", /is not JSON/],
  ]) {
    const gh = setup(t, { [A]: { [releaseTag("2612.20.2")]: published(ours), "tauri-stable": pointer(text) } });
    const run = gh.publish("2612.20.2");
    assert.equal(run.status, 0, run.stderr);
    if (reason) assert.match(run.stdout, new RegExp(`^found: owner/lizzieyzy-desktop tauri-stable: not usable: .*${reason.source}`, "m"));
    assert.equal(gh.asset(A, "tauri-stable"), ours);
    // Only a decision of this channel is kept as the replaced one.
    assert.equal(gh.asset(A, "tauri-stable", PREVIOUS), undefined);
  }
});

test("the step publishes only what the program accepts, and counts every pointer decision the program accepts", (t) => {
  const ours = manifest("2612.20.2", 5);
  const { payload, signature } = JSON.parse(ours);
  for (const [text, reason] of [
    // The program reads the first line as the untrusted comment: a leading blank line shifts the rest.
    [resigned(ours, (signed) => ["", ...signed]), /has a malformed signature/],
    // The program refuses a repeated field; any other form is not what the manifest tool writes.
    [`{\n  "payload": "{}",\n  "payload": ${JSON.stringify(payload)},\n  "signature": ${JSON.stringify(signature)}\n}\n`, /is not in the form/],
    [JSON.stringify({ payload, signature }), /is not in the form/],
    [JSON.stringify({ payload, signature, note: "x" }, null, 2) + "\n", /is not in the form/],
    [manifest("2612.20.2", 5, { pub_date: "20 Dec 2026" }), /has an invalid pub_date/],
    // A date the program's RFC 3339 parser refuses, though JavaScript rolls it over to 2 March.
    [manifest("2612.20.2", 5, { pub_date: "2026-02-30T00:00:00Z" }), /has an invalid pub_date/],
    // The program splits lines at "\n" and "\r\n" only: a bare "\r" ending the last line stays in it.
    [resigned(ours, (signed) => [...signed.slice(0, 3), `${signed[3]}\r`]), /has a malformed signature/],
  ]) {
    for (const dryRun of [true, false]) {
      const gh = setup(t, { [A]: { [releaseTag("2612.20.2")]: published(text) } });
      const run = gh.publish("2612.20.2", { dryRun });
      assert.equal(run.status, 1, `${reason} ${run.stdout}`);
      assert.match(run.stderr, reason);
      assert.deepEqual(writes(gh.state().calls), []);
    }
  }
  // An empty untrusted comment, which the program accepts: the newer decision still counts.
  const newer = resigned(manifest("2612.20.3", 6), (signed) => ["", ...signed.slice(1)]);
  const gh = setup(t, { [A]: { [releaseTag("2612.20.2")]: published(ours), "tauri-stable": pointer(newer) } });
  const run = gh.publish("2612.20.2");
  assert.equal(run.status, 0, run.stderr);
  assert.match(run.stdout, /^skip: owner\/lizzieyzy-desktop tauri-stable .*#6\b/m);
  assert.deepEqual(writes(gh.state().calls), []);
  assert.equal(gh.asset(A, "tauri-stable"), newer);
});

test("a release that is missing, a draft, or without the manifest or packages for its tag fails without writing", (t) => {
  const version = "2612.20.1";
  const tag = releaseTag(version);
  const entry = (url, fields) => ({ url, signature: PACKAGE_SIGNATURE, size: 7, ...fields });
  const at = (repo, file = appImage(version), release = tag) => `https://github.com/${repo}/releases/download/${release}/${file}`;
  /** A release listing `platforms`, with `files` (default: the AppImage) as its assets. */
  const listing = (platforms, files = { [appImage(version)]: "x".repeat(7) }) => ({
    [tag]: { isDraft: false, assets: { [MANIFEST]: manifest(version, 1, { platforms }), ...files } },
  });
  const appImageAt = (url, fields) => listing({ "linux-x86_64-appimage": entry(url, fields) });
  for (const [releases, error] of [
    [{}, /has no release tauri-next-2026-12-20\.1/],
    [{ [tag]: { ...published(manifest(version, 1)), isDraft: true } }, /is a draft/],
    [{ [tag]: published(null) }, /has no lizzieyzy-tauri-update\.json/],
    [{ [tag]: published(manifest("2612.20.2", 1, { tag })) }, /is for version 2612\.20\.2, not 2612\.20\.1/],
    [listing({}), /has no platforms/],
    [{ [tag]: published(manifest(version, 0)) }, /has no valid release sequence/],
    // Platform entries the program would refuse the whole manifest for, signed as they are.
    [appImageAt(at(A), { signature: " " }), /invalid package signature for linux-x86_64-appimage/],
    [appImageAt(`file:///${appImage(version)}`), /has no valid url for linux-x86_64-appimage/],
    [appImageAt(at(A), { size: 0 }), /has no size for linux-x86_64-appimage/],
    [appImageAt(at(A), { mirrors: ["ftp://m.test/a"] }), /has an invalid mirror for linux-x86_64-appimage/],
    // Packages that are not this release's assets for their platform and version.
    [appImageAt(`https://example.test/${appImage(version)}`), /not on a release in owner\/lizzieyzy-desktop or other\/lizzieyzy-next/],
    [appImageAt(at("someone/fork")), /not on a release in/],
    [appImageAt(at(A, appImage(version), "tauri-next-2026-12-19.1")), /on release tauri-next-2026-12-19\.1/],
    [listing({ "linux-x86_64-appimage": entry(at(A)) }, {}), /has no lizzieyzy-next_2612\.20\.1_linux-x64\.AppImage/],
    [appImageAt(at(A), { size: 8 }), /has 7 bytes; its manifest says 8/],
    [appImageAt(at(B)), /release tauri-next-2026-12-20\.1 in other\/lizzieyzy-next has no/],
    [listing({ "darwin-x86_64-app": entry(at(A, `lizzieyzy-next_${version}_macos-arm64.app.tar.gz`)) },
      { [`lizzieyzy-next_${version}_macos-arm64.app.tar.gz`]: "x".repeat(7) }), /darwin-x86_64-app/],
    [listing({ "linux-x86_64-appimage": entry(at(A, appImage("2612.20.2"))) }, { [appImage("2612.20.2")]: "x".repeat(7) }),
      /linux-x86_64-appimage/],
    [listing({ "linux-x86_64-appimage": entry(at(A, `_${version}_linux-x64.AppImage`)) }, { [`_${version}_linux-x64.AppImage`]: "x".repeat(7) }),
      /linux-x86_64-appimage/],
  ]) {
    for (const dryRun of [true, false]) {
      const gh = setup(t, { [A]: releases });
      const run = gh.publish(version, { dryRun });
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
  assert.match(kept.stderr, /HTTP 502: upload failed/);
  assert.equal(keep.asset(A, "tauri-stable"), replaced);

  // The new manifest fails after --clobber deleted the old one: the old bytes go back.
  const back = setup(t, repos(), [false, true]);
  const restored = back.publish("2612.20.3");
  assert.equal(restored.status, 1);
  assert.match(restored.stderr, /HTTP 502: upload failed\n.*put back/);
  assert.doesNotMatch(restored.stdout, /done:/);
  assert.equal(back.asset(A, "tauri-stable"), replaced);
  assert.equal(back.asset(A, "tauri-stable", PREVIOUS), replaced);

  // Putting it back fails too: the pointer has no manifest, and the kept one still says #2.
  const lost = setup(t, repos(), [false, true, true]);
  const failed = lost.publish("2612.20.3");
  assert.equal(failed.status, 1);
  assert.match(failed.stderr, /also failed.*no manifest until this step runs again.*keeps #2/s);
  assert.equal(lost.asset(A, "tauri-stable"), undefined);
  assert.equal(lost.asset(A, "tauri-stable", PREVIOUS), replaced);
  // An older release meanwhile cannot take the empty place...
  const late = lost.publish("2612.20.1");
  assert.equal(late.status, 0, late.stderr);
  assert.match(late.stdout, /^skip: owner\/lizzieyzy-desktop tauri-stable \(previous\) .*#2\b/m);
  assert.equal(lost.asset(A, "tauri-stable"), undefined);
  // ...and running the step again completes it.
  const again = lost.publish("2612.20.3");
  assert.equal(again.status, 0, again.stderr);
  assert.equal(lost.asset(A, "tauri-stable"), ours);
  assert.equal(lost.asset(A, "tauri-stable", PREVIOUS), replaced);

  // Reading the pointer again after the failed upload needs only its manifest: a kept file that
  // cannot be downloaded then does not stop the replaced one from going back.
  const unread = setup(t, repos(), [false, true], [false, false, false, true]);
  const back2 = unread.publish("2612.20.3");
  assert.equal(back2.status, 1);
  assert.match(back2.stderr, /put back/);
  assert.equal(unread.asset(A, "tauri-stable"), replaced);
});

test("an upload GitHub stored before reporting an error stays; an unfinished upload does not block the next run", (t) => {
  const [replaced, ours] = [manifest("2612.20.2", 2), manifest("2612.20.3", 3)];
  const repos = () => ({ [A]: { [releaseTag("2612.20.3")]: published(ours), "tauri-stable": pointer(replaced) } });
  const stored = setup(t, repos(), [false, "stored"]);
  const run = stored.publish("2612.20.3");
  assert.equal(run.status, 0, run.stderr);
  assert.equal(stored.asset(A, "tauri-stable"), ours);
  assert.deepEqual(writes(stored.state().calls).map((call) => path.basename(call[3])), [PREVIOUS, MANIFEST]);

  const unfinished = setup(t, repos(), [false, "unfinished", true]);
  const failed = unfinished.publish("2612.20.3");
  assert.equal(failed.status, 1);
  assert.equal(unfinished.asset(A, "tauri-stable", PREVIOUS), replaced);
  const again = unfinished.publish("2612.20.3");
  assert.equal(again.status, 0, again.stderr);
  assert.equal(unfinished.asset(A, "tauri-stable"), ours);
  assert.equal(unfinished.state().repos[A]["tauri-stable"].unfinished?.[MANIFEST], undefined);
});

test("only the newest verified decision of the channel is kept or put back", (t) => {
  // A manifest that does not verify is not put back after a failed upload.
  const ours = manifest("2612.20.4", 4);
  const garbage = setup(t, { [A]: { [releaseTag("2612.20.4")]: published(ours), "tauri-stable": pointer("<html>") } }, [true]);
  const failed = garbage.publish("2612.20.4");
  assert.equal(failed.status, 1);
  assert.equal(garbage.asset(A, "tauri-stable"), undefined);
  assert.deepEqual(writes(garbage.state().calls).map((call) => path.basename(call[3])), [MANIFEST]);

  // The kept #3 is newer than the replayed #1 on the pointer: #3 stays kept through failures.
  const [first, third] = [manifest("2612.20.1", 1), manifest("2612.20.3", 3)];
  const gh = setup(t, { [A]: {
    [releaseTag("2612.20.2")]: published(manifest("2612.20.2", 2)), [releaseTag("2612.20.4")]: published(ours),
    "tauri-stable": pointer(first, third),
  } }, [true, true]);
  assert.equal(gh.publish("2612.20.4").status, 1);
  assert.equal(gh.asset(A, "tauri-stable", PREVIOUS), third);
  const late = gh.publish("2612.20.2");
  assert.equal(late.status, 0, late.stderr);
  assert.match(late.stdout, /^skip: .*#3\b/m);
  assert.deepEqual(writes(gh.state().calls).filter((call) => path.basename(call[3]) === PREVIOUS), []);
});

test("text from the tag or a manifest never reaches the output as a workflow command", (t) => {
  const commands = (output) => output.split(/\r\n|\r|\n/).filter((line) => /^\s*(::|##\[)/.test(line));
  const gh = setup(t, {});
  const tag = gh.run(SCRIPT, ["--tag", "x\n::error::from the tag\r##[error]again", "--repo", A, "--update-pubkey", "k"]);
  assert.equal(tag.status, 1);
  assert.deepEqual(commands(tag.stderr), [], tag.stderr);
  assert.match(tag.stderr, /^> ::error::from the tag$/m);

  const release = releaseTag("2612.20.1");
  const injected = (version, sequence) => manifest(version, sequence, { tag: release, file: appImage("2612.20.1") });
  const wrong = setup(t, { [A]: { [release]: published(injected("2612.20.1\n  ::warning::from the manifest", 1)) } });
  const failed = wrong.publish("2612.20.1");
  assert.equal(failed.status, 1);
  assert.deepEqual(commands(failed.stderr), [], failed.stderr);
  assert.match(failed.stderr, /^ {2}> ::warning::from the manifest/m);

  const pointed = setup(t, { [A]: { [release]: published(manifest("2612.20.1", 2)),
    "tauri-stable": pointer(injected("1\n::set-env name=X::y", 1)) } });
  const replaced = pointed.publish("2612.20.1", { dryRun: true });
  assert.equal(replaced.status, 0, replaced.stderr);
  assert.deepEqual(commands(replaced.stdout), [], replaced.stdout);
  assert.match(replaced.stdout, /^> ::set-env name=X::y\)/m);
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
