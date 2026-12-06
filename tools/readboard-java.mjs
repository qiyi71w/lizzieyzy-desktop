#!/usr/bin/env node
// Prepares 棋盘同步工具(简易版) for one target platform: a `readboard_java/` directory with the
// tool's jar and help documents, a Java runtime made for it with jlink, and its provenance and
// licence files. The program finds the directory next to itself (`<program dir>/readboard_java`),
// in its working directory or in its resource directory.
//
//   node tools/readboard-java.mjs [--target <rust triple>] [--out <dir>] [--cache <dir>]
//
// --target  the platform the runtime is for; the host by default. jlink runs from that
//           platform's JDK, so the target is the host, or for macOS x64 also an Apple Silicon
//           Mac, which runs the x64 JDK under Rosetta 2. A macOS runtime's executables and
//           libraries are signed ad hoc, so the app bundle carrying it verifies as a whole.
// --out     the `readboard_java` directory to (re)create; by default `target/debug/readboard_java`,
//           next to the development and acceptance builds' program.
// --cache   where the pinned downloads are kept; by default `target/readboard_java/cache`.
//
// The inputs are pinned: the jar and help documents from yzyray/lizzieyzy (the author's own
// GPL-3.0 repository), and an official Eclipse Temurin JDK archive per platform. Each is
// downloaded once, then checked by size and SHA-256 before every use. The jar is copied as it is,
// never modified or rebuilt. prepareReadboardJava() takes the target and the directory to fill,
// for a package as for a development build.

import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { Readable } from "node:stream";
import { pipeline } from "node:stream/promises";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const LICENSES = path.join(root, "tools", "readboard-java", "licenses");

/** Where the tool comes from (provenance and the manifest's `bundled` record). */
export const UPSTREAM = {
  repository: "yzyray/lizzieyzy",
  commit: "fe0971259a20ea6ca52598f724297fd1c928a090",
  path: "src/main/resources/assets/readboard_java",
  author: "yzyray",
  source: "https://github.com/yzyray/readboard_Boofcv",
  version: "1.6.2",
};

export const JAR = "readboard-1.6.2-shaded.jar";

/** The tool's files at UPSTREAM, by size and SHA-256. */
export const FILES = [
  { name: JAR, size: 16619565, sha256: "68c68e4022388339767ace31ae352d2c43e9bc5c46972a7904478759f0b7e8fa" },
  { name: "help.docx", size: 577315, sha256: "7ffcc428ce2ea3146159004cf92387de5455511f06b2bbd6b9d64636afd6b748" },
  { name: "help_en.docx", size: 589560, sha256: "b15c625b21e7898d117b61be6246966eb32393ada2977d5a8ee5a4d4874a1837" },
  { name: "help_jp.docx", size: 760516, sha256: "c6aee922d9ca6e91b0fc33125542951feae5a3a26cc5f66587d29b81cb61ffb0" },
];

/** The JDK archive each target's runtime is made from: Eclipse Temurin, one release for every
 *  platform. Temurin 25 rather than 21: its java.awt.Robot can click through the RemoteDesktop
 *  portal in a Linux Wayland session (JDK-8351907), which the tool's two-way sync needs there. */
const TEMURIN = "25.0.5.1+2";
const TEMURIN_MAJOR = TEMURIN.split(".")[0];
export const RUNTIMES = {
  "x86_64-unknown-linux-gnu": {
    asset: "OpenJDK25U-jdk_x64_linux_hotspot_25.0.5.1_2.tar.gz",
    size: 141362230,
    sha256: "760f91b22c3efc9bd1b64ff950598231be82928cc807e30691a0e7a2995a62c0",
  },
  "aarch64-apple-darwin": {
    asset: "OpenJDK25U-jdk_aarch64_mac_hotspot_25.0.5.1_2.tar.gz",
    size: 136452381,
    sha256: "248353ea41be39d5d2c1c67c7ce0ae4d1668966aacd0c5308464bc1be42f677b",
  },
  "x86_64-apple-darwin": {
    asset: "OpenJDK25U-jdk_x64_mac_hotspot_25.0.5.1_2.tar.gz",
    size: 120339006,
    sha256: "b4b96fb7b9babd1b4faab1238e1835d0d7dd77b0690d220643c749a9ac00db36",
  },
};

const HOST_TRIPLES = {
  "darwin-arm64": "aarch64-apple-darwin",
  "darwin-x64": "x86_64-apple-darwin",
  "linux-x64": "x86_64-unknown-linux-gnu",
};

