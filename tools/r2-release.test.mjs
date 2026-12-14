// The website mirror (tools/r2-release.mjs) against a stand-in `gh` holding the releases of two
// repositories (tools/update-test-support.mjs), and a local server standing in for the bucket's
// S3 API, its public address and the GitHub release downloads.
// Run with: npm test

import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import fs from "node:fs";
import http from "node:http";
import path from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { releaseTag } from "./release-version.mjs";
import { MANIFEST, envelope, standIn, testKey, writes } from "./update-test-support.mjs";

const SCRIPT = fileURLToPath(new URL("./r2-release.mjs", import.meta.url));
const A = "owner/lizzieyzy-desktop";
const B = "other/lizzieyzy-next";
const KEY = testKey();
const MANIFEST_KEY = "tauri/channels/stable/lizzieyzy-tauri-update.json";
const CATALOG_KEY = "tauri/channels/stable/catalog.json";
const LOCK_KEY = "tauri/sync.lock";

// Update packages by platform, and the installers that are not update packages, as tools/package.mjs names them.
const UPDATES = {
  "windows-x86_64-nsis": "windows-x64-setup.exe",
  "windows-x86_64-zip": "windows-x64-portable.zip",
  "darwin-aarch64-app": "macos-arm64.app.tar.gz",
  "darwin-x86_64-app": "macos-x64.app.tar.gz",
  "linux-x86_64-appimage": "linux-x64.AppImage",
  "linux-x86_64-deb": "linux-x64.deb",
};
const INSTALLERS = ["macos-arm64.dmg", "macos-x64.dmg"];
const SUMS = { "windows-x64": ["windows-x64-setup.exe", "windows-x64-portable.zip"],
  "macos-arm64": ["macos-arm64.dmg", "macos-arm64.app.tar.gz"], "macos-x64": ["macos-x64.dmg", "macos-x64.app.tar.gz"],
  "linux-x64": ["linux-x64.AppImage", "linux-x64.deb"] };

// Objects of LizzieYzy Next (Java) and others sharing the bucket, which no run may change.
const SHARED = {
  "releases/next-2026-11-16.1/LizzieYzy-Next-windows64.opencl.portable.zip": "java package",
  "channels/stable/catalog.json": "{\"java\":\"catalog\"}\n",
  "channels/stable/update-envelope.json": "{\"java\":\"envelope\"}\n",
  "models/humansl/b18c384nbt-humanv0.bin.gz": "humansl model",
  "index.html": "<meta http-equiv=\"refresh\" content=\"0; url=https://example.invalid/download/\">",
  "tauri/releases/README.txt": "not a release",
  "tauri/engines/0123/katago.zip": "an engine package",
};

const sha256 = (data) => createHash("sha256").update(data).digest("hex");
const fileName = (version, suffix) => `lizzieyzy-next_${version}_${suffix}`;

/** Release `version`: its tag, packages and `.sha256` files (`files`, name -> text) and every asset. */
function releaseOf(version, { prerelease = false } = {}) {
  const tag = releaseTag(version);
  const files = {};
  for (const suffix of [...Object.values(UPDATES), ...INSTALLERS]) {
    files[fileName(version, suffix)] = `${version} ${suffix} `.repeat(4 + suffix.length % 5);
  }
  for (const [platform, suffixes] of Object.entries(SUMS)) {
    files[fileName(version, `${platform}.sha256`)] = suffixes.map((suffix) =>
      `${sha256(files[fileName(version, suffix)])}  ${fileName(version, suffix)}\n`).join("");
  }
  const assets = { ...files };
  for (const suffix of Object.values(UPDATES)) assets[`${fileName(version, suffix)}.sig`] = "package signature";
  assets[`katago-v1.16.4-cpu-linux-x64-${version}.zip`] = "an engine package";
  return { tag, version, prerelease, files, assets };
}

/** The package signature of file `name` of `release`, as the Tauri signer makes it. */
const signatureOf = (release, name, data = release.files[name]) =>
  KEY.sign(data, `timestamp:1765000000\tfile:${name}\tversion:${release.version}`);

/** The signed manifest of `release` with sequence `sequence`. */
function manifestOf(release, sequence) {
  return envelope(KEY, {
    version: release.version, sequence, prerelease: release.prerelease, pub_date: "2026-12-20T00:00:00Z",
    notesUrl: `https://github.com/${A}/releases/tag/${release.tag}`,
    platforms: Object.fromEntries(Object.entries(UPDATES).map(([platform, suffix]) => {
      const name = fileName(release.version, suffix);
      return [platform, { url: `https://github.com/${A}/releases/download/${release.tag}/${name}`, signature: signatureOf(release, name),
        size: Buffer.byteLength(release.files[name]) }];
    })),
  });
}

const pointer = (manifest) => ({ isDraft: false, isPrerelease: true, latest: false, assets: { [MANIFEST]: manifest } });

