#!/usr/bin/env node
// Builds the distribution packages of the current checkout for one platform and architecture,
// gives them stable asset names and records their source commit, toolchain and SHA-256.
//
//   node tools/package.mjs [--identity formal|acceptance] [--target <rust triple>]
//                          [--out <dir>] [--update-pubkey <file>] [--allow-dirty]
//                          [--readboard-java-cache <dir>]
//
// Windows x64: NSIS installer and portable zip, both carrying the board synchronization helper
// (qiyi71w/readboard, pinned below) as `readboard/` next to the program; the portable zip also
// carries the portable marker. macOS arm64/x64: dmg
// (build each architecture with its --target on a Mac; an Apple Silicon Mac with Rosetta 2 builds
// both). Linux x64: deb and AppImage (build on Ubuntu 24.04, see tools/packaging/build-linux.sh).
// The macOS and Linux packages carry 棋盘同步工具(简易版) as the resource directory
// `readboard_java/` made by tools/readboard-java.mjs (its downloads kept in
// --readboard-java-cache, by default target/readboard_java/cache). The acceptance identity uses
// its own application identifier, binary and package names and contains the acceptance channel;
// the formal identity never does.
//
// Update signing (docs/updates.md): --update-pubkey builds the update public key into the
// program. When the Tauri CLI's private key variables are set (TAURI_SIGNING_PRIVATE_KEY or
// TAURI_SIGNING_PRIVATE_KEY_PATH, with TAURI_SIGNING_PRIVATE_KEY_PASSWORD), the packages the
// program updates itself from (NSIS installer, portable zip, macOS `.app.tar.gz`, AppImage, deb)
// are signed for this version and listed in `<prefix>.update.json` for tools/update-manifest.mjs.

import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { Readable } from "node:stream";
import { pipeline } from "node:stream/promises";
import { fileURLToPath } from "node:url";
import { prepareReadboardJava } from "./readboard-java.mjs";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const tauriDir = path.join(root, "src-tauri");
const ACCEPTANCE_CONFIG = path.join(tauriDir, "tauri.acceptance.conf.json");

// `readboardJava`: the platform's packages carry 棋盘同步工具(简易版) (tools/readboard-java.mjs).
const PLATFORMS = {
  "x86_64-pc-windows-msvc": { os: "windows", arch: "x64", bundles: ["nsis"] },
  "aarch64-apple-darwin": { os: "macos", arch: "arm64", bundles: ["dmg"], readboardJava: true },
  "x86_64-apple-darwin": { os: "macos", arch: "x64", bundles: ["dmg"], readboardJava: true },
  "x86_64-unknown-linux-gnu": { os: "linux", arch: "x64", bundles: ["deb", "appimage"], readboardJava: true },
};
const HOST_TRIPLES = {
  "win32-x64": "x86_64-pc-windows-msvc",
  "darwin-arm64": "aarch64-apple-darwin",
  "darwin-x64": "x86_64-apple-darwin",
  "linux-x64": "x86_64-unknown-linux-gnu",
};
// The board synchronization helper of the Windows packages: the release asset of
// qiyi71w/readboard, with the size and SHA-256 of the release's `.sha256` file.
const READBOARD = {
  version: "v3.2.0",
  asset: "readboard-webview2-v3.2.0.zip",
  size: 126901426,
  sha256: "6abb1c2764fe14f72f77a2444d314e037d1d1e95c6c95974cd6c9c67de6e9512",
};
// The portable zip's marker file (lizzie_core::storage::portable::MARKER).
const PORTABLE_MARKER = ".lizzieyzy-next-portable";

function fail(message) {
  console.error(`package: ${message}`);
  process.exit(1);
}

function parseArgs(argv) {
  const options = { identity: "formal", target: null, out: path.join(root, "target", "packages"), updatePubkey: null, allowDirty: false, readboardJavaCache: undefined };
  for (let i = 0; i < argv.length; i++) {
    const value = () => argv[++i] ?? fail(`${argv[i - 1]} needs a value`);
    switch (argv[i]) {
      case "--identity": options.identity = value(); break;
      case "--target": options.target = value(); break;
      case "--out": options.out = path.resolve(value()); break;
      case "--update-pubkey": options.updatePubkey = path.resolve(value()); break;
      case "--allow-dirty": options.allowDirty = true; break;
      case "--readboard-java-cache": options.readboardJavaCache = path.resolve(value()); break;
      default: fail(`unknown argument ${argv[i]}`);
    }
  }
  if (!["formal", "acceptance"].includes(options.identity)) fail("--identity is formal or acceptance");
  return options;
}

