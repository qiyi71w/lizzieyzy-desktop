// The end-to-end assets: the official KataGo CPU build the product's resource catalog lists for
// Linux without CPU feature requirements, and a public-domain test network. Both are downloaded
// once into target/e2e-assets/downloads and checked against their SHA-256 on every run, after a
// download and after a CI cache restore alike; a failed download or a digest mismatch is BLOCKED.
//
//   node e2e/harness/assets.ts              prepare the assets
//   node e2e/harness/assets.ts --cache-key  print the CI cache key (both digests)

import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { createReadStream, createWriteStream, existsSync, mkdirSync, readFileSync, renameSync, rmSync } from "node:fs";
import { join, resolve } from "node:path";
import { Readable } from "node:stream";
import { pipeline } from "node:stream/promises";
import { Blocked } from "./results.ts";

export const REPO = resolve(import.meta.dirname, "../..");
export const ASSETS_DIR = join(REPO, "target", "e2e-assets");
export const DOWNLOADS_DIR = join(ASSETS_DIR, "downloads");

/** The resource catalog entry: the Linux x64 Eigen (CPU) build with no CPU feature requirement. */
const ENGINE_ENTRY = "linux-cpu";
const CATALOG = join(REPO, "crates", "lizzie-core", "resources", "catalog.json");

/** g170 6-block network (CC0 1.0, https://katagoarchive.org/g170/LICENSE.txt). */
export const NETWORK = {
  file: "g170-b6c96-s175395328-d26788732.bin.gz",
  url: "https://katagoarchive.org/g170/neuralnets/g170-b6c96-s175395328-d26788732.bin.gz",
  sha256: "0000000000000000000000000000000000000000000000000000000000000000",
};

export interface EngineAssets {
  /** The extracted AppImage's entry point: runs the bundled katago with its own libraries. */
  katago: string;
  network: string;
  /** KataGo's example GTP configuration from the release, which scenarios adapt. */
  gtpExample: string;
  /** `katago version`'s output. */
  version: string;
}

interface CatalogAsset {
  assetName: string;
  sha256: string;
  executable: string;
  executableSha256: string;
  releaseRepository: string;
  releaseTag: string;
}

/** The catalog entry, with its download address formed as the product forms it
 *  (`Catalog::asset_url`). */
export function engineAsset(): CatalogAsset & { url: string } {
  const catalog = JSON.parse(readFileSync(CATALOG, "utf8")) as { assets: Record<string, CatalogAsset> };
  const asset = catalog.assets[ENGINE_ENTRY];
  if (!asset) throw new Error(`the resource catalog has no ${ENGINE_ENTRY} entry`);
  return { ...asset, url: `https://github.com/${asset.releaseRepository}/releases/download/${asset.releaseTag}/${asset.assetName}` };
}

/** The CI cache key: the assets are the same exactly when both digests are. */
export function cacheKey(): string {
  return `e2e-assets-${engineAsset().sha256}-${NETWORK.sha256}`;
}

async function sha256(path: string): Promise<string> {
  const hash = createHash("sha256");
  await pipeline(createReadStream(path), hash);
  return hash.digest("hex");
}

/** `file` in the download directory, downloaded first when absent, with the pinned digest. A file
 *  whose digest differs is removed (so that no cache keeps it) and blocks the run. */
async function fetched(file: string, url: string, digest: string, log: (line: string) => void): Promise<string> {
  const path = join(DOWNLOADS_DIR, file);
  if (existsSync(path)) {
    log(`${file}: present`);
  } else {
    log(`${file}: downloading ${url}`);
    mkdirSync(DOWNLOADS_DIR, { recursive: true });
    const part = `${path}.part`;
    try {
      const response = await fetch(url, { signal: AbortSignal.timeout(180_000) });
      if (!response.ok || !response.body) throw new Error(`HTTP ${response.status}`);
      await pipeline(Readable.fromWeb(response.body), createWriteStream(part));
      renameSync(part, path);
    } catch (e) {
      rmSync(part, { force: true });
      throw new Blocked(`downloading ${file} failed: ${e instanceof Error ? e.message : String(e)}`);
    }
  }
  const actual = await sha256(path);
  if (actual !== digest) {
    rmSync(path, { force: true });
    throw new Blocked(`${file}: SHA-256 ${actual} does not match the pinned ${digest}`);
  }
  log(`${file}: SHA-256 verified`);
  return path;
}

function run(command: string, args: string[], cwd: string): string {
  const done = spawnSync(command, args, { cwd, encoding: "utf8", timeout: 60_000 });
  if (done.error || done.status !== 0) {
    throw new Blocked(`${command} ${args.join(" ")} failed: ${done.error?.message ?? done.stderr.trim()}`);
  }
  return done.stdout;
}

/** Downloads (when needed) and verifies both assets, then unpacks the engine afresh from the
 *  verified archive. The release's katago is an AppImage; it is extracted with its own
 *  `--appimage-extract`, so it runs without FUSE. */
export async function prepareAssets(log: (line: string) => void = () => {}): Promise<EngineAssets> {
  const asset = engineAsset();
  const zip = await fetched(asset.assetName, asset.url, asset.sha256, log);
  const network = await fetched(NETWORK.file, NETWORK.url, NETWORK.sha256, log);
  const dir = join(ASSETS_DIR, "katago");
  rmSync(dir, { recursive: true, force: true });
  mkdirSync(dir, { recursive: true });
  run("unzip", ["-q", zip, "-d", dir], dir);
  const appImage = join(dir, asset.executable);
  const actual = await sha256(appImage);
  if (actual !== asset.executableSha256) {
    throw new Blocked(`${asset.executable}: SHA-256 ${actual} does not match the catalog's ${asset.executableSha256}`);
  }
  run(appImage, ["--appimage-extract"], dir);
  const katago = join(dir, "squashfs-root", "AppRun");
  const version = run(katago, ["version"], dir).trim();
  log(`engine: ${version.split("\n")[0]}`);
  return { katago, network, gtpExample: join(dir, "default_gtp.cfg"), version };
}

if (import.meta.main) {
  if (process.argv.includes("--cache-key")) {
    console.log(cacheKey());
  } else {
    try {
      const assets = await prepareAssets((line) => console.log(line));
      console.log(assets.version);
    } catch (e) {
      console.error(e instanceof Blocked ? `BLOCKED: ${e.message}` : e);
      process.exitCode = 1;
    }
  }
}