const R1 = releaseOf("2612.20.1");
const R2 = releaseOf("2612.20.2");
const BETA = releaseOf("2612.21.1", { prerelease: true });

/** The repositories with releases R1, R2 and BETA published, the official pointers on `stable`
 *  (a manifest) in both, and BETA on the test pointers. */
function repos(stable) {
  const releases = Object.fromEntries([R1, R2, BETA].map((release) => [release.tag, { isDraft: false, assets: release.assets }]));
  const beta = manifestOf(BETA, 1);
  return {
    [A]: { ...releases, "tauri-stable": pointer(stable), "tauri-beta": pointer(beta) },
    [B]: { "tauri-stable": pointer(stable), "tauri-beta": pointer(beta) },
  };
}

/** A server standing in for the bucket (`/bucket/...`, path-style S3), its public address
 *  (`/public/<key>`) and the GitHub release downloads of `gh` (`/github/<repo>/releases/download/...`).
 *  `hook(request)` may answer a request first: `{ status }` fails it, "stored" stores it and then
 *  fails, "reset" drops the connection. Bodies for `corrupt` names are served altered. */
async function serve(t, gh) {
  const objects = new Map(Object.entries(SHARED).map(([key, text]) => [key, stored(Buffer.from(text))]));
  const server = { objects, requests: [], hook: null, corrupt: new Set(), publicDown: false };
  const httpServer = http.createServer(async (request, response) => {
    const chunks = [];
    for await (const chunk of request) chunks.push(chunk);
    const body = Buffer.concat(chunks);
    const url = new URL(request.url, "http://localhost");
    const parts = url.pathname.split("/").slice(1).map(decodeURIComponent);
    const send = (status, headers = {}, data = Buffer.alloc(0)) => {
      response.writeHead(status, headers);
      response.end(request.method === "HEAD" ? undefined : data);
    };
    const ranged = (data) => {
      const range = /^bytes=(\d+)-(\d+)$/.exec(request.headers.range ?? "");
      if (!range) return send(200, { "content-length": data.length }, data);
      const end = Math.min(Number(range[2]), data.length - 1);
      return send(206, { "content-range": `bytes ${range[1]}-${end}/${data.length}` }, data.subarray(Number(range[1]), end + 1));
    };
    if (parts[0] === "github") {
      const [, owner, name, , , tag, file] = parts;
      const asset = gh.state().repos[`${owner}/${name}`]?.[tag]?.assets[file];
      if (asset === undefined) return send(404);
      return ranged(Buffer.from(server.corrupt.has(file) ? asset.replace(/^./, "#") : asset));
    }
    if (parts[0] === "public") {
      const object = objects.get(parts.slice(1).join("/"));
      if (server.publicDown || !object) return send(server.publicDown ? 503 : 404);
      return ranged(object.data);
    }
    assert.match(request.headers.authorization ?? "", /^AWS4-HMAC-SHA256 Credential=test-key\/\d{8}\/auto\/s3\/aws4_request, /);
    const key = parts.slice(1).join("/");
    server.requests.push({ method: request.method, key, query: Object.fromEntries(url.searchParams) });
    const action = server.hook?.({ method: request.method, key });
    if (action === "reset") return request.socket.destroy();
    if (action?.status) return send(action.status, {}, Buffer.from("<Error><Code>InternalError</Code></Error>"));
    const object = objects.get(key);
    if (request.method === "GET" && parts.length === 1) {
      const keys = [...objects.keys()].filter((name) => name.startsWith(url.searchParams.get("prefix") ?? "")).sort();
      const from = Number(url.searchParams.get("continuation-token") ?? 0);
      const page = keys.slice(from, from + 3);
      const more = from + 3 < keys.length;
      return send(200, {}, Buffer.from(`<ListBucketResult>${page.map((name) =>
        `<Contents><Key>${name.replaceAll("&", "&amp;")}</Key><Size>${objects.get(name).data.length}</Size></Contents>`).join("")}`
        + `<IsTruncated>${more}</IsTruncated>${more ? `<NextContinuationToken>${from + 3}</NextContinuationToken>` : ""}</ListBucketResult>`));
    }
    if (request.method === "GET" || request.method === "HEAD") {
      if (!object) return send(404);
      return send(200, { "content-length": object.data.length, etag: object.etag, "last-modified": object.date.toUTCString(),
        ...(object.sha256 && { "x-amz-meta-sha256": object.sha256 }) }, object.data);
    }
    if (request.method === "DELETE") {
      objects.delete(key);
      return send(204);
    }
    if (request.method === "PUT") {
      if (request.headers["x-amz-content-sha256"] !== sha256(body)) return send(400, {}, Buffer.from("<Error><Code>XAmzContentSHA256Mismatch</Code></Error>"));
      if ((request.headers["if-none-match"] === "*" && object) || (request.headers["if-match"] && request.headers["if-match"] !== object?.etag)) {
        return send(412, {}, Buffer.from("<Error><Code>PreconditionFailed</Code></Error>"));
      }
      objects.set(key, stored(body, request.headers["x-amz-meta-sha256"]));
      if (action === "stored") return send(500, {}, Buffer.from("<Error><Code>InternalError</Code></Error>"));
      return send(200, { etag: objects.get(key).etag });
    }
    return send(405);
  });
  await new Promise((resolve) => httpServer.listen(0, "127.0.0.1", resolve));
  t.after(() => new Promise((resolve) => httpServer.close(resolve)));
  server.url = `http://127.0.0.1:${httpServer.address().port}`;
  return server;
}