function run(file, args, opts = {}) {
  return execFileSync(file, args, { cwd: root, encoding: "utf8", ...opts });
}

function tryVersion(file, args) {
  try {
    return run(file, args, { stdio: ["ignore", "pipe", "ignore"] }).trim();
  } catch {
    return null;
  }
}

function sha256(file) {
  return createHash("sha256").update(fs.readFileSync(file)).digest("hex");
}

/** The single file with this extension in a bundle directory. */
function single(dir, extension) {
  const found = fs.existsSync(dir) ? fs.readdirSync(dir).filter((f) => f.endsWith(extension)) : [];
  if (found.length !== 1) fail(`expected one ${extension} in ${dir}, found ${found.length}`);
  return path.join(dir, found[0]);
}

/** Windows' own bsdtar: it reads and writes zip archives; Git's GNU tar earlier on PATH cannot. */
function windowsTar() {
  return path.join(process.env.SystemRoot ?? "C:\\Windows", "System32", "tar.exe");
}

/** The pinned helper archive, downloaded once into target/readboard and checked by size and SHA-256. */
async function readboardArchive() {
  const dir = path.join(root, "target", "readboard");
  const file = path.join(dir, READBOARD.asset);
  const valid = () => fs.existsSync(file) && fs.statSync(file).size === READBOARD.size && sha256(file) === READBOARD.sha256;
  if (valid()) return file;
  fs.mkdirSync(dir, { recursive: true });
  const url = `https://github.com/qiyi71w/readboard/releases/download/${READBOARD.version}/${READBOARD.asset}`;
  console.log(`package: downloading ${url}`);
  const response = await fetch(url);
  if (!response.ok || !response.body) fail(`download ${url}: HTTP ${response.status}`);
  const partial = `${file}.part`;
  await pipeline(Readable.fromWeb(response.body), fs.createWriteStream(partial));
  fs.renameSync(partial, file);
  if (!valid()) {
    fs.rmSync(file, { force: true });
    fail(`${READBOARD.asset} does not have the pinned size ${READBOARD.size} and SHA-256 ${READBOARD.sha256}`);
  }
  return file;
}

/**
 * The helper's files, extracted afresh from the archive: the archive root, or its single
 * top-level directory (the layouts the hosted-update installer accepts). It must hold
 * readboard.exe, which the program looks for in `<resources>/readboard/`.
 */
function readboardDirectory(archive) {
  const dir = path.join(root, "target", "readboard", READBOARD.version);
  fs.rmSync(dir, { recursive: true, force: true });
  fs.mkdirSync(dir, { recursive: true });
  run(windowsTar(), ["-x", "-f", archive, "-C", dir]);
  const entries = fs.readdirSync(dir);
  const top = entries.length === 1 && fs.statSync(path.join(dir, entries[0])).isDirectory() ? path.join(dir, entries[0]) : dir;
  if (!fs.existsSync(path.join(top, "readboard.exe"))) fail(`${READBOARD.asset} has no readboard.exe`);
  return top;
}

/**
 * Adds `dir` to an AppImage as `<resource dir>/<name>` (`usr/lib/<product>/` in the AppDir),
 * copied with its permissions and links: the AppImage is unpacked and packed again with the
 * appimagetool of the Tauri CLI's AppImage plugin and the AppImage's own runtime. Unpacking
 * creates every directory as 0700; the AppDir is made readable (and its directories enterable)
 * by everyone again before packing, since the packed image keeps these modes and is mounted for
 * other users than the one who packed it.
 */
