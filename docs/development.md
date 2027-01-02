# Development

Requirements: Rust (stable), Node.js 22+, and the [Tauri 2 system
prerequisites](https://v2.tauri.app/start/prerequisites/) for your platform.

```sh
npm install
npx tauri dev                       # run with hot reload
npx tauri build --no-bundle         # release binary in target/release
npm run typecheck                   # TypeScript
npm test                            # UI tests in ui/tests (Node 22.18+ runs them as TypeScript)
cargo test --workspace              # core tests (records, browsing, saving, engine protocol, contract)
node tools/cargo-test.mjs           # the same tests, test binaries run four at a time
cargo clippy --workspace --all-targets
```

`tools/cargo-test.mjs` takes `cargo test`'s selection arguments (`-p lizzie-core`,
`--test panels`, `--features …`) and passes the arguments after `--` to every test binary. Each
binary runs in its own process from its package directory, as under `cargo test`; at most four run
at once (`--jobs N`), longest first by the durations recorded in `target/cargo-test-durations.json`.
Starting every binary together makes the timing-sensitive tests fail. It reports every failing
binary with its output and exits non-zero, like `cargo test --no-fail-fast`.

Every pull request and every push to `main` runs `.github/workflows/checks.yml` on Ubuntu:
`npm run build` (TypeScript, then the frontend bundle the Rust build embeds), `npm test`,
`node tools/cargo-test.mjs --locked` and `cargo clippy --workspace --all-targets --locked`, plus
actionlint with shellcheck over the workflows. The same build, Rust tests and clippy also run on
Windows (`windows-2025`) and macOS (`macos-15`, Apple silicon), so the code of those platforms is
compiled and tested before it merges. The Windows job checks text out with LF line endings, as
the tests' golden files and fixtures are compared byte for byte; the macOS job installs Homebrew's
bash, as `tools/recommended-weight/publish.sh` needs a newer bash than the system's 3.2. The Rust
tests include the contract test, so a pull request that changes the Rust types without
regenerating `ui/src/contract/generated.ts` fails there, as does one whose `Cargo.lock` no longer
matches the manifests. A clippy error fails the run; clippy warnings are reported without failing
it. A separate job runs the [end-to-end smoke tests](#end-to-end-smoke-tests) in parallel. Every
job can also be started by hand (*Run workflow* on the Actions page).

Each window's file in `src-tauri/capabilities` grants only the Tauri core commands its own page
calls (for most child windows `core:event:allow-listen` and `core:event:allow-emit-to`, plus the
window or menu calls it makes); the main window keeps `core:default`. **Online kifu** (在线棋谱),
**AI Commentary** (AI 解说), **Hawk Eye** (超级鹰眼) and the Yike web window's toolbar, which draw their
own title bars, list besides `listen` and `emit-to` the window commands their bars use: the title,
the maximized and fullscreen state, minimize, maximize and restore (also by double click), close,
dragging and edge resizing; **Online kifu** also show, unminimize and focus, which bring it
forward at a tab. **GTP console** (GTP 控制台), both windows of **Independent candidates list**
(独立选点列表), **Independent game control panel** (独立棋局控制面板) and **Large win rates**
(黑白胜率大字) use `product_bar`, which acts only on the calling page's own window.
`devtools.json` lets
debug builds' developer-tools shortcut work in the child windows. The application's own
`#[tauri::command]`s need no entry: without an app permission manifest, Tauri lets local pages
call them. They must still be registered: `src-tauri/src/lib.rs` keeps one command list for
every build (the acceptance build adds only `acceptance_ui_report`), and every command a page
invokes by a literal name must be in it. `npm test` enforces this
(`ui/tests/registeredCommands.test.ts`): it names each page command the list lacks and any other
command only one build registers. A child page
that starts calling another `@tauri-apps/api` function (a window method, a menu, `listen`) needs
that command added to its capability, or the call is refused.

## Generated files

- `ui/src/contract/generated.ts` is generated from the Rust types. After changing them run
  `UPDATE_CONTRACT=1 cargo test -p lizzie-core --test contract`; the plain test fails while the
  file is out of date.
- `ui/src/i18n/javaStrings.json` holds the Java UI strings used by the UI, taken from the Java
  `l10n/DisplayStrings_*.properties` bundles at `6a5c8d1524f8bdfd9163162a38dcf64c23402a1b`
  (LizzieYzy Next (Java) `next-2026-11-19.1`). Regenerate it with
  `python3 tools/extract_java_strings.py <java-checkout>`; the script requires the checkout to be
  at that commit, with the earlier reference commit `cb53acc55eda42c6c671b5f668cd3b597456bf07` in
  its history, and lists keys that are shown literally. It keeps the keys the UI passes
  to `t()`, the `key` fields of its menu and toolbar tables, every other string literal in `ui/src`
  that names a bundle key (tables that reach `t()` through a helper), the keys the core writes
  through `java_text`, and the function catalog's keys; a function's `FunctionSearch.*` aliases and
  description only while the catalog lists the function. A key the UI still uses that the newer
  commit deleted keeps its text from the earlier reference commit until the feature using it
  follows the newer Java; the script lists these keys. `CORRECTIONS` in the script replaces the
  Java entries this product corrects (wrong score-lead wording, slang, a request phrased as a
  button, the `Shif+X` typo, the Thai **Blunder** (恶手) move rating, which Java's Thai bundle names
  with the same word as **Mistake** (差手) and which reads `ตาพลาด` here, the Japanese and Korean
  **AI Coach** (AI 陪练) **Resign** (认输) button, which Java words as resigning from an office
  (`辞任`, `사임`) and which uses the usual Go terms for
  resigning a game here (`投了`, `기권`, as the game's own resign button does), and the Thai,
  Korean, Japanese and Chinese entries that Java's bundles
  escape twice, so that Java shows a stray backslash before `:`, `=`, `!`, `"`, a leading space or a
  `\uXXXX` sequence, and the other languages' term spellings, typos, mistranslations and
  untranslated entries listed in [Differences from LizzieYzy Next (Java)](differences-from-lizzieyzy-next.md)),
  and holds the earlier wording of entries the newer Java rewrote for behaviour
  this product does not have yet (the unavailable **Evaluate this point** (评估此点) labels and
  tooltip), with this product's term corrections applied to that wording.
  The function catalog keeps the same texts
  (`tools/function_catalog/README.md`). Strings this product adds to Java's menus and catalog are kept by hand, in all six
  languages, in `ui/src/i18n/productStrings.json`; the script does not touch that file.

## Commands, settings rows and function search

Function search reads the Java catalog from the core (`searchFunctions(query, language)` in
`ui/src/contract/client.ts`, resource keys in the core's order) and decides each result's
destination in `ui/src/search/targets.ts`. A feature makes its entries reachable by registering
them where its control lives:

- Actions and windows: an entry in the `COMMANDS` catalog (`ui/src/commands.ts`, extended by each
  feature module) under the Java action id. Search runs it for ACTION entries and for the Java
  openers listed in `targets.ts` (weights download, acceleration, komi, rules, …); a bottom-bar
  button's command does what the button does.
- Menu items: the item's `id` in `ui/src/chrome/javaMenus.ts` plus its `COMMANDS` entry. Search
  runs a WINDOW item's command (`menuItemCommand`); for the others it opens the menu path and
  focuses the item (`locateMenuItem`) without running it.
- Toolbar controls: `data-function="<Java action id>"` on the control (`at()` in
  `chrome/toolbar.ts`, `located` in `chrome/bottombar.ts`). A control marked `unavailable` or
  disabled does not count. Search clicks a WINDOW control and locates the others; a bottom-bar
  button not on the bar is located in its **More** (更多) popup (`locateHiddenButton`).
- Settings rows: the section page (`SETTINGS_PAGES` in `ui/src/engine/settings.ts`) builds the
  row with `data-setting-target="<Java setting id>"`, and its module registers the ids with
  `registerSettingTargets(section, ids)` (`ui/src/engine/settingsTargets.ts`) when it loads, so
  they are searchable before **Config** (综合设置) is ever opened.

Three Java catalog entries are not offered and never listed (`WITHDRAWN` in
`crates/lizzie-core/src/function_search/mod.rs`): the two lizzieyzy.cn kifu-history search windows,
whose service is offline and which Java reaches only through search, and **Settings > Frame
looks** (设置 > 界面外观), which only switches the Swing look and feel.

`catalog.json` is the Java extraction edited in place: Java's two interface-style switches
(`Apple 风格 UI`, `经典配色`) become this product's three **Appearance** (外观模式) entries, whose
text the UI shows from `ui/src/i18n/productStrings.json`; entries of this product and of the
later upstream are added; and the entries of the detailed toolbar, which this product leaves out,
are removed.
`tools/function_catalog/README.md` lists every one of these edits and the entry count they give.
Re-extracting the catalog from Java drops them, so they have to be applied again from that list.

Two mappings live in `targets.ts` itself:

- `OPENERS`: the Java ids that `FunctionSearchController.activate` opens with its own owner
  method (weights download, acceleration, komi, rules, AI coach), and the settings this product
  keeps inside a dialog or a child window (`match.opening-*`, `strength.phase-bounds`,
  `humansl.training-mode`, `*.after-get`), whose command opens that window at the control with
  `locateControl` (`ui/src/search/highlight.ts`). Each still needs its product `COMMANDS` entry;
  without one it is unavailable.
- `CONTEXT_ITEMS`: the board context-menu keys (`RightClickMenu.*`, `RightClickMenu2.*`) that act
  in `ui/src/editing/input.ts`. The context menu has no registration of its own yet, so a change
  that makes another context item act (or stops one) must update this list in the same change.

An entry without its destination is shown as not yet available. The acceptance probe's
`functionSearch.entries` lists every catalog entry with its destination `kind` (`action`,
`menu`, `toolbar`, `setting`, `window`, `context`), whether the destination is `missing`, the
current `reason` and `registered` (the id has a `COMMANDS` entry), so a smoke check can require
registered commands to reach a real destination; `functionSearch.open` describes the open search
bar (query, rows, selection, focus) and `lastActivation` the last opened result.

## Acceptance channel

Builds with `--features acceptance` (for example
`npx tauri build --debug --no-bundle --features acceptance`) open a loopback-only control
channel when `LIZZIEYZY_TAURI_ACCEPTANCE_PORT` is set. It takes newline-delimited JSON:
`{"command": <Command>}` runs a command exactly as the UI does (an optional `"document": <id>`
field restricts the command to that record; omitting it skips the document-identity check),
`{"query": "view"}` returns the
current view without consuming anything the UI receives, and `{"query": "ui"}` returns what the
window shows (title, focus, open dialogs, status lines, tree scroll, last stone sound, what each
stone sound and byoyomi sound plays and the positions of visible controls). The `ui` report never carries what is typed or selected in a
password field or a field marked `data-secret` (**Remote Compute** (远程算力)'s **Verification
code** (验证码) and **Custom Compute** (自建算力) link fields among them), also while **Show
password** (显示密码) shows a password as text. In acceptance builds every `ui` report also
carries `pageErrors`: how many uncaught exceptions and unhandled promise rejections the reporting
page had (`uncaught`) and how many of its command calls the core refused (`rejectedInvokes`, an
unknown command, arguments of the wrong shape or an error result) since it loaded, with the last
few of them (`recent`), `dialogChoices`: the labelled choices of the open dialogs (each radio
or check box label's text, state and client box), which have no automation key of their own, and
`appearance`: how the page is styled now (its colour mode, interface skin and mark palette, and
the bars' colour they resolve to). A script injected only into acceptance builds adds them
(`src-tauri/src/acceptance_page.js`); the frontend bundle is the same in both builds. With the
feature, `LIZZIEYZY_TAURI_RESOURCE_BASE=<url>` makes engine resource downloads fetch
`<url>/<file name>` instead of the trusted source (digests and
sizes stay pinned), `LIZZIEYZY_TAURI_RESOURCE_CATALOG=<path>` loads a local resource catalog JSON
for isolated resource and package-import tests, and `LIZZIEYZY_TAURI_ZHIZI_BASE=<url>` sends
every Zhizi account, payment and socket-token request, and the model catalog's metadata, to `<url>`
instead of the live service. `node tools/fake-zhizi.mjs` is such a service on the loopback
interface: sign-in with any phone and `fixture-password` (or code `123456`), account and details
(`--account vip|expired|none|rich|empty`), membership and top-up orders whose QR code is a fake
that never charges (`--pay-after N` marks an order paid), and the engine socket (`--engine
"<KataGo GTP command>"`, or a minimal built-in responder), with `--scenario ok|not-ready|refused|
disconnect|token-error` for the start failures. A client closing its engine socket ends that
session and its engine at once, and its log says so. It does not serve the catalog's SSH query, so
**Refresh available models** (刷新可用模型) fails against it. The feature is off by default; builds made
without `--features acceptance` contain none of these, whatever the profile.

These source builds, and the Rust-only rebuild below, keep the normal application identifier
`cn.lizzieyzy.desktop`, so started as they are they use the normal program's
settings and log folders and its credential-store entries. Run them only with isolated data. On
Linux, point `HOME` at a throwaway folder and leave `XDG_CONFIG_HOME` and `XDG_DATA_HOME` unset
(or point them into it too); this does not separate the desktop session's Secret Service
keyring, so where passwords or keys are involved use a session without a Secret Service or a
throwaway user account. On Windows and macOS `HOME` does not separate the settings folder
(Windows) or the Keychain (macOS): use the acceptance-identity package from
`node tools/package.mjs --identity acceptance` (see [Packages](#packages)), which has its own
identifier, data folders and credential entries.

After changing only Rust code, `cargo build --bins --features acceptance,tauri/custom-protocol`
(the command `tauri build` runs) rebuilds the same program as `target/debug/lizzieyzy-tauri`,
the Cargo package's name; `tauri build` leaves it as `target/debug/lizzieyzy-next` instead
(`mainBinaryName`). Launch the file the last build wrote. The Cargo-only build skips
`npm run build`; that step rewrites `dist/` and so forces the app crate to recompile even when
the frontend is unchanged. After changing the frontend, use `npx tauri build`, which runs `tsc`
itself as part of `npm run build`.

## End-to-end smoke tests

The end-to-end smoke tests in `e2e/` check that what a user does on the page still reaches the
right command and that its result comes back to the page. Each **scenario** is one user path in
one fresh application: it starts the acceptance build on a private X display (Xvfb, with openbox
as the window manager), with its own `HOME`, XDG folders and runtime folder, no session bus and a
loopback channel port of its own, operates the page with real keyboard and mouse input
(xdotool), and after each step waits a bounded time for the expected state in both the core
view and the page's `ui` report through the [acceptance channel](#acceptance-channel). Every
scenario also requires the page's `pageErrors` counts to stay 0. The choice of this driver over
WebDriver is recorded in [ADR 0014](adr/0014-e2e-smoke-xvfb-xdotool-not-webdriver.md).

They run on Linux with X11 only. Besides the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/)
they need Xvfb, openbox, xdotool, `xwininfo` and `xprop` (x11-utils), ImageMagick's `import` and
`unzip` (Ubuntu: `sudo apt-get install xvfb openbox xdotool x11-utils imagemagick unzip`). Under
WSL they use their own Xvfb displays, never the WSLg desktop.

```sh
npx tauri build --debug --no-bundle --features acceptance   # the acceptance build
npm run e2e -- --binary target/debug/lizzieyzy-next          # every scenario
npm run e2e -- --binary target/debug/lizzieyzy-next --test-name-pattern "open a record"
npx tsc -p e2e                                               # type-check the tests
```

`--binary` takes the program the last build wrote (`target/debug/lizzieyzy-tauri` after a
Rust-only `cargo build`, see above). `--test-name-pattern` runs the scenarios whose name matches the
regular expression; a scenario run alone is the same test as in the full run, because every
scenario starts its own application. Two scenarios run at a time, each on its own display, and a
scenario that has not finished after 90 s fails. The tests are TypeScript run by Node's test
runner; `e2e/tsconfig.json` type-checks them against the generated contract types
(`ui/src/contract/generated.ts`), so a change to the core's commands or view that breaks a
scenario fails the type check.

The whole run of all scenarios is budgeted at 8 minutes and each scenario at 60 seconds on the
GitHub Actions runner, well inside the hard limit; a scenario that grows past its budget gets its
assertions tightened rather than a larger budget.

### Assets

Scenarios that need an engine use the official KataGo release the resource catalog
(`crates/lizzie-core/resources/catalog.json`) lists as `linux-cpu` (the Eigen CPU build, which
needs no CPU features; KataGo's licence, see the catalog entry), with the address and SHA-256
read from the catalog at run time, and the g170 6-block test network
`g170-b6c96-s175395328-d26788732.bin.gz` from katagoarchive.org (CC0 1.0), whose address and
SHA-256 are pinned in `e2e/harness/assets.ts`. Every run downloads what is missing into
`target/e2e-assets/downloads/` and checks both files' SHA-256 before use; the release's `katago`
(an AppImage) is unpacked with its own `--appimage-extract`, so it runs without FUSE.
`node e2e/harness/assets.ts` prepares the assets alone. Each scenario writes KataGo's example GTP
configuration into its own folder, with its logs there and two search threads, and selects the
engine by its entry id. The tests use no other engine, network or private files, and connect
only to the loopback channel; downloading the assets is the only network access.

### Results and evidence

Each scenario ends as one of:

- **PASS**: every step reached its expected state and nothing of the scenario was left running.
- **FAIL**: the application did not do what the scenario expects, a page error was counted, the
  application ended before its window showed, or a process was left after cleanup.
- **BLOCKED**: the environment could not run it: a missing program, no free display, openbox not
  starting, or engine assets that could not be downloaded or whose SHA-256 did not match.
- **SKIP**: the scenario is quarantined (below).

FAIL and BLOCKED both fail the run, and so do blocked engine assets when no selected scenario
needed them. Nothing is retried. The run prints each scenario's result and duration and its
evidence folder: a new `lizzieyzy-e2e-*` folder in the system temporary folder (`$RUNNER_TEMP` on
GitHub Actions), never in the repository. A passing scenario keeps only its `result.json`. A
failed or blocked one keeps its whole folder: screenshots of each application window,
`last-view.json` and `last-ui.json` (the core view and page report at the failure),
`channel.jsonl` (every channel request and the start of every reply), the application's standard
output and error, KataGo's GTP logs (`gtp-logs/`), its isolated `HOME` and `result.json`. These hold
only test data: the throwaway `HOME`, repository fixtures and the public assets.

### On GitHub Actions

The `End-to-end smoke tests` job of `checks.yml` runs on `ubuntu-24.04` next to the test job, on
the same events plus manual runs, with read-only permissions, no secrets and no stored checkout
credentials, for at most 20 minutes. It installs the system libraries and the tools above,
type-checks `e2e/`, builds the frontend and the acceptance program, restores the assets from the
Actions cache (keyed by both SHA-256 digests; checked again after the restore) and runs
`npm run e2e`. The job summary lists each scenario's result and duration. When the run fails, the
evidence folder is kept as the `e2e-evidence` artifact for 7 days.

The job is not a required check yet. Starting from its first run on `main`, once `main` has gone
two weeks without a failure of this job that passed on a re-run, the repository owner can make it
required in the branch protection settings.

### Adding a scenario

- One scenario per test file in `e2e/scenarios/`, named after the behaviour; at most 20 in all.
  Record fixtures are listed in `e2e/fixtures/records.ts`, preferably the records the core tests
  already use; a scenario copies one into its folder (`fixture()`).
- Tested steps use only the input interface (`e2e/harness/input.ts`): clicking a control by its
  key in the page report, a point the page report gives, dragging between two such points, keys,
  typed text and the native file chooser. Scenario code never calls xdotool. The acceptance
  channel serves only setup (settings files first, then commands) and observation; a control the
  page report does not place yet is added to the acceptance build's report.
- After each step, wait for the expected state with `waitFor`, asserting the core view and the
  page report together; pauses only let an input land. Assert structure, never engine moves, win
  rates or scores.
- Use repository-relative paths, environment variables and temporary folders only; only the
  catalog's KataGo, the CC0 test network and repository fixtures; loopback only; no credentials or
  credential store; English code comments.
- A flaky scenario is fixed or quarantined, never retried or deleted: `quarantine: { reason, link }`
  in its options keeps it in the source and reports it as SKIP with the reason and the issue link.

## Packages

`node tools/package.mjs` builds the packages of the committed checkout for the machine it runs
on and writes them to `target/packages`, with a `.manifest.json` (source commit, toolchain,
sizes) and a `.sha256` file per platform. It refuses a working tree with changes unless
`--allow-dirty` is given, which the manifest then records.

| Platform | Build on | Command | Assets |
| --- | --- | --- | --- |
| Windows x64 | Windows with the MSVC build tools | `node tools/package.mjs` | `…_windows-x64-setup.exe` (NSIS), `…_windows-x64-portable.zip` |
| macOS Apple Silicon | a Mac | `node tools/package.mjs --target aarch64-apple-darwin` | `…_macos-arm64.dmg` |
| macOS Intel | a Mac (an Apple Silicon Mac needs Rosetta 2) | `node tools/package.mjs --target x86_64-apple-darwin` | `…_macos-x64.dmg` |
| Linux x64 | any Linux with Docker | `tools/packaging/build-linux.sh` | `…_linux-x64.deb`, `…_linux-x64.AppImage` |

Asset names are `<binary>_<version>_<os>-<arch><form>`, for example
`lizzieyzy-next_0.1.0_windows-x64-setup.exe`. The deb's package name is the binary's name
(`lizzieyzy-next`): the script sets it in the package the Tauri CLI made, which names the package
after the product name. Linux packages are built in an Ubuntu 24.04
container (`tools/packaging/linux-builder.Dockerfile`), because a binary built on a newer
system needs that system's glibc and does not start on Ubuntu 24.04; the script packages the
committed `HEAD` only.

Both Windows packages carry the board synchronization helper
([qiyi71w/readboard](https://github.com/qiyi71w/readboard) v3.2.2,
`readboard-webview2-v3.2.2.zip`) as a `readboard/` directory next to the program. The script
downloads the release asset once into `target/readboard/`, checks it against the size and
SHA-256 pinned in `tools/package.mjs` and records it in the manifest (`bundled.readboard`).

The macOS and Linux board synchronization tool, **Board synchronization tool(Simplified)**
(棋盘同步工具(简易版)), is prepared by `node tools/readboard-java.mjs [--target <rust triple>]
[--out <dir>] [--cache <dir>]`. It fills a `readboard_java/` directory (by default
`target/debug/readboard_java/`, next to the development and acceptance builds' program, where the
program finds it) with `readboard-1.6.2-shaded.jar` and its three help documents from
[yzyray/lizzieyzy](https://github.com/yzyray/lizzieyzy) at
`fe0971259a20ea6ca52598f724297fd1c928a090`, a Java runtime made with `jlink` from the pinned
Eclipse Temurin 25 JDK of the target (only the modules `jdeps` finds the jar using, with the
JDK's `legal/` notices), `PROVENANCE.txt` (sources, sizes and SHA-256 of every input),
`LICENSE-GPL-3.0.txt` and `licenses/`: the licences and notices of the libraries shaded into the
jar, the ones the jar carries taken from it and the others kept in `tools/readboard-java/licenses/`.
Downloads are kept in the cache (by default `target/readboard_java/cache/`) and checked by size and
SHA-256 before every use; the jar is never modified. The runtime is made with the target's own
JDK, so on the target platform itself, except that an Apple Silicon Mac also makes the macOS x64
runtime (its JDK runs under Rosetta 2). For macOS every executable and library of the runtime is
signed ad hoc in place of the JDK's own signature (`PROVENANCE.txt` says so), so the app bundle
that carries it passes `codesign --verify --deep --strict`. One Temurin release (25.0.5.1+2) is
pinned for `x86_64-unknown-linux-gnu`,
`aarch64-apple-darwin` and `x86_64-apple-darwin`. It is Temurin 25 rather than 21 because only
its `java.awt.Robot` can click through the desktop's RemoteDesktop portal
(`-Dawt.robot.screenshotMethod=dbusRemoteDesktop`, which the program gives the tool in a Linux
Wayland session): that is what lets **Two-Way Sync** (双向同步) click native Wayland windows (see
[board synchronization](online-and-sync.md#board-synchronization)).

The macOS dmg, the Linux deb and the AppImage carry this directory as the resource
`readboard_java/` (in the app bundle's `Contents/Resources/`, installed by the deb as
`/usr/lib/LizzieYzy Next/readboard_java/`, and at the same place inside the AppImage), where
the program finds it; in-app updates replace it with the rest of the program. `tools/package.mjs`
prepares it afresh for the target into
`target/readboard_java/<rust triple>/readboard_java/` and records it in the manifest under
`bundled.readboardJava`: the tool's version, its source (repository, commit, path), the size and
SHA-256 of the jar and each help document, and the runtime (Temurin version, JDK archive with its
size and SHA-256, and the `jlink` modules). `--readboard-java-cache <dir>` sets the download
cache; `tools/packaging/build-linux.sh` keeps it in the Docker volume
`lizzieyzy-tauri-readboard-java-cache`. linuxdeploy, which makes the AppImage, rewrites the
libraries of every program in it and cannot handle the Java runtime, so the script makes the
AppImage without the directory and then adds it unchanged, packing the AppImage again with the
Tauri CLI's appimagetool and the AppImage's own runtime. The runtime keeps its executable
permissions in both packages, also when the AppImage runs with `--appimage-extract-and-run`. The
Windows packages do not carry it.

The Windows installer is made from this repository's own NSIS template and language files
(`src-tauri/nsis/`, named in `src-tauri/tauri.conf.json`), because Tauri's uninstaller has one
option that deletes all data. They are copies of the files in `tauri-bundler` 2.10.3, the version in
the pinned `@tauri-apps/cli` 2.12.3, and differ in the uninstaller (the two options on its
confirm page, the page that lists what was not deleted, and its language, which follows the
system) and in how the installer replaces another version: it runs that version's uninstaller with
`/P`, which shows no page to choose data on and deletes none, also in versions with Tauri's own
uninstaller, and asks first when the program is running. `/UPDATE` would not do: Tauri's
uninstaller still shows its option with it, and leaves shortcuts that point to the old folder when
another one is chosen. The script only collects the choices and shows the program's answers. Before
the program is removed it runs `<program> --uninstall-info` and `--uninstall-delete`
(`src-tauri/src/uninstall.rs`); what each option deletes is decided in
`crates/lizzie-core/src/storage/uninstall.rs` and tested in
`crates/lizzie-core/tests/uninstall.rs`. The program's answers are worded in
`src-tauri/nsis/uninstall.json`, in the installer's five languages.

A custom template does not follow Tauri. Whenever `@tauri-apps/cli` is upgraded:

1. Find the `tauri-bundler` version of the new CLI: the version in `crates/tauri-bundler/Cargo.toml`
   at the CLI's release tag (`@tauri-apps/cli-v<version>`) in the Tauri repository.
2. Download both versions of the crate
   (`https://static.crates.io/crates/tauri-bundler/tauri-bundler-<version>.crate`, a `.tar.gz`) and
   compare `src/bundle/windows/nsis/` in them: `installer.nsi`, the five files in `languages/` that
   are used here, and `mod.rs`, `utils.nsh` and `FileAssociation.nsh`, which the template depends on.
3. Apply the template's and the language files' changes here and update the version and commit in
   the head comments. `diff` against the new originals must then show only the head comments, the
   places marked `LizzieYzy Next:` and the strings from `deleteSettings` on.
4. Build the installer on Windows and try the uninstaller: with nothing ticked, with each option,
   silently (`/S`), and an update over an installed version, also with *Uninstall before installing*.

`--identity acceptance` builds the same program as *LizzieYzy Next Acceptance*: identifier
`cn.lizzieyzy.desktop.acceptance`, binary `lizzieyzy-next-acceptance`, its own
install location, package name and data directories, and the acceptance channel compiled in
(`src-tauri/tauri.acceptance.conf.json`). It installs next to the normal program without
sharing anything with it. Packages of the normal identity never contain the channel.

The installers and the macOS app carry no paid code-signing certificate: the Windows files are
unsigned and the macOS app is ad-hoc signed and not notarized. See
[docs/installing.md](installing.md) for what users see on first start.

Updates from within the program need packages signed with the project's update key:
`--update-pubkey` builds the public key in, and with the Tauri CLI's private key variables set
the script signs the NSIS installer, the portable zip, a macOS `.app.tar.gz`, the AppImage and the
deb and writes a `.update.json` per platform. On a trusted machine, `tools/update-manifest.mjs`
signs the combined `lizzieyzy-tauri-update.json` for one channel, giving it that channel's next
release sequence. See [Updates](updates.md#the-release-manifest).

### Release version

The program and its packages carry a SemVer version `YYMM.D.N`: two-digit year and month, the day
without a leading zero, and the release's number on that day, starting at 1. Users see it as the
release name `next-YYYY-MM-DD.N`, the form LizzieYzy Next (Java) uses: `2612.20.1` shows as
`next-2026-12-20.1` in **About** (关于), on the **Check for updates** (检查更新) page, in the
update prompt, in the window title, in diagnostics packages and in the `AP` of saved records
(`LizzieYzy Next: next-2026-12-20.1`). Any other version, such as `0.1.0` or a development
build's, shows as it is. Update checks compare the SemVer, so `2612.20.1` is newer than `0.1.0`.

To prepare a release, set its version in the program's three manifests and commit them:

```sh
npm version 2612.20.1 --no-git-tag-version   # package.json and package-lock.json
# src-tauri/tauri.conf.json: "version": "2612.20.1"
# src-tauri/Cargo.toml, [package]: version = "2612.20.1"; then any cargo build updates Cargo.lock
node tools/release-version.mjs               # checks they agree, prints version= and display=
```

The release's tag is `tauri-` followed by the display version, here `tauri-next-2026-12-20.1`;
`node tools/release-version.mjs --tag <tag>` fails for any other tag, and for any tag at all when
the version is not a dated one (such as `0.1.0`), since only `tauri-next-YYYY-MM-DD.N` tags are
released.

### Release workflow

`.github/workflows/release.yml` runs the commands above on GitHub-hosted runners: Windows x64 on
`windows-2025`, macOS on `macos-15` (Apple Silicon) and `macos-15-intel` (Intel), Linux through
`tools/packaging/build-linux.sh` on `ubuntu-24.04`. Each platform's packages, `.sha256` and
`.manifest.json` are kept as a workflow artifact (`packages-<os>-<arch>`) for 14 days.

- Pull requests that change the workflow, `tools/package.mjs`, `tools/readboard-java.mjs`,
  `tools/readboard-java/`, `tools/packaging/`, `tools/release-version.mjs`,
  `src-tauri/tauri.conf.json`, `package.json` or `package-lock.json`, and manual runs (*Run
  workflow* on the Actions page, on any branch or tag), only build.
- Pushing a tag `tauri-next-YYYY-MM-DD.N` releases; tags of other forms (`v…`, Java's `next-…`)
  do not start the workflow. The tag must be the [release version](#release-version) of
  `src-tauri/tauri.conf.json` with the prefix `tauri-`, and the three manifests must agree.
  After every platform has built, the workflow checks the packages against their `.sha256` files
  and that the tag still points to the built commit, then creates a draft pre-release for the tag,
  titled with the display version (`next-2026-12-20.1`) and not marked as the latest release,
  with the installers, the portable zip, the dmgs, the deb, the AppImage and the `.sha256` files.
  Rerunning the workflow uploads the packages again into that draft; once the release is
  published, a rerun fails without changing it.

```sh
git tag tauri-next-2026-12-20.1 <commit> && git push origin tauri-next-2026-12-20.1
```

Write the release notes in the draft, then publish it; for a release that is not a test release,
clear *Set as a pre-release* first. Leave *Set as the latest release* cleared: this program's
releases do not take the repository's latest release, which LizzieYzy Next (Java) uses in a
repository that publishes both. The workflow does not sign updates: its packages carry no
update key, so **Help** (帮助) > **Check for updates** in them says so. A release the
program can update to is still built as described in
[docs/updates.md](updates.md#publishing-a-release-maintainers); publishing it starts
`.github/workflows/update-pointer.yml`, which copies its update manifest to the pointer release
the program reads (see [the pointer releases](updates.md#the-pointer-releases)). Once the website
mirror is enabled, `.github/workflows/r2-release.yml` then mirrors the channel's current release to
the project's R2 bucket (see [the website mirror](updates.md#the-website-mirror)).