function stored(data, sha = null) {
  // Derived from the content, as S3 does for a single PUT.
  return { data, sha256: sha, etag: `"${createHash("md5").update(data).digest("hex")}"`, date: new Date() };
}

/** The stand-ins with the official pointers on `stable`, and `mirror(options)` running the tool. */
async function setup(t, stable) {
  const gh = standIn(t, repos(stable));
  const bucket = await serve(t, gh);
  const keyFile = path.join(gh.dir, "update.key.pub");
  fs.writeFileSync(keyFile, KEY.pubkey);
  const mirror = async ({ budget = 1_000_000, dryRun = false } = {}) => {
    const from = bucket.requests.length;
    const run = await gh.start(SCRIPT, ["--update-pubkey", keyFile, "--repo", A, "--sources", `${A},${B}`,
      "--endpoint", bucket.url, "--bucket", "bucket", "--public-base", `${bucket.url}/public`, "--github-base", `${bucket.url}/github`,
      "--budget", String(budget), ...(dryRun ? ["--dry-run"] : [])], { R2_ACCESS_KEY_ID: "test-key", R2_SECRET_ACCESS_KEY: "test-secret" });
    return { ...run, requests: bucket.requests.slice(from) };
  };
  /** Points both official pointers at `manifest`, as a later release or withdrawal does. */
  const publish = (manifest) => {
    for (const repo of [A, B]) gh.set(repo, { ...gh.state().repos[repo], "tauri-stable": pointer(manifest) });
  };
  return { gh, bucket, mirror, publish };
}

const text = (bucket, key) => bucket.objects.get(key)?.data.toString("utf8");
const catalog = (bucket) => JSON.parse(text(bucket, CATALOG_KEY));
const releaseKeys = (bucket) => [...bucket.objects.keys()].filter((key) => /^tauri\/releases\/tauri-/.test(key)).sort();
const keysOf = (release) => Object.keys(release.files).map((name) => `tauri/releases/${release.tag}/${name}`).sort();
const changes = (requests) => requests.filter(({ method }) => method !== "GET" && method !== "HEAD");
const lockless = (requests) => changes(requests).filter(({ key }) => key !== LOCK_KEY);

/** Fails unless the mirror carries `release` with sequence `sequence`, byte for byte, the catalog
 *  on the mirror, and the shared objects are as they were. */
function assertMirrored(bucket, release, manifest) {
  assert.deepEqual(releaseKeys(bucket), keysOf(release));
  for (const [name, data] of Object.entries(release.files)) {
    const object = bucket.objects.get(`tauri/releases/${release.tag}/${name}`);
    assert.equal(object.data.toString("utf8"), data, name);
    assert.equal(object.sha256, sha256(data), name);
  }
  assert.equal(text(bucket, MANIFEST_KEY), manifest);
  const entries = catalog(bucket);
  assert.equal(entries.mirror, true);
  assert.equal(entries.tag, release.tag);
  assert.equal(entries.sequence, JSON.parse(JSON.parse(manifest).payload).sequence);
  assert.deepEqual(entries.files.map(({ name, size, sha256: digest, url, github }) => [name, size, digest, url, github]),
    Object.entries(release.files).sort(([a], [b]) => (a < b ? -1 : 1)).map(([name, data]) => [name, Buffer.byteLength(data), sha256(data),
      `${bucket.url}/public/tauri/releases/${release.tag}/${name}`, `${bucket.url}/github/${A}/releases/download/${release.tag}/${name}`]));
  assertShared(bucket);
  assert.equal(bucket.objects.has(LOCK_KEY), false, "the lock is released");
}

function assertShared(bucket) {
  for (const [key, data] of Object.entries(SHARED)) assert.equal(text(bucket, key), data, key);
}

/** Fails unless the catalog points at GitHub for `release`. */
function assertOnGitHub(bucket, release) {
  const entries = catalog(bucket);
  assert.equal(entries.mirror, false);
  assert.equal(entries.tag, release.tag);
  for (const file of entries.files) assert.equal(file.url, `${bucket.url}/github/${A}/releases/download/${release.tag}/${file.name}`);
  assert.deepEqual(entries.files.map(({ name }) => name).sort(), Object.keys(release.files).sort());
}