function addToAppImage(appImage, dir, name) {
  const plugin = path.join(process.env.XDG_CACHE_HOME || path.join(os.homedir(), ".cache"), "tauri", "linuxdeploy-plugin-appimage.AppImage");
  if (!fs.existsSync(plugin)) fail(`${plugin} is missing (the Tauri CLI downloads it to make an AppImage)`);
  const work = fs.mkdtempSync(path.join(path.dirname(appImage), ".add-"));
  const quiet = { stdio: ["ignore", "ignore", "inherit"] };
  run(appImage, ["--appimage-extract"], { cwd: work, ...quiet });
  const appDir = path.join(work, "squashfs-root");
  const resourceDir = path.join(appDir, "usr", "lib", config.productName);
  fs.mkdirSync(resourceDir, { recursive: true });
  run("cp", ["-a", dir, path.join(resourceDir, name)]);
  run("chmod", ["-R", "a+rX", appDir]);
  const offset = Number(run(appImage, ["--appimage-offset"]).trim());
  const runtime = Buffer.alloc(offset);
  const fd = fs.openSync(appImage, "r");
  fs.readSync(fd, runtime, 0, offset, 0);
  fs.closeSync(fd);
  fs.writeFileSync(path.join(work, "runtime"), runtime);
  const tool = path.join(work, "appimagetool");
  fs.mkdirSync(tool);
  run(plugin, ["--appimage-extract"], { cwd: tool, ...quiet });
  const packed = path.join(work, path.basename(appImage));
  run(path.join(tool, "squashfs-root", "appimagetool-prefix", "AppRun"), ["--no-appstream", "--runtime-file", path.join(work, "runtime"), appDir, packed], {
    ...quiet,
    env: { ...process.env, ARCH: triple.split("-")[0] },
  });
  fs.renameSync(packed, appImage);
  fs.rmSync(work, { recursive: true, force: true });
}

/**
 * Names the deb's package `name` (the binary's name, also the command): the Tauri CLI names it
 * after the product name in kebab case (`lizzie-yzy-next`). Only the control file's `Package`
 * field changes; the package is rebuilt in place with the same compression.
 */
function renameDebPackage(deb, name) {
  const work = fs.mkdtempSync(path.join(path.dirname(deb), ".deb-"));
  const tree = path.join(work, "tree");
  run("dpkg-deb", ["--raw-extract", deb, tree]);
  const control = path.join(tree, "DEBIAN", "control");
  fs.writeFileSync(control, fs.readFileSync(control, "utf8").replace(/^Package: .*$/m, `Package: ${name}`));
  run("dpkg-deb", ["--root-owner-group", "-Zgzip", "--build", tree, deb], { stdio: ["ignore", "ignore", "inherit"] });
  fs.rmSync(work, { recursive: true, force: true });
}

const options = parseArgs(process.argv.slice(2));
const triple = options.target ?? HOST_TRIPLES[`${process.platform}-${process.arch}`];
const platform = PLATFORMS[triple];
if (!platform) fail(`unsupported platform ${triple ?? `${process.platform}-${process.arch}`}`);

const commit = run("git", ["rev-parse", "HEAD"]).trim();
const dirty = run("git", ["status", "--porcelain"]).trim() !== "";
if (dirty && !options.allowDirty) fail("the working tree has changes; commit them or pass --allow-dirty");

const base = JSON.parse(fs.readFileSync(path.join(tauriDir, "tauri.conf.json"), "utf8"));
const config = options.identity === "acceptance" ? { ...base, ...JSON.parse(fs.readFileSync(ACCEPTANCE_CONFIG, "utf8")) } : base;
const assetPrefix = `${config.mainBinaryName}_${config.version}_${platform.os}-${platform.arch}`;
const tauriCli = path.join(root, "node_modules", "@tauri-apps", "cli", "tauri.js");

// The update key. The private key stays in the Tauri CLI's environment: it is never passed as an
// argument or written out.
const updatePubkey = options.updatePubkey ? fs.readFileSync(options.updatePubkey, "utf8").trim() : (config.plugins?.updater?.pubkey ?? "");
const signing = Boolean(process.env.TAURI_SIGNING_PRIVATE_KEY || process.env.TAURI_SIGNING_PRIVATE_KEY_PATH);
if (signing && !updatePubkey) fail("signing updates needs the update public key: pass --update-pubkey");

const releaseDir = path.join(root, "target", options.target ?? "", "release");
const bundleDir = path.join(releaseDir, "bundle");
// Bundle directories keep files from earlier builds; start empty so only this build is collected.
for (const kind of [...platform.bundles, "appimage_deb", "macos"]) fs.rmSync(path.join(bundleDir, kind), { recursive: true, force: true });

