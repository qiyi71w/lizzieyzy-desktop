// The manifest tool (tools/update-manifest.mjs) with the real Tauri signer and a throwaway key,
// reading the releases of two repositories from a stand-in `gh` (tools/update-test-support.mjs).
// Run with: npm test

import assert from "node:assert/strict";
import { createHash, createPublicKey, verify } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { releaseTag } from "./release-version.mjs";
import { MANIFEST, PACKAGE_SIGNATURE, standIn, testKey } from "./update-test-support.mjs";

const tool = fileURLToPath(new URL("./update-manifest.mjs", import.meta.url));
const tauri = fileURLToPath(new URL("../node_modules/@tauri-apps/cli/tauri.js", import.meta.url));
const A = "owner/lizzieyzy-desktop";
const B = "other/lizzieyzy-next";
const tag = "tauri-next-2026-12-20.1";
const version = "2612.20.1";
const files = {
  "windows-x86_64-nsis": "next-windows-x64-setup.exe",
  "windows-x86_64-zip": "next-windows-x64-portable.zip",
  "darwin-aarch64-app": "next-macos-arm64.app.tar.gz",
  "darwin-x86_64-app": "next-macos-x64.app.tar.gz",
  "linux-x86_64-appimage": "next-linux-x64.AppImage",
  "linux-x86_64-deb": "next-linux-x64.deb",
};

/** The stand-in with `repos`, a throwaway signing key, and `generate(args)` running the tool with
 *  that key in its environment and the two repositories as its sources. */
function fixture(t, repos = {}) {
  const gh = standIn(t, repos);
  const { dir: cwd } = gh;
  const key = path.join(cwd, "fixture.key");
  const password = "only-for-this-fixture";
  const generated = gh.run(tauri, ["signer", "generate", "--ci", "-p", password, "-w", key]);
  assert.equal(generated.status, 0, generated.stderr);
  const env = { TAURI_SIGNING_PRIVATE_KEY_PATH: key, TAURI_SIGNING_PRIVATE_KEY_PASSWORD: password };
  const pubkey = fs.readFileSync(`${key}.pub`, "utf8").trim();
  return {
    gh, cwd, env, pubkey,
    generate: (args, { pubkeyFile = `${key}.pub`, extraEnv = env } = {}) =>
      gh.run(tool, ["--update-pubkey", pubkeyFile, "--sources", `${B},${A}`, ...args], extraEnv),
    fragment(file, value) {
      fs.writeFileSync(path.join(cwd, file), JSON.stringify(value));
      return file;
    },
    signPackage(file, bytes, signedVersion = version) {
      fs.writeFileSync(path.join(cwd, file), bytes);
      const run = gh.run(tauri, ["signer", "sign", "--app-version", signedVersion, file], env);
      assert.equal(run.status, 0, run.stderr);
      return fs.readFileSync(path.join(cwd, `${file}.sig`), "utf8").trim();
    },
    read: (file) => fs.readFileSync(path.join(cwd, file), "utf8"),
  };
}

// Check both signatures of the actual tool output with Node's Ed25519 implementation, not
// the generator's JSON parser. The Minisign prehashed form signs the BLAKE2b-512 digest.
function verifyManifest(pubkey, { payload, signature }) {
  const publicBytes = Buffer.from(Buffer.from(pubkey, "base64").toString().trim().split(/\r?\n/)[1], "base64");
  const key = createPublicKey({ key: { kty: "OKP", crv: "Ed25519", x: publicBytes.subarray(10).toString("base64url") }, format: "jwk" });
  const [, packet, trusted, global] = Buffer.from(signature, "base64").toString().trim().split(/\r?\n/);
  assert.match(trusted, /^trusted comment: .*\tversion:lizzieyzy-update-manifest-v1$/);
  const signed = Buffer.from(packet, "base64");
  assert.equal(signed.subarray(0, 2).toString(), "ED");
  assert.deepEqual(signed.subarray(2, 10), publicBytes.subarray(2, 10));
  const digest = createHash("blake2b512").update(payload, "utf8").digest();
  assert.ok(verify(null, digest, key, signed.subarray(10)), "payload signature");
  assert.ok(verify(null, Buffer.concat([signed.subarray(10), Buffer.from(trusted.slice(17))]), key, Buffer.from(global, "base64")), "purpose signature");
  return JSON.parse(payload);
}