test("a dry run writes nothing; a run mirrors the release, its manifest and catalog, and nothing else", async (t) => {
  const m1 = manifestOf(R1, 1);
  const { gh, bucket, mirror } = await setup(t, m1);

  const dry = await mirror({ dryRun: true });
  assert.equal(dry.status, 0, dry.stderr);
  assert.deepEqual(changes(dry.requests), []);
  assert.match(dry.stdout, /decision: #1, version 2612\.20\.1, release tauri-next-2026-12-20\.1/);
  assert.match(dry.stdout, /upload: tauri\/releases\/tauri-next-2026-12-20\.1\/lizzieyzy-next_2612\.20\.1_macos-x64\.app\.tar\.gz/);
  assert.match(dry.stdout, /dry run: nothing was written/);

  const run = await mirror();
  assert.equal(run.status, 0, run.stderr);
  assertMirrored(bucket, R1, m1);
  // Neither the test release, the engine package nor any other file of the release is mirrored.
  assert.equal([...bucket.objects.keys()].some((key) => key.includes("2612.21.1") || key.endsWith(".sig")
    || key.startsWith("tauri/releases/") && key.includes("katago") || key.endsWith(MANIFEST) && key !== MANIFEST_KEY), false);
  assert.deepEqual(writes(gh.state().calls), []);
  // Public addresses serve each file with byte ranges, as the website reads them.
  const { url, size } = catalog(bucket).files[0];
  const response = await fetch(url, { headers: { range: "bytes=0-0" } });
  assert.equal(response.headers.get("content-range"), `bytes 0-0/${size}`);

  const again = await mirror();
  assert.equal(again.status, 0, again.stderr);
  assert.match(again.stdout, /unchanged: the mirror carries #1/);
  assert.deepEqual(lockless(again.requests), []);
});

test("a later release and a withdrawal replace the mirrored release; only then are the old files deleted", async (t) => {
  const m1 = manifestOf(R1, 1);
  const { bucket, mirror, publish } = await setup(t, m1);
  assert.equal((await mirror()).status, 0);

  const m2 = manifestOf(R2, 2);
  publish(m2);
  let sawOld = false;
  bucket.hook = ({ method, key }) => {
    // While the new files are uploaded, the old ones are still in place.
    if (method === "PUT" && key.startsWith(`tauri/releases/${R2.tag}/`)) sawOld ||= releaseKeys(bucket).some((k) => k.includes(R1.tag));
  };
  const second = await mirror();
  assert.equal(second.status, 0, second.stderr);
  assert.equal(sawOld, true);
  assertMirrored(bucket, R2, m2);
  const order = changes(second.requests).map(({ method, key }) => `${method} ${key}`);
  const switched = order.indexOf(`PUT ${CATALOG_KEY}`, order.indexOf(`PUT ${MANIFEST_KEY}`));
  assert.ok(order.findIndex((line) => line.startsWith(`DELETE tauri/releases/${R1.tag}/`)) > switched, order.join("\n"));

  // Withdrawing #2: #3 names the earlier release, whose files come back.
  const m3 = manifestOf(R1, 3);
  publish(m3);
  bucket.hook = null;
  const third = await mirror();
  assert.equal(third.status, 0, third.stderr);
  assertMirrored(bucket, R1, m3);
});

test("over the budget, nothing is uploaded and the catalog points at GitHub; a later run completes", async (t) => {
  const m1 = manifestOf(R1, 1);
  const { gh, bucket, mirror, publish } = await setup(t, m1);
  assert.equal((await mirror()).status, 0);
  const m2 = manifestOf(R2, 2);
  publish(m2);
  const usage = [...bucket.objects.values()].reduce((sum, object) => sum + object.data.length, 0);

  const dry = await mirror({ budget: usage + 10, dryRun: true });
  assert.equal(dry.status, 0, dry.stderr);
  assert.match(dry.stdout, /over budget/);
  assert.deepEqual(changes(dry.requests), []);

  const run = await mirror({ budget: usage + 10 });
  assert.equal(run.status, 1);
  assert.match(run.stderr, /over the budget .* nothing was uploaded; the website's catalog points at GitHub for #2/);
  assert.deepEqual(lockless(run.requests).map(({ key }) => key), [CATALOG_KEY]);
  assertOnGitHub(bucket, R2);
  // The mirrored release stays whole, its manifest in place; GitHub is unchanged.
  assert.deepEqual(releaseKeys(bucket), keysOf(R1));
  assert.equal(text(bucket, MANIFEST_KEY), m1);
  assert.deepEqual(writes(gh.state().calls), []);
  assertShared(bucket);

  assert.equal((await mirror()).status, 0);
  assertMirrored(bucket, R2, m2);
});

test("a file that does not match its SHA-256 is never uploaded or switched to", async (t) => {
  const m1 = manifestOf(R1, 1);
  const { bucket, mirror, publish } = await setup(t, m1);
  assert.equal((await mirror()).status, 0);
  const m2 = manifestOf(R2, 2);
  publish(m2);
  const bad = fileName(R2.version, "macos-arm64.dmg");
  bucket.corrupt.add(bad);

  const run = await mirror();
  assert.equal(run.status, 1);
  assert.match(run.stderr, new RegExp(`${bad.replaceAll(".", "\\.")} has SHA-256 [\\da-f]{64}, but the release's \\.sha256 file lists ${sha256(R2.files[bad])}`));
  assert.equal(bucket.objects.has(`tauri/releases/${R2.tag}/${bad}`), false);
  assert.equal(text(bucket, MANIFEST_KEY), m1);
  assertOnGitHub(bucket, R2);
  assert.ok(releaseKeys(bucket).filter((key) => key.includes(R1.tag)).length === keysOf(R1).length);

  bucket.corrupt.clear();
  assert.equal((await mirror()).status, 0);
  assertMirrored(bucket, R2, m2);
});

test("a run whose uploads fail switches nothing; the next run reuses what arrived and completes", async (t) => {
  const m1 = manifestOf(R1, 1);
  const { bucket, mirror, publish } = await setup(t, m1);
  assert.equal((await mirror()).status, 0);
  const m2 = manifestOf(R2, 2);
  publish(m2);
  let puts = 0;
  bucket.hook = ({ method, key }) => {
    if (method !== "PUT" || !key.startsWith("tauri/releases/")) return undefined;
    puts++;
    return puts === 2 ? "stored" : puts === 4 ? "reset" : undefined;
  };
  const run = await mirror();
  assert.equal(run.status, 1);
  assert.match(run.stdout, /note: uploading .* reported an error, but the store has it at its size and SHA-256/);
  assert.match(run.stderr, /is not in the mirror; the website's catalog points at GitHub for #2: run again/);
  assert.equal(text(bucket, MANIFEST_KEY), m1);
  assertOnGitHub(bucket, R2);
  const arrived = releaseKeys(bucket).filter((key) => key.includes(R2.tag));
  assert.equal(arrived.length, 3);

  bucket.hook = null;
  const again = await mirror();
  assert.equal(again.status, 0, again.stderr);
  for (const key of arrived) assert.match(again.stdout, new RegExp(`reuse: ${key.replaceAll(".", "\\.")}`));
  assertMirrored(bucket, R2, m2);
});

test("a failed catalog switch keeps the old files and the catalog on GitHub until the next run", async (t) => {
  const m1 = manifestOf(R1, 1);
  const { bucket, mirror, publish } = await setup(t, m1);
  assert.equal((await mirror()).status, 0);
  const m2 = manifestOf(R2, 2);
  publish(m2);
  let catalogPuts = 0;
  bucket.hook = ({ method, key }) => (method === "PUT" && key === CATALOG_KEY && ++catalogPuts === 2 ? { status: 503 } : undefined);
  const run = await mirror();
  assert.equal(run.status, 1);
  assert.match(run.stderr, /HTTP 503 InternalError; the website's catalog stays on GitHub for #2: run again/);
  assertOnGitHub(bucket, R2);
  assert.ok(releaseKeys(bucket).some((key) => key.includes(R1.tag)), "the old files are kept");

  bucket.hook = null;
  assert.equal((await mirror()).status, 0);
  assertMirrored(bucket, R2, m2);
});

test("an unreachable public address keeps the catalog on GitHub", async (t) => {
  const m1 = manifestOf(R1, 1);
  const { bucket, mirror } = await setup(t, m1);
  bucket.publicDown = true;
  const run = await mirror();
  assert.equal(run.status, 1);
  assert.match(run.stderr, /the public address does not serve .*HTTP 503/);
  assertOnGitHub(bucket, R1);
  assert.equal(bucket.objects.has(MANIFEST_KEY), false);
});

test("a run older than the decision in the bucket writes nothing; one whose newer decision arrives while it uploads neither switches nor deletes", async (t) => {
  const m1 = manifestOf(R1, 1);
  const { bucket, mirror, publish } = await setup(t, m1);
  assert.equal((await mirror()).status, 0);
  // A later run mirrored #3 (a withdrawal to R1); this run still sees #2 on the pointers.
  const m3 = manifestOf(R1, 3);
  bucket.objects.set(MANIFEST_KEY, stored(Buffer.from(m3)));
  publish(manifestOf(R2, 2));
  const late = await mirror();
  assert.equal(late.status, 0, late.stderr);
  assert.match(late.stdout, /skip: bucket tauri\/channels\/stable\/lizzieyzy-tauri-update\.json carries #3, newer than #2/);
  assert.deepEqual(lockless(late.requests), []);

  // #3 arrives while #2 is uploaded: no switch and no deletion.
  bucket.objects.set(MANIFEST_KEY, stored(Buffer.from(m1)));
  const before = catalog(bucket);
  bucket.hook = ({ method, key }) => {
    if (method === "PUT" && key.startsWith(`tauri/releases/${R2.tag}/`) && !bucket.objects.get(MANIFEST_KEY).data.equals(Buffer.from(m3))) {
      bucket.objects.set(MANIFEST_KEY, stored(Buffer.from(m3)));
      bucket.objects.set(CATALOG_KEY, stored(Buffer.from(JSON.stringify({ ...before, sequence: 3 }))));
    }
  };
  const racing = await mirror();
  assert.equal(racing.status, 0, racing.stderr);
  assert.match(racing.stdout, /skip: .* newer than #2; the mirror is left to that decision/);
  assert.equal(text(bucket, MANIFEST_KEY), m3);
  assert.equal(catalog(bucket).sequence, 3);
  assert.deepEqual(changes(racing.requests).filter(({ method, key }) => method === "DELETE" && key !== LOCK_KEY), []);
  assert.ok(releaseKeys(bucket).some((key) => key.includes(R1.tag)), "the files of #3 stay");
});

test("a held lock stops another run; an abandoned one is taken over", async (t) => {
  const m1 = manifestOf(R1, 1);
  const { bucket, mirror } = await setup(t, m1);
  bucket.objects.set(LOCK_KEY, stored(Buffer.from("{\"run\":\"workflow run 7\"}\n")));
  const held = await mirror();
  assert.equal(held.status, 1);
  assert.match(held.stderr, /another run holds tauri\/sync\.lock \(workflow run 7, last renewed .*\): run again once it has finished/);
  assert.deepEqual(changes(held.requests).map(({ key }) => key), [LOCK_KEY], "only the refused attempt to take it");
  assert.equal(text(bucket, LOCK_KEY), "{\"run\":\"workflow run 7\"}\n");

  bucket.objects.get(LOCK_KEY).date = new Date(Date.now() - 4 * 60 * 60 * 1000);
  const run = await mirror();
  assert.equal(run.status, 0, run.stderr);
  assert.match(run.stdout, /lock: took over tauri\/sync\.lock, left by workflow run 7/);
  assertMirrored(bucket, R1, m1);
});

test("the bucket's manifest of the same sequence with other content stops the run", async (t) => {
  const m1 = manifestOf(R1, 1);
  const { bucket, mirror } = await setup(t, m1);
  bucket.objects.set(MANIFEST_KEY, stored(Buffer.from(manifestOf(R2, 1))));
  const run = await mirror();
  assert.equal(run.status, 1);
  assert.match(run.stderr, /carries #1 with other content .* Nothing was written/);
  assert.deepEqual(lockless(run.requests), []);
});

test("a newer decision published on GitHub while a run uploads keeps that run from switching or deleting", async (t) => {
  const m1 = manifestOf(R1, 1);
  const { bucket, mirror, publish } = await setup(t, m1);
  assert.equal((await mirror()).status, 0);
  publish(manifestOf(R2, 2));
  // The withdrawal #3 back to R1 reaches the pointers while #2 is uploaded.
  const m3 = manifestOf(R1, 3);
  let published = false;
  bucket.hook = ({ method, key }) => {
    if (!published && method === "PUT" && key.startsWith(`tauri/releases/${R2.tag}/`)) {
      published = true;
      publish(m3);
    }
  };
  const racing = await mirror();
  assert.equal(racing.status, 0, racing.stderr);
  assert.match(racing.stdout, /skip: .*#3, newer than #2/);
  assert.equal(text(bucket, MANIFEST_KEY), m1);
  assert.deepEqual(changes(racing.requests).filter(({ method, key }) => method === "DELETE" && key !== LOCK_KEY), []);
  assert.equal(releaseKeys(bucket).filter((key) => key.includes(R1.tag)).length, keysOf(R1).length);

  bucket.hook = null;
  assert.equal((await mirror()).status, 0);
  assertMirrored(bucket, R1, m3);
});

test("a newer decision published between the manifest and the catalog switch keeps the catalog on GitHub", async (t) => {
  const m1 = manifestOf(R1, 1);
  const { bucket, mirror, publish } = await setup(t, m1);
  assert.equal((await mirror()).status, 0);
  publish(manifestOf(R2, 2));
  const m3 = manifestOf(R1, 3);
  let published = false;
  bucket.hook = ({ method, key }) => {
    if (!published && method === "PUT" && key === MANIFEST_KEY) {
      published = true;
      publish(m3);
    }
  };
  const racing = await mirror();
  assert.equal(racing.status, 0, racing.stderr);
  assert.match(racing.stdout, /skip: .*#3, newer than #2; the mirror is left to that decision/);
  assertOnGitHub(bucket, R2);
  assert.deepEqual(changes(racing.requests).filter(({ method, key }) => method === "DELETE" && key !== LOCK_KEY), []);

  bucket.hook = null;
  assert.equal((await mirror()).status, 0);
  assertMirrored(bucket, R1, m3);
});

test("a newer decision published while a run lists the old files keeps them all", async (t) => {
  const m1 = manifestOf(R1, 1);
  const { bucket, mirror, publish } = await setup(t, m1);
  assert.equal((await mirror()).status, 0);
  const m2 = manifestOf(R2, 2);
  publish(m2);
  const m3 = manifestOf(R1, 3);
  let switched = false;
  let published = false;
  bucket.hook = ({ method, key }) => {
    if (method === "PUT" && key === MANIFEST_KEY) switched = true;
    // The listing of tauri/releases/ that follows the switch.
    if (switched && !published && method === "GET" && key === "") {
      published = true;
      publish(m3);
    }
  };
  const racing = await mirror();
  assert.equal(racing.status, 0, racing.stderr);
  assert.ok(published);
  assert.match(racing.stdout, /skip: .*#3, newer than #2; the old files are left to the run of that decision/);
  assert.equal(text(bucket, MANIFEST_KEY), m2);
  assert.deepEqual(changes(racing.requests).filter(({ method, key }) => method === "DELETE" && key !== LOCK_KEY), []);
  assert.equal(releaseKeys(bucket).filter((key) => key.includes(R1.tag)).length, keysOf(R1).length);

  bucket.hook = null;
  assert.equal((await mirror()).status, 0);
  assertMirrored(bucket, R1, m3);
});

test("the newest decision a pointer keeps as its previous manifest counts", async (t) => {
  const m1 = manifestOf(R1, 1);
  const m2 = manifestOf(R2, 2);
  const { gh, bucket, mirror } = await setup(t, m1);
  // A failed replacement left A's pointer with only the decision it kept; B still carries #1.
  gh.set(A, { ...gh.state().repos[A], "tauri-stable": { ...pointer(m1), assets: { "lizzieyzy-tauri-update.previous.json": m2 } } });
  const run = await mirror();
  assert.equal(run.status, 0, run.stderr);
  assert.match(run.stdout, /decision: #2, version 2612\.20\.2/);
  assertMirrored(bucket, R2, m2);
});

test("a package that does not match its signature in the manifest is never uploaded", async (t) => {
  const m1 = manifestOf(R1, 1);
  const { gh, bucket, mirror, publish } = await setup(t, m1);
  assert.equal((await mirror()).status, 0);
  publish(manifestOf(R2, 2));
  // The release's package and its .sha256 line are replaced; the signed manifest is not.
  const name = fileName(R2.version, "windows-x64-setup.exe");
  const other = R2.files[name].replace(/^./, "#");
  const sums = fileName(R2.version, "windows-x64.sha256");
  const release = gh.state().repos[A][R2.tag];
  gh.set(A, { ...gh.state().repos[A], [R2.tag]: { ...release, assets: { ...release.assets, [name]: other,
    [sums]: release.assets[sums].replace(sha256(R2.files[name]), sha256(other)) } } });
  const run = await mirror();
  assert.equal(run.status, 1);
  assert.match(run.stderr, new RegExp(`${name.replaceAll(".", "\\.")} does not match its signature in the manifest`));
  assert.equal(bucket.objects.has(`tauri/releases/${R2.tag}/${name}`), false);
  assert.equal(text(bucket, MANIFEST_KEY), m1);
  assertOnGitHub(bucket, R2);
});

test("a run whose lock was taken over stops writing and deleting", async (t) => {
  const m1 = manifestOf(R1, 1);
  const { bucket, mirror, publish } = await setup(t, m1);
  assert.equal((await mirror()).status, 0);
  const m2 = manifestOf(R2, 2);
  publish(m2);
  const successor = "{\"run\":\"workflow run 9\"}\n";
  bucket.hook = ({ method, key }) => {
    if (method === "DELETE" && key.startsWith("tauri/releases/") && text(bucket, LOCK_KEY) !== successor) {
      bucket.objects.set(LOCK_KEY, stored(Buffer.from(successor)));
    }
  };
  const run = await mirror();
  assert.equal(run.status, 1);
  assert.match(run.stderr, /tauri\/sync\.lock .* another run/);
  assert.ok(changes(run.requests).filter(({ method, key }) => method === "DELETE" && key.startsWith("tauri/releases/")).length <= 1);
  assert.equal(text(bucket, LOCK_KEY), successor, "the successor's lock stays");
});

test("a run keeps its lock fresh while it works, so another run cannot take it over", async (t) => {
  const m1 = manifestOf(R1, 1);
  const { bucket, mirror, publish } = await setup(t, m1);
  assert.equal((await mirror()).status, 0);
  publish(manifestOf(R2, 2));
  let puts = 0;
  let ageSeen = null;
  bucket.hook = ({ method, key }) => {
    if (method !== "PUT" || !key.startsWith(`tauri/releases/${R2.tag}/`)) return;
    const lock = bucket.objects.get(LOCK_KEY);
    // By its first upload the run has, say, been at work for five hours.
    if (++puts === 1) lock.date = new Date(Date.now() - 5 * 60 * 60 * 1000);
    // At its next one, the lock must look as fresh as a working run's: a newer run is refused it.
    if (puts === 2) ageSeen = Date.now() - lock.date.getTime();
  };
  const run = await mirror();
  assert.equal(run.status, 0, run.stderr);
  assert.ok(ageSeen !== null && ageSeen < 60_000, `the lock was ${ageSeen} ms old while the run worked`);
  assert.equal(bucket.objects.has(LOCK_KEY), false);
});

test("a run that read the lock before its holder renewed it cannot take it over", async (t) => {
  const m1 = manifestOf(R1, 1);
  const { bucket, mirror, publish } = await setup(t, m1);
  assert.equal((await mirror()).status, 0);
  const m2 = manifestOf(R2, 2);
  publish(m2);
  let puts = 0;
  let read = null;
  let tookOver = false;
  bucket.hook = ({ method, key }) => {
    if (method !== "PUT" || !key.startsWith(`tauri/releases/${R2.tag}/`)) return;
    const lock = bucket.objects.get(LOCK_KEY);
    // Another run finds the lock five hours old and reads its ETag; the holder renews it before
    // that run's conditional PUT arrives, which must then be refused.
    if (++puts === 1) {
      lock.date = new Date(Date.now() - 5 * 60 * 60 * 1000);
      read = lock.etag;
    } else if (puts === 2 && lock.etag === read) {
      tookOver = true;
      bucket.objects.set(LOCK_KEY, stored(Buffer.from("{\"run\":\"workflow run 9\"}\n")));
    }
  };
  const run = await mirror();
  assert.equal(tookOver, false, "the other run's ETag still matched after the renewal");
  assert.equal(run.status, 0, run.stderr);
  assertMirrored(bucket, R2, m2);
});

test("a newer decision published while the lock is renewed before a deletion keeps the old files", async (t) => {
  const m1 = manifestOf(R1, 1);
  const { bucket, mirror, publish } = await setup(t, m1);
  assert.equal((await mirror()).status, 0);
  const m2 = manifestOf(R2, 2);
  publish(m2);
  const m3 = manifestOf(R1, 3);
  let manifestWritten = false;
  let switched = false;
  let published = false;
  bucket.hook = ({ method, key }) => {
    if (method !== "PUT") return;
    if (key === MANIFEST_KEY) manifestWritten = true;
    else if (key === CATALOG_KEY && manifestWritten) switched = true;
    // The renewal that comes before the first deletion.
    else if (key === LOCK_KEY && switched && !published) {
      published = true;
      publish(m3);
    }
  };
  const racing = await mirror();
  assert.equal(racing.status, 0, racing.stderr);
  assert.ok(published);
  assert.match(racing.stdout, /skip: .*#3, newer than #2; the old files are left to the run of that decision/);
  assert.deepEqual(changes(racing.requests).filter(({ method, key }) => method === "DELETE" && key !== LOCK_KEY), []);
  assert.equal(releaseKeys(bucket).filter((key) => key.includes(R1.tag)).length, keysOf(R1).length);
});

test("a run vouches on GitHub for nothing: a package the manifest's signature rejects is listed nowhere there", async (t) => {
  const m1 = manifestOf(R1, 1);
  const { gh, bucket, mirror, publish } = await setup(t, m1);
  publish(manifestOf(R2, 2));
  // The release's package and its .sha256 line are replaced, the signed manifest is not, and the
  // bucket cannot be reached.
  const name = fileName(R2.version, "windows-x64-setup.exe");
  const other = R2.files[name].replace(/^./, "#");
  const sums = fileName(R2.version, "windows-x64.sha256");
  const release = gh.state().repos[A][R2.tag];
  gh.set(A, { ...gh.state().repos[A], [R2.tag]: { ...release, assets: { ...release.assets, [name]: other,
    [sums]: release.assets[sums].replace(sha256(R2.files[name]), sha256(other)) } } });
  bucket.hook = () => ({ status: 503 });
  const run = await mirror();
  assert.equal(run.status, 1);
  assert.deepEqual(writes(gh.state().calls), []);
  for (const repo of [A, B]) {
    for (const [tag, { assets }] of Object.entries(gh.state().repos[repo])) {
      for (const [file, data] of Object.entries(assets)) {
        if (tag !== R2.tag) assert.equal(data.includes(sha256(other)), false, `${repo} ${tag} ${file}`);
      }
    }
  }
});