// Windows packages carry the helper as a resource directory `readboard/` (next to the program).
const readboardDir = platform.os === "windows" ? readboardDirectory(await readboardArchive()) : null;
// macOS and Linux packages carry 棋盘同步工具(简易版) as the resource directory `readboard_java/`
// (in the app bundle's Contents/Resources on macOS), made afresh for this target from the pinned
// inputs.
let readboardJava = null;
if (platform.readboardJava) {
  try {
    readboardJava = await prepareReadboardJava({
      target: triple,
      out: path.join(root, "target", "readboard_java", triple, "readboard_java"),
      cache: options.readboardJavaCache,
    });
  } catch (e) {
    fail(e instanceof Error ? e.message : String(e));
  }
}
const resources = {};
if (readboardDir) resources[`${readboardDir.split(path.sep).join("/")}/`] = "readboard/";
if (readboardJava) resources[`${readboardJava.dir}/`] = "readboard_java/";

// The macOS update package is made from the app bundle; without `app` among the requested
// bundles the Tauri CLI deletes it once the dmg is made.
const bundles = signing && platform.os === "macos" ? ["app", ...platform.bundles] : platform.bundles;
// linuxdeploy, which makes the AppImage, resolves and rewrites the libraries of every ELF file in
// the AppDir and stops at the tool's Java runtime (its libraries find libjvm.so through the java
// launcher, not their search path). The AppImage is bundled from the same build without the
// resource instead, and readboard_java/ is added to it unchanged afterwards.
const appImageLater = Boolean(readboardJava) && bundles.includes("appimage");
const shared = [];
if (options.target) shared.push("--target", options.target);
if (options.identity === "acceptance") shared.push("--config", ACCEPTANCE_CONFIG, "--features", "acceptance");
if (options.updatePubkey) shared.push("--config", JSON.stringify({ plugins: { updater: { pubkey: updatePubkey } } }));
const resourceArgs = Object.keys(resources).length ? ["--config", JSON.stringify({ bundle: { resources } })] : [];
const built = appImageLater ? bundles.filter((b) => b !== "appimage") : bundles;
run(process.execPath, [tauriCli, "build", "--ci", "--bundles", built.join(","), ...shared, ...resourceArgs], { stdio: "inherit" });
if (appImageLater) {
  run(process.execPath, [tauriCli, "bundle", "--ci", "--bundles", "appimage", ...shared], { stdio: "inherit" });
  addToAppImage(single(path.join(bundleDir, "appimage"), ".AppImage"), readboardJava.dir, "readboard_java");
}

fs.mkdirSync(options.out, { recursive: true });
const assets = [];
function publish(source, suffix, form) {
  const file = `${assetPrefix}${suffix}`;
  fs.copyFileSync(source, path.join(options.out, file));
  assets.push({ file, form });
}

for (const kind of platform.bundles) {
  switch (kind) {
    case "nsis": publish(single(path.join(bundleDir, "nsis"), ".exe"), "-setup.exe", "nsis"); break;
    case "dmg": publish(single(path.join(bundleDir, "dmg"), ".dmg"), ".dmg", "dmg"); break;
    case "deb": {
      const deb = single(path.join(bundleDir, "deb"), ".deb");
      renameDebPackage(deb, config.mainBinaryName);
      publish(deb, ".deb", "deb");
      break;
    }
    case "appimage": publish(single(path.join(bundleDir, "appimage"), ".AppImage"), ".AppImage", "appimage"); break;
  }
}