/** Hosts besides the target itself that run the target's JDK: an Apple Silicon Mac runs the
 *  macOS x64 JDK under Rosetta 2. */
const ALSO_MADE_ON = { "x86_64-apple-darwin": ["aarch64-apple-darwin"] };

/** The libraries the jar carries (its `META-INF/maven` records and the version classes of those
 *  without one), with their licences and the file in `licenses/` holding each licence text. */
const THIRD_PARTY = [
  ["BoofCV 0.38, DeepBoof 0.5.1, GeoRegression 0.24, DDogleg 0.20, EJML 0.41, pabeles concurrency", "Apache-2.0", "Apache-2.0.txt"],
  ["Apache Commons IO 2.6, Apache Commons Compress 1.20", "Apache-2.0", "Apache-2.0.txt, NOTICE-commons-io.txt"],
  ["zip4j 2.8.0, jarchivelib 1.1.0, SnakeYAML 1.23, JetBrains annotations", "Apache-2.0", "Apache-2.0.txt"],
  ["Trove 3.0.3 (net.sf.trove4j)", "LGPL-2.1; HashFunctions and PrimeFinder under the CERN notice", "LGPL-2.1.txt, Trove-CERN-NOTICE.txt"],
  ["Protocol Buffers for Java 3.17.3", "BSD-3-Clause", "BSD-3-Clause-protobuf.txt"],
  ["Caffe message classes (DeepBoof's Caffe import)", "BSD-2-Clause", "BSD-2-Clause-Caffe.txt"],
  ["JSON in Java 20180130 (org.json)", "JSON License", "JSON.txt"],
  ["Project Lombok", "MIT", "MIT-Lombok.txt"],
  ["ASM (inside Lombok)", "BSD-3-Clause", "BSD-3-Clause-ASM.txt"],
  ["JSR-250 Common Annotations 1.0 (javax.annotation:jsr250-api)", "CDDL-1.0", "CDDL-1.0.txt"],
];

function fail(message) {
  throw new Error(`readboard-java: ${message}`);
}

function sha256(file) {
  return createHash("sha256").update(fs.readFileSync(file)).digest("hex");
}

function matches(file, pin) {
  return fs.existsSync(file) && fs.statSync(file).size === pin.size && sha256(file) === pin.sha256;
}

/** `pin` from `url`, kept in `cache` and checked by size and SHA-256. */
async function pinned(cache, name, url, pin) {
  const file = path.join(cache, name);
  if (matches(file, pin)) return file;
  fs.mkdirSync(cache, { recursive: true });
  console.log(`readboard-java: downloading ${url}`);
  const response = await fetch(url);
  if (!response.ok || !response.body) fail(`download ${url}: HTTP ${response.status}`);
  const partial = `${file}.part`;
  await pipeline(Readable.fromWeb(response.body), fs.createWriteStream(partial));
  fs.renameSync(partial, file);
  if (!matches(file, pin)) {
    fs.rmSync(file, { force: true });
    fail(`${name} does not have the pinned size ${pin.size} and SHA-256 ${pin.sha256}`);
  }
  return file;
}

/** The JDK unpacked once per archive: its home (the archive's top directory, or its
 *  `Contents/Home` on macOS). */
function jdkHome(cache, archive, pin) {
  const dir = path.join(cache, `jdk-${pin.sha256.slice(0, 16)}`);
  const done = path.join(dir, ".unpacked");
  if (!fs.existsSync(done)) {
    fs.rmSync(dir, { recursive: true, force: true });
    fs.mkdirSync(dir, { recursive: true });
    execFileSync("tar", ["-xzf", archive, "-C", dir], { stdio: "inherit" });
    fs.writeFileSync(done, "");
  }
  const top = fs.readdirSync(dir).filter((f) => !f.startsWith("."));
  if (top.length !== 1) fail(`${pin.asset} has ${top.length} top-level entries`);
  const home = [path.join(dir, top[0]), path.join(dir, top[0], "Contents", "Home")].find((h) => fs.existsSync(path.join(h, "bin", "jlink")));
  if (!home) fail(`${pin.asset} has no bin/jlink`);
  return home;
}

function tool(home, name, args) {
  return execFileSync(path.join(home, "bin", name), args, { encoding: "utf8" });
}

/** The modules the jar needs, as jdeps reports them. */
function modules(home, jar) {
  const out = tool(home, "jdeps", ["--ignore-missing-deps", "--multi-release", TEMURIN_MAJOR, "--print-module-deps", jar]).trim().split("\n").pop();
  const list = out.split(",").map((m) => m.trim()).filter(Boolean);
  if (!list.includes("java.desktop")) fail(`jdeps found no java.desktop in ${out}`);
  return list;
}

