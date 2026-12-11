import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash, createPublicKey, verify } from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const tool = fileURLToPath(new URL("./update-manifest.mjs", import.meta.url));
const tauri = fileURLToPath(new URL("../node_modules/@tauri-apps/cli/tauri.js", import.meta.url));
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

function fixture(t) {
  const cwd = fs.mkdtempSync(path.join(os.tmpdir(), "update-manifest-test-"));
  t.after(() => fs.rmSync(cwd, { recursive: true, force: true }));
  const env = Object.fromEntries(Object.entries(process.env).filter(([name]) => !/^TAURI_SIGNING_/i.test(name)));
  function node(script, args, extraEnv = {}) {
    return spawnSync(process.execPath, [script, ...args], { cwd, env: { ...env, ...extraEnv }, encoding: "utf8" });
  }
  const fragment = (file, value) => {
    fs.writeFileSync(path.join(cwd, file), JSON.stringify(value));
    return file;
  };
  return { cwd, node, fragment };
}

function signer({ cwd, node }) {
  const key = path.join(cwd, "fixture.key");
  const password = "only-for-this-fixture";
  const generated = node(tauri, ["signer", "generate", "--ci", "-p", password, "-w", key]);
  assert.equal(generated.status, 0, generated.stderr);
  const env = { TAURI_SIGNING_PRIVATE_KEY_PATH: key, TAURI_SIGNING_PRIVATE_KEY_PASSWORD: password };
  return {
    env,
    pubkey: fs.readFileSync(`${key}.pub`, "utf8").trim(),
    signPackage(file, bytes) {
      fs.writeFileSync(path.join(cwd, file), bytes);
      const run = node(tauri, ["signer", "sign", "--app-version", version, file], env);
      assert.equal(run.status, 0, run.stderr);
      return fs.readFileSync(path.join(cwd, `${file}.sig`), "utf8").trim();
    },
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

test("the real signer produces official and test manifests with all six update package mappings", (t) => {
  const work = fixture(t);
  const { cwd, node, fragment } = work;
  const { env, pubkey, signPackage } = signer(work);
  const signatures = {};
  const fragments = Object.entries(files).map(([platform, file], i) => {
    const size = i + 100;
    const signature = signPackage(file, Buffer.alloc(size, i));
    signatures[platform] = signature;
    return fragment(`${i}.update.json`, { version, platforms: {
      [platform]: { file, size, signature, mirrors: [`https://mirror.example.test/${file}`] },
    } });
  });
  for (const [channel, sequence, base, extra] of [
    ["official", 42, `https://github.com/qiyi71w/lizzieyzy-desktop/releases/download/${tag}`, []],
    ["test", 7, "http://127.0.0.1:18080/packages", ["--prerelease", "--base-url", "http://127.0.0.1:18080/packages/"]],
  ]) {
    const out = `${channel}.json`;
    const args = ["--tag", tag, "--sequence", String(sequence), "--out", out, ...extra, ...fragments];
    const run = node(tool, args, env);
    assert.equal(run.status, 0, run.stderr);
    const file = path.join(cwd, out);
    const original = fs.readFileSync(file, "utf8");
    const manifest = verifyManifest(pubkey, JSON.parse(original));
    assert.equal(manifest.version, version);
    assert.equal(manifest.prerelease, channel === "test");
    assert.equal(manifest.sequence, sequence);
    assert.match(manifest.pub_date, /^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ$/);
    assert.equal(manifest.notesUrl, `https://github.com/qiyi71w/lizzieyzy-desktop/releases/tag/${tag}`);
    assert.deepEqual(manifest.platforms, Object.fromEntries(Object.entries(files).map(([platform, file], i) => [platform, {
      url: `${base}/${file}`, size: i + 100, signature: signatures[platform],
      mirrors: [`https://mirror.example.test/${file}`],
    }])));
    assert.equal(node(tool, args, env).status, 1, "cannot replace the signed file in place");
    assert.equal(fs.readFileSync(file, "utf8"), original);
  }
  const invalid = fragment("invalid.update.json", { version, platforms: {
    "linux-x86_64-appimage": { file: files["linux-x86_64-appimage"], size: 1, signature: "c2ln" },
  } });
  const rejected = node(tool, ["--tag", tag, "--sequence", "42", "--out", "invalid.json", invalid], env);
  assert.equal(rejected.status, 1, rejected.stderr);
  assert.match(rejected.stderr, /invalid package signature/);
  assert.equal(fs.existsSync(path.join(cwd, "invalid.json")), false);
});

test("invalid fragments and tag or sequence arguments cannot produce a release asset", (t) => {
  const work = fixture(t);
  const { cwd, node, fragment } = work;
  const { signPackage } = signer(work);
  const entry = { file: "next.AppImage", signature: signPackage("next.AppImage", "x"), size: 1 };
  const platforms = { "linux-x86_64-appimage": entry };
  const good = fragment("good.update.json", { version, platforms });
  const mismatch = fragment("version.update.json", { version: "2612.20.2", platforms });
  const badFile = fragment("file.update.json", { version, platforms: { "linux-x86_64-appimage": { ...entry, file: "../next.AppImage" } } });
  const badMirror = fragment("mirror.update.json", { version, platforms: { "linux-x86_64-appimage": { ...entry, mirrors: ["file:///tmp/elsewhere"] } } });
  const out = path.join(cwd, "manifest.json");
  for (const [args, reason] of [
    [["--tag", "tauri-next-2026-02-30.1", "--sequence", "1", good], /release tag/],
    [["--tag", tag, good], /release sequence/],
    ...["0", "-1", "1e2", "9007199254740992"].map((n) => [["--tag", tag, "--sequence", n, good], /release sequence/]),
    [["--tag", tag, "--sequence", "1", mismatch], /must be version/],
    [["--tag", tag, "--sequence", "1", badFile], /package file name/],
    [["--tag", tag, "--sequence", "1", badMirror], /invalid mirror/],
    [["--tag", tag, "--sequence", "1", good, good], /appears twice/],
    [["--tag", tag, "--sequence", "1", good], /to sign the manifest/],
  ]) {
    const run = node(tool, ["--out", out, ...args]);
    assert.equal(run.status, 1, run.stderr);
    assert.match(run.stderr, reason);
    assert.equal(fs.existsSync(out), false);
  }
});