if (platform.os === "windows") {
  // Portable zip: one folder with the program, the board synchronization helper, the licence and
  // the portable marker, which keeps the program's data in the folder's `user-data/`
  // (lizzie_core::storage::portable::MARKER). The installer has no marker: its data stays in the
  // per-user directories of the identity.
  const staging = fs.mkdtempSync(path.join(options.out, ".portable-"));
  const folder = path.join(staging, config.productName);
  fs.mkdirSync(folder);
  fs.copyFileSync(path.join(releaseDir, `${config.mainBinaryName}.exe`), path.join(folder, `${config.mainBinaryName}.exe`));
  fs.cpSync(readboardDir, path.join(folder, "readboard"), { recursive: true });
  fs.copyFileSync(path.join(root, "LICENSE.txt"), path.join(folder, "LICENSE.txt"));
  fs.writeFileSync(path.join(folder, PORTABLE_MARKER), "");
  const file = `${assetPrefix}-portable.zip`;
  const zip = path.join(options.out, file);
  fs.rmSync(zip, { force: true });
  run(windowsTar(), ["-a", "-c", "-f", zip, "-C", staging, config.productName]);
  fs.rmSync(staging, { recursive: true, force: true });
  const marker = `${config.productName}/${PORTABLE_MARKER}`;
  if (!run(windowsTar(), ["-t", "-f", zip]).split(/\r?\n/).includes(marker)) fail(`${file} has no ${marker}`);
  assets.push({ file, form: "portable-zip" });
}

// The macOS update package: the app bundle as the `.app.tar.gz` the updater unpacks.
// COPYFILE_DISABLE keeps macOS tar from adding `._` metadata entries.
if (signing && platform.os === "macos") {
  const file = `${assetPrefix}.app.tar.gz`;
  run("tar", ["-czf", path.join(options.out, file), "-C", path.join(bundleDir, "macos"), `${config.productName}.app`], { env: { ...process.env, COPYFILE_DISABLE: "1" } });
  assets.push({ file, form: "app" });
}

for (const asset of assets) {
  const file = path.join(options.out, asset.file);
  asset.size = fs.statSync(file).size;
  asset.sha256 = sha256(file);
}

// Update entries, keyed `{os}-{arch}-{form}` as the program asks for them. The dmg is not an
// update package: a macOS app updates from its `.app.tar.gz`.
const UPDATE_OS = { windows: "windows", macos: "darwin", linux: "linux" };
const UPDATE_ARCH = { x64: "x86_64", arm64: "aarch64" };
const UPDATE_FORM = { nsis: "nsis", app: "app", appimage: "appimage", "portable-zip": "zip", deb: "deb" };
if (signing) {
  const platforms = {};
  for (const asset of assets.filter((a) => UPDATE_FORM[a.form])) {
    const file = path.join(options.out, asset.file);
    run(process.execPath, [tauriCli, "signer", "sign", "--app-version", config.version, file], { stdio: ["ignore", "ignore", "inherit"] });
    asset.signature = `${asset.file}.sig`;
    platforms[`${UPDATE_OS[platform.os]}-${UPDATE_ARCH[platform.arch]}-${UPDATE_FORM[asset.form]}`] = {
      file: asset.file,
      size: asset.size,
      signature: fs.readFileSync(`${file}.sig`, "utf8").trim(),
    };
  }
  fs.writeFileSync(path.join(options.out, `${assetPrefix}.update.json`), JSON.stringify({ version: config.version, platforms }, null, 2) + "\n");
}

const manifest = {
  product: config.productName,
  identity: options.identity,
  identifier: config.identifier,
  version: config.version,
  os: platform.os,
  arch: platform.arch,
  target: triple,
  source: { commit, dirty },
  toolchain: {
    rustc: tryVersion("rustc", ["--version"]),
    node: process.version,
    tauriCli: JSON.parse(fs.readFileSync(path.join(root, "node_modules", "@tauri-apps", "cli", "package.json"), "utf8")).version,
  },
  update: { pubkey: updatePubkey || null, signed: signing },
  assets,
  bundled: {
    ...(readboardDir && { readboard: { version: READBOARD.version, asset: READBOARD.asset, size: READBOARD.size, sha256: READBOARD.sha256 } }),
    ...(readboardJava && { readboardJava: readboardJava.bundled }),
  },
};
fs.writeFileSync(path.join(options.out, `${assetPrefix}.manifest.json`), JSON.stringify(manifest, null, 2) + "\n");
fs.writeFileSync(path.join(options.out, `${assetPrefix}.sha256`), assets.map((a) => `${a.sha256}  ${a.file}\n`).join(""));
for (const asset of assets) console.log(`${asset.sha256}  ${asset.file}`);
console.log(`package: ${options.identity} ${platform.os}-${platform.arch} from ${commit}${dirty ? " (dirty)" : ""} -> ${options.out}`);