/** The jar's own licence files (Apache-2.0 and Commons IO's notice in META-INF, Lombok's MIT
 *  licence at its root), copied out of it unchanged. */
function jarLicenses(home, jar, into) {
  const scratch = fs.mkdtempSync(path.join(into, ".jar-"));
  execFileSync(path.join(home, "bin", "jar"), ["xf", jar, "META-INF/LICENSE.txt", "META-INF/NOTICE.txt", "LICENSE"], { cwd: scratch });
  fs.copyFileSync(path.join(scratch, "META-INF", "LICENSE.txt"), path.join(into, "Apache-2.0.txt"));
  fs.copyFileSync(path.join(scratch, "META-INF", "NOTICE.txt"), path.join(into, "NOTICE-commons-io.txt"));
  fs.copyFileSync(path.join(scratch, "LICENSE"), path.join(into, "MIT-Lombok.txt"));
  fs.rmSync(scratch, { recursive: true, force: true });
}

function provenance(target, runtime, mods, licenseSha) {
  const lines = [
    "棋盘同步工具(简易版) / Board synchronization tool (Simplified)",
    "",
    `Author: ${UPSTREAM.author}. Source code: ${UPSTREAM.source} (main class boardsync.BoardSyncTool).`,
    `Copied without modification from ${UPSTREAM.repository} (https://github.com/${UPSTREAM.repository}),`,
    `commit ${UPSTREAM.commit}, ${UPSTREAM.path}/:`,
    ...FILES.flatMap((f) => [`  ${f.name}`, `    size ${f.size}, sha256 ${f.sha256}`]),
    "",
    `The jar is distributed by its copyright holder in ${UPSTREAM.repository}, a repository licensed`,
    "under the GNU General Public License version 3; LizzieYzy Next 2 redistributes it under the",
    `same licence. LICENSE-GPL-3.0.txt is that licence text (sha256 ${licenseSha}), identical to`,
    `LICENSE.txt of ${UPSTREAM.repository} at the commit above.`,
    "",
    "Libraries inside the jar and their licences (texts in licenses/):",
    ...THIRD_PARTY.map(([what, licence, file]) => `  ${what}: ${licence} (${file})`),
    "",
    `runtime/ is a Java runtime made with jlink from Eclipse Temurin ${TEMURIN} (${target}),`,
    `archive ${runtime.asset}, size ${runtime.size}, sha256 ${runtime.sha256},`,
    `with the modules jdeps reports for the jar: ${mods.join(", ")}.`,
    ...(target.endsWith("-apple-darwin") ? ["Its executables and libraries are signed ad hoc in place of the JDK's own signatures."] : []),
    "Its licence (GNU General Public License version 2 with the Classpath Exception) and the",
    "notices of its components are in runtime/legal/.",
    "",
  ];
  return lines.join("\n");
}

/** Signs every Mach-O file under `dir` (the runtime's executables and libraries) ad hoc, in place
 *  of the JDK's Developer ID signatures, without the hardened runtime: the app bundle carrying
 *  them is ad-hoc signed as well, and `codesign --verify --deep --strict` then holds for it. */
function signAdHoc(dir) {
  const machO = [];
  const head = Buffer.alloc(4);
  for (const entry of fs.readdirSync(dir, { recursive: true, withFileTypes: true })) {
    if (!entry.isFile()) continue;
    const file = path.join(entry.parentPath, entry.name);
    const fd = fs.openSync(file, "r");
    const read = fs.readSync(fd, head, 0, 4, 0);
    fs.closeSync(fd);
    if (read === 4 && head.readUInt32LE(0) === 0xfeedfacf) machO.push(file);
  }
  if (!machO.some((f) => path.basename(f) === "java")) fail(`no Mach-O java found in ${dir}`);
  execFileSync("codesign", ["--force", "--sign", "-", ...machO], { stdio: ["ignore", "ignore", "inherit"] });
}

/**
 * Makes `out` the tool's directory for `target`: jar, help documents, `runtime/`, PROVENANCE.txt,
 * LICENSE-GPL-3.0.txt and `licenses/`. Returns the directory and the record the package
 * manifest lists under `bundled.readboardJava`.
 */