/** A fragment of release `of` with one AppImage entry. */
const appImage = (work, of) => work.fragment(`${of}.update.json`, { version: of, platforms: {
  "linux-x86_64-appimage": { file: `next-${of}.AppImage`, size: 9, signature: PACKAGE_SIGNATURE } } });

/** Runs the tool for release `of` and returns its manifest file's text and payload. */
function sign(work, of, extra = [], fragments = [appImage(work, of)]) {
  const out = `${of}-${Math.random().toString(36).slice(2)}.json`;
  const run = work.generate(["--tag", releaseTag(of), "--out", out, ...extra, ...fragments]);
  assert.equal(run.status, 0, run.stderr);
  const text = work.read(out);
  return { text, manifest: verifyManifest(work.pubkey, JSON.parse(text)), stdout: run.stdout };
}

const release = (text) => ({ isDraft: false, assets: { [MANIFEST]: text } });
const pointer = (text) => ({ isDraft: false, isPrerelease: true, latest: false, assets: { [MANIFEST]: text } });

test("the real signer produces official and test manifests with all six update package mappings, each the first of its channel", (t) => {
  const work = fixture(t);
  const signatures = {};
  const fragments = Object.entries(files).map(([platform, file], i) => {
    const size = i + 100;
    const signature = work.signPackage(file, Buffer.alloc(size, i));
    signatures[platform] = signature;
    return work.fragment(`${i}.update.json`, { version, platforms: {
      [platform]: { file, size, signature, mirrors: [`https://mirror.example.test/${file}`] },
    } });
  });
  for (const [channel, base, extra] of [
    ["official", `https://github.com/qiyi71w/lizzieyzy-desktop/releases/download/${tag}`, []],
    ["test", "http://127.0.0.1:18080/packages", ["--prerelease", "--base-url", "http://127.0.0.1:18080/packages/"]],
  ]) {
    const out = `${channel}.json`;
    const args = ["--tag", tag, "--out", out, ...extra, ...fragments];
    const run = work.generate(args);
    assert.equal(run.status, 0, run.stderr);
    assert.match(run.stdout, new RegExp(`^update-manifest: 2612\\.20\\.1 \\(${channel} #1, the channel's first\\)`, "m"));
    const original = work.read(out);
    const manifest = verifyManifest(work.pubkey, JSON.parse(original));
    assert.equal(manifest.version, version);
    assert.equal(manifest.prerelease, channel === "test");
    assert.equal(manifest.sequence, 1);
    assert.match(manifest.pub_date, /^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ$/);
    assert.equal(manifest.notesUrl, `https://github.com/qiyi71w/lizzieyzy-desktop/releases/tag/${tag}`);
    assert.deepEqual(manifest.platforms, Object.fromEntries(Object.entries(files).map(([platform, file], i) => [platform, {
      url: `${base}/${file}`, size: i + 100, signature: signatures[platform],
      mirrors: [`https://mirror.example.test/${file}`],
    }])));
    assert.equal(work.generate(args).status, 1, "cannot replace the signed file in place");
    assert.equal(work.read(out), original);
  }
  const invalid = work.fragment("invalid.update.json", { version, platforms: {
    "linux-x86_64-appimage": { file: files["linux-x86_64-appimage"], size: 1, signature: "c2ln" },
  } });
  const rejected = work.generate(["--tag", tag, "--out", "invalid.json", invalid]);
  assert.equal(rejected.status, 1, rejected.stderr);
  assert.match(rejected.stderr, /invalid package signature/);
  assert.equal(fs.existsSync(path.join(work.cwd, "invalid.json")), false);
  // Only the release and pointer releases are read.
  assert.deepEqual(work.gh.state().calls.filter(([, command]) => command !== "view"), []);
});

