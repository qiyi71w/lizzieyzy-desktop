// Test support for the release tools (tools/update-manifest.test.mjs, tools/update-pointer.test.mjs,
// tools/r2-release.test.mjs): a stand-in `gh` holding the releases of several repositories, and a
// Minisign signer for throwaway keys in the format of the Tauri signer.

import { createHash, generateKeyPairSync, randomBytes, sign } from "node:crypto";
import { spawn, spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { after } from "node:test";

export const MANIFEST = "lizzieyzy-tauri-update.json";
export const PREVIOUS = "lizzieyzy-tauri-update.previous.json";

// `gh release view|download|create|upload`, `gh api repos/<repo> --jq .permissions.push` (false
// for a repository in `noPush`) and `gh api --paginate repos/<repo>/releases …` (the tag names, one
// per line; drafts left out for a repository in `noPush`, as GitHub does) on the releases of $FAKE_GH_STATE
// ({ repos: { "owner/name": { tag: { isDraft, isPrerelease, latest, assets: { name: base64 },
// unfinished: { name: true } } } } }); every call is kept. `upload --clobber` deletes an asset of
// the same name before uploading, as the gh manual says ("Delete and re-upload existing assets of
// the same name"). Each upload takes the next entry of `failUploads`: `true` fails after that
// deletion, as a network error during the transfer would; "stored" stores the asset and then
// fails, as a lost response would; "unfinished" leaves an asset that is listed but not uploaded
// (state "starter", not downloadable) and fails. Each download takes the next entry of
// `failDownloads`: `true` fails. It runs as the script of `node fake-gh.cjs
// <args>`, or preloaded into a Node named gh.exe (`gh.exe <args>`, whose first argument Node has
// taken for the script path); preloaded into any other Node it does nothing.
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
  if (args[0] === "api") {
    const [, repo, releasesPath] = /^repos\\/([^/]+\\/[^/]+)(\\/releases)?\\b/.exec(args.find((arg) => arg.startsWith("repos/"))) ?? [];
    const push = !(state.noPush ?? []).includes(repo);
    fs.writeSync(1, releasesPath
      ? Object.entries(state.repos[repo] ?? {}).filter(([, r]) => push || !r.isDraft).map(([name]) => name + "\\n").join("")
      : String(push) + "\\n");
    save();
    process.exit(0);
  }
  const releases = command === "create" ? (state.repos[option("--repo")] ??= {}) : state.repos[option("--repo")] ?? {};
  const release = releases[tag];
  if (command === "create") {
    releases[tag] = { isDraft: false, isPrerelease: args.includes("--prerelease"), latest: !args.includes("--latest=false"), assets: {} };
  } else if (!release) {
    fail("release not found");
  } else if (command === "view") {
    const view = {};
    for (const field of option("--json").split(",")) {
      view[field] = field === "assets"
        ? Object.entries(release.assets).map(([name, data]) => ({
          name, size: Buffer.from(data, "base64").length, state: release.unfinished?.[name] ? "starter" : "uploaded" }))
        : release[field];
    }
    fs.writeSync(1, JSON.stringify(view));
  } else if (command === "download") {
    const name = option("--pattern");
    if (!(name in release.assets)) fail("no assets match the file pattern");
    if (release.unfinished?.[name]) fail("HTTP 404: asset not uploaded");
    if (state.failDownloads.shift()) fail("HTTP 502: download failed");
    fs.writeFileSync(path.join(option("--dir"), name), Buffer.from(release.assets[name], "base64"));
  } else if (command === "upload") {
    const name = path.basename(args[3]);
    if (name in release.assets && !args.includes("--clobber")) fail("asset under the same name already exists");
    const failure = state.failUploads.shift();
    delete release.assets[name];
    if (release.unfinished) delete release.unfinished[name];
    if (failure === "stored") release.assets[name] = fs.readFileSync(args[3]).toString("base64");
    if (failure === "unfinished") {
      release.assets[name] = "";
      (release.unfinished ??= {})[name] = true;
    }
    if (failure) fail("HTTP 502: upload failed");
    release.assets[name] = fs.readFileSync(args[3]).toString("base64");
  } else {
    fail("the stand-in does not know this command");
  }
  save();
  process.exit(0);
}
`;

// The stand-in is the only `gh` a tool can find: its PATH holds just the stand-in's directory.
// Elsewhere `gh` is a shell script running FAKE_GH with this Node. Windows starts only .exe and
// .com files without a shell, so there `gh.exe` is this Node under that name, loading FAKE_GH
// through NODE_OPTIONS.
const STAND_IN = fs.mkdtempSync(path.join(os.tmpdir(), "update-gh-"));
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

const encode = (data) => Buffer.from(data).toString("base64");
const mapAssets = (repos, fn) => Object.fromEntries(Object.entries(repos).map(([repo, releases]) => [repo,
  Object.fromEntries(Object.entries(releases).map(([tag, release]) => [tag, { ...release,
    assets: Object.fromEntries(Object.entries(release.assets ?? {}).map(([name, data]) => [name, fn(data)])) }]))]));

/** Repositories `repos` ({ "owner/name": { tag: { isDraft, assets: { name: text or Buffer } } } }) in
 *  the stand-in, in a directory of their own; `failUploads` and `failDownloads` list, in order,
 *  which uploads and downloads fail. */
export function standIn(t, repos, failUploads = [], failDownloads = []) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "update-tools-test-"));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const file = path.join(dir, "state.json");
  fs.writeFileSync(file, JSON.stringify({ repos: mapAssets(repos, encode), calls: [], failUploads, failDownloads }));
  // Windows keeps PATH under any letter case: every spelling goes.
  const toolEnv = (env) => ({
    ...Object.fromEntries(Object.entries(process.env).filter(([name]) =>
      !["PATH", "NODE_OPTIONS", "GITHUB_REPOSITORY", "GITHUB_RUN_ID"].includes(name.toUpperCase())
      && !/^(TAURI_SIGNING_|R2_)/i.test(name))),
    PATH: BIN, FAKE_GH_STATE: file, ...GH_ENV, ...env,
  });
  return {
    dir,
    /** `node <script> <args>` with the stand-in for `gh` and `env` added. */
    run(script, args, env = {}) {
      return spawnSync(process.execPath, [script, ...args], { cwd: dir, encoding: "utf8", env: toolEnv(env) });
    },
    /** As run(), without blocking: resolves to `{ status, stdout, stderr }`, so that servers of this
     *  process can answer the tool. */
    start(script, args, env = {}) {
      return new Promise((resolve, reject) => {
        const child = spawn(process.execPath, [script, ...args], { cwd: dir, env: toolEnv(env) });
        const out = { stdout: "", stderr: "" };
        child.stdout.on("data", (chunk) => { out.stdout += chunk; });
        child.stderr.on("data", (chunk) => { out.stderr += chunk; });
        child.on("error", reject);
        child.on("close", (status) => resolve({ status, ...out }));
      });
    },
    /** The releases now, asset contents as text, and every `gh` call. */
    state() {
      const state = JSON.parse(fs.readFileSync(file, "utf8"));
      return { ...state, repos: mapAssets(state.repos, (data) => Buffer.from(data, "base64").toString("utf8")) };
    },
    /** Replaces the releases of `repo` (as given to standIn). */
    set(repo, releases) {
      const state = JSON.parse(fs.readFileSync(file, "utf8"));
      state.repos[repo] = mapAssets({ [repo]: releases }, encode)[repo];
      fs.writeFileSync(file, JSON.stringify(state));
    },
    /** Makes the signed-in account one without push access to `repo`, which sees no drafts there. */
    denyPush(repo) {
      const state = JSON.parse(fs.readFileSync(file, "utf8"));
      state.noPush = [...(state.noPush ?? []), repo];
      fs.writeFileSync(file, JSON.stringify(state));
    },
  };
}

/** The `gh` calls that write: creating a release or uploading an asset. */
export const writes = (calls) => calls.filter(([, command]) => command === "create" || command === "upload");

/** A throwaway Ed25519 key: `pubkey` as in a Tauri `.key.pub` file, and `sign(text, trusted)` making
 *  a signature as the Tauri signer writes it (prehashed Minisign), trusted comment `trusted`. */
export function testKey() {
  const { publicKey, privateKey } = generateKeyPairSync("ed25519");
  const id = randomBytes(8);
  const raw = Buffer.from(publicKey.export({ format: "jwk" }).x, "base64url");
  const pubkey = encode(`untrusted comment: minisign public key: ${id.toString("hex").toUpperCase()}\n`
    + `${Buffer.concat([Buffer.from("Ed"), id, raw]).toString("base64")}\n`);
  return {
    pubkey,
    // The manifest purpose of the protocol (docs/updates.md#the-release-manifest), written out here
    // rather than taken from the code under test.
    sign(text, trusted = "timestamp:1765000000\tfile:manifest\tversion:lizzieyzy-update-manifest-v1") {
      const signature = sign(null, createHash("blake2b512").update(text, "utf8").digest(), privateKey);
      const global = sign(null, Buffer.concat([signature, Buffer.from(trusted)]), privateKey);
      return encode(`untrusted comment: signature from tauri secret key\n${Buffer.concat([Buffer.from("ED"), id, signature]).toString("base64")}\n`
        + `trusted comment: ${trusted}\n${global.toString("base64")}\n`);
    },
  };
}

/** The signed envelope of `manifest` with `key`, as tools/update-manifest.mjs writes it. */
export function envelope(key, manifest, trusted) {
  const payload = JSON.stringify(manifest);
  return JSON.stringify({ payload, signature: key.sign(payload, trusted) }, null, 2) + "\n";
}

// Structurally valid package signature for the manifests' shape checks; packages are not checked here.
export const PACKAGE_SIGNATURE = encode([
  "untrusted comment: fixture",
  Buffer.concat([Buffer.from("ED"), Buffer.alloc(72)]).toString("base64"),
  "trusted comment: version:2612.20.1",
  Buffer.alloc(64).toString("base64"),
].join("\n"));