export async function prepareReadboardJava({ target = HOST_TRIPLES[`${process.platform}-${process.arch}`], out, cache } = {}) {
  const runtime = RUNTIMES[target];
  if (!runtime) fail(`no pinned Java runtime for ${target ?? `${process.platform}-${process.arch}`}`);
  const host = HOST_TRIPLES[`${process.platform}-${process.arch}`];
  if (host !== target && !ALSO_MADE_ON[target]?.includes(host)) fail(`the runtime for ${target} is made on that platform (this is ${host ?? process.platform})`);
  out = path.resolve(out ?? path.join(root, "target", "debug", "readboard_java"));
  cache = path.resolve(cache ?? path.join(root, "target", "readboard_java", "cache"));

  const raw = `https://raw.githubusercontent.com/${UPSTREAM.repository}/${UPSTREAM.commit}/${UPSTREAM.path}`;
  const files = [];
  for (const f of FILES) files.push(await pinned(path.join(cache, "upstream"), f.name, `${raw}/${f.name}`, f));
  const release = `https://github.com/adoptium/temurin${TEMURIN_MAJOR}-binaries/releases/download/jdk-${encodeURIComponent(TEMURIN)}/${runtime.asset}`;
  const archive = await pinned(cache, runtime.asset, release, runtime);
  const home = jdkHome(cache, archive, runtime);
  const jar = files[0];
  const mods = modules(home, jar);

  // Built beside `out` and swapped in, so a failed run leaves the previous directory intact.
  fs.mkdirSync(path.dirname(out), { recursive: true });
  const staging = `${out}.partial`;
  fs.rmSync(staging, { recursive: true, force: true });
  fs.mkdirSync(staging);
  for (const file of files) fs.copyFileSync(file, path.join(staging, path.basename(file)));
  tool(home, "jlink", [
    "--add-modules", mods.join(","),
    "--strip-debug", "--no-man-pages", "--no-header-files", "--compress=zip-6",
    "--output", path.join(staging, "runtime"),
  ]);
  // jlink leaves some files read-only (runtime/legal/); the Tauri build copies the resource
  // directory over its copy from the previous build and cannot replace those, so a second package
  // build in the same checkout would fail. Owner write permission is added; nothing else changes.
  for (const entry of fs.readdirSync(path.join(staging, "runtime"), { recursive: true, withFileTypes: true })) {
    const file = path.join(entry.parentPath, entry.name);
    if (entry.isFile() || entry.isDirectory()) fs.chmodSync(file, fs.statSync(file).mode | 0o200);
  }
  if (target.endsWith("-apple-darwin")) signAdHoc(path.join(staging, "runtime"));
  const licenses = path.join(staging, "licenses");
  fs.mkdirSync(licenses);
  for (const name of fs.readdirSync(LICENSES)) fs.copyFileSync(path.join(LICENSES, name), path.join(licenses, name));
  jarLicenses(home, jar, licenses);
  const gpl = path.join(root, "LICENSE.txt");
  fs.copyFileSync(gpl, path.join(staging, "LICENSE-GPL-3.0.txt"));
  fs.writeFileSync(path.join(staging, "PROVENANCE.txt"), provenance(target, runtime, mods, sha256(gpl)));
  // The runtime must start before the directory counts as prepared.
  execFileSync(path.join(staging, "runtime", "bin", "java"), ["-version"], { stdio: ["ignore", "ignore", "pipe"] });
  fs.rmSync(out, { recursive: true, force: true });
  fs.renameSync(staging, out);

  return {
    dir: out,
    bundled: {
      version: UPSTREAM.version,
      source: { repository: UPSTREAM.repository, commit: UPSTREAM.commit, path: UPSTREAM.path },
      files: FILES.map(({ name, size, sha256 }) => ({ name, size, sha256 })),
      runtime: { vendor: "Eclipse Temurin", version: TEMURIN, asset: runtime.asset, size: runtime.size, sha256: runtime.sha256, modules: mods },
    },
  };
}

function parseArgs(argv) {
  const options = {};
  for (let i = 0; i < argv.length; i++) {
    const value = () => argv[++i] ?? fail(`${argv[i - 1]} needs a value`);
    switch (argv[i]) {
      case "--target": options.target = value(); break;
      case "--out": options.out = value(); break;
      case "--cache": options.cache = value(); break;
      default: fail(`unknown argument ${argv[i]}`);
    }
  }
  return options;
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try {
    const { dir, bundled } = await prepareReadboardJava(parseArgs(process.argv.slice(2)));
    console.log(JSON.stringify(bundled, null, 2));
    console.log(`readboard-java: ${dir}`);
  } catch (e) {
    console.error(e instanceof Error ? e.message : e);
    process.exit(1);
  }
}