test("invalid fragments, arguments or keys cannot produce a release asset", (t) => {
  const work = fixture(t);
  const entry = { file: "next.AppImage", signature: work.signPackage("next.AppImage", "x"), size: 1 };
  const platforms = { "linux-x86_64-appimage": entry };
  const good = work.fragment("good.update.json", { version, platforms });
  const mismatch = work.fragment("version.update.json", { version: "2612.20.2", platforms });
  const badFile = work.fragment("file.update.json", { version, platforms: { "linux-x86_64-appimage": { ...entry, file: "../next.AppImage" } } });
  const badMirror = work.fragment("mirror.update.json", { version, platforms: { "linux-x86_64-appimage": { ...entry, mirrors: ["file:///tmp/elsewhere"] } } });
  fs.writeFileSync(path.join(work.cwd, "other.pub"), testKey().pubkey);
  const out = path.join(work.cwd, "manifest.json");
  for (const [args, reason, options] of [
    [["--tag", "tauri-next-2026-02-30.1", good], /release tag/],
    [["--tag", tag, "--sequence", "1", good], /unknown argument --sequence/],
    [["--tag", tag, mismatch], /must be version/],
    [["--tag", tag, badFile], /package file name/],
    [["--tag", tag, badMirror], /invalid mirror/],
    [["--tag", tag, good, good], /appears twice/],
    [["--tag", tag, good], /to sign the manifest/, { extraEnv: {} }],
    [["--tag", tag, good], /the update public key missing\.pub ENOENT/, { pubkeyFile: "missing.pub" }],
    [["--tag", tag, good], /signed manifest is signed with another key with other\.pub: sign with the key it belongs to/, { pubkeyFile: "other.pub" }],
    [["--withdraw", "--tag", tag, good], /--withdraw signs the manifest of the tag's release again: it takes no fragments/],
    [["--withdraw", "--prerelease", "--tag", tag], /it takes no fragments, --prerelease or --base-url/],
  ]) {
    const run = work.generate(["--out", out, ...args], options);
    assert.equal(run.status, 1, run.stderr);
    assert.match(run.stderr, reason);
    assert.equal(fs.existsSync(out), false);
  }
});

test("the sequence follows the channel's newest signed manifest in either repository, and a release is signed once", (t) => {
  const work = fixture(t);
  const first = sign(work, "2612.20.1");
  assert.equal(first.manifest.sequence, 1);
  // Published: on its release and the pointer in A.
  work.gh.set(A, { [releaseTag("2612.20.1")]: release(first.text), "tauri-stable": pointer(first.text) });
  const second = sign(work, "2612.20.2");
  assert.equal(second.manifest.sequence, 2);
  assert.match(second.stdout, /\(official #2, after #1, version 2612\.20\.1\)/);
  // Published in B first; A's pointer still carries #1. A manifest of another key there counts for nothing.
  work.gh.set(B, { [releaseTag("2612.20.2")]: release(second.text), "tauri-stable": pointer(second.text),
    "tauri-beta": pointer(JSON.stringify({ payload: "{}", signature: testKey().sign("{}") })) });
  assert.equal(sign(work, "2612.20.3").manifest.sequence, 3);
  // The test channel counts on its own.
  assert.equal(sign(work, "2612.20.4", ["--prerelease"]).manifest.sequence, 1);

  for (const [of, reason] of [
    ["2612.20.2", /release tauri-next-2026-12-20\.2 in other\/lizzieyzy-next already carries its signed manifest #2: publish that one, or delete it/],
    ["2612.20.1", /release tauri-next-2026-12-20\.1 in owner\/lizzieyzy-desktop already carries its signed manifest #1/],
    ["2612.19.1", /other\/lizzieyzy-next tauri-stable carries version 2612\.20\.2 \(#2\), newer than 2612\.19\.1: to make tauri-next-2026-12-19\.1 the current release again, use --withdraw/],
  ]) {
    const run = work.generate(["--tag", releaseTag(of), "--out", "refused.json", appImage(work, of)]);
    assert.equal(run.status, 1, of);
    assert.match(run.stderr, reason);
    assert.equal(fs.existsSync(path.join(work.cwd, "refused.json")), false);
  }
  // The current release, its manifest gone from its release: still not a new decision.
  work.gh.set(B, { "tauri-stable": pointer(second.text) });
  const current = work.generate(["--tag", releaseTag("2612.20.2"), "--out", "refused.json", appImage(work, "2612.20.2")]);
  assert.equal(current.status, 1);
  assert.match(current.stderr, /carries version 2612\.20\.2 \(#2\): run the pointer step for tauri-next-2026-12-20\.2 instead of signing it again/);

  // Two manifests signed before either was published share #3; once both are out, nothing more is signed.
  const [x, y] = [sign(work, "2612.20.5"), sign(work, "2612.20.6")];
  assert.deepEqual([x.manifest.sequence, y.manifest.sequence], [3, 3]);
  work.gh.set(A, { "tauri-stable": pointer(x.text) });
  work.gh.set(B, { "tauri-stable": pointer(y.text) });
  const stopped = work.generate(["--tag", releaseTag("2612.20.7"), "--out", "refused.json", appImage(work, "2612.20.7")]);
  assert.equal(stopped.status, 1);
  assert.match(stopped.stderr, /carry release sequence #3 with different content; one sequence must stay one signed manifest/);
});

test("--withdraw signs the release's own manifest again as the channel's next decision", (t) => {
  const work = fixture(t);
  const first = sign(work, "2612.20.1");
  work.gh.set(A, { [releaseTag("2612.20.1")]: release(first.text), "tauri-stable": pointer(first.text) });
  const second = sign(work, "2612.20.2");
  work.gh.set(A, { [releaseTag("2612.20.1")]: release(first.text), [releaseTag("2612.20.2")]: release(second.text),
    "tauri-stable": pointer(second.text) });

  const withdrawal = sign(work, "2612.20.1", ["--withdraw"], []);
  assert.match(withdrawal.stdout, /^update-manifest: 2612\.20\.1 \(official #3, withdrawing to it after #2, version 2612\.20\.2\), linux-x86_64-appimage/m);
  const { pub_date: _, sequence, ...same } = withdrawal.manifest;
  const { pub_date: __, sequence: original, ...was } = first.manifest;
  assert.deepEqual([sequence, same], [3, was], "the release's manifest with the next sequence");
  assert.equal(original, 1);

  for (const [of, reason] of [
    ["2612.20.2", /owner\/lizzieyzy-desktop tauri-stable carries version 2612\.20\.2 \(#2\): it is already the current release/],
    ["2612.19.1", /no release tauri-next-2026-12-19\.1 in other\/lizzieyzy-next or owner\/lizzieyzy-desktop carries a signed manifest of version 2612\.19\.1 to withdraw to/],
  ]) {
    const run = work.generate(["--withdraw", "--tag", releaseTag(of), "--out", "refused.json"]);
    assert.equal(run.status, 1, of);
    assert.match(run.stderr, reason);
  }
  // A test release withdraws within its own channel, which has no current release yet.
  const beta = sign(work, "2612.21.1", ["--prerelease"]);
  work.gh.set(B, { [releaseTag("2612.21.1")]: release(beta.text) });
  const none = work.generate(["--withdraw", "--tag", releaseTag("2612.21.1"), "--out", "refused.json"]);
  assert.equal(none.status, 1);
  assert.match(none.stderr, /no tauri-beta carries a release of this channel yet: there is nothing to withdraw/);

  // Once the withdrawal is published, the next release follows it.
  work.gh.set(A, { [releaseTag("2612.20.1")]: release(withdrawal.text), [releaseTag("2612.20.2")]: release(second.text),
    "tauri-stable": pointer(withdrawal.text) });
  const next = sign(work, "2612.20.3");
  assert.equal(next.manifest.sequence, 4);
  assert.match(next.stdout, /after #3, version 2612\.20\.1/);
});
