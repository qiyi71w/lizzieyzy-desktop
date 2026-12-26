# Updates

**Help > Check for updates** (帮助 > 检查更新) checks for a newer version, downloads it and installs
it, with the options of LizzieYzy Next (Java). This page describes how that works and how a maintainer
publishes a release the program can update to.

## In the program

The **Check for updates** page shows the current version and these options. Versions appear as
release names such as `next-2026-12-20.1`, here and in the **New version available** (发现新版本)
window (see [release version](development.md#release-version)). The options are saved at once,
and the Java settings `update-channel`, `auto-check-update` and `auto-download-update` are
imported (Java's `update-source` is not: **Download source** (下载源) replaces it):

| Option | Meaning |
| --- | --- |
| **Update channel** (更新通道) **Official** (正式) / **Test** (测试) | **Official** offers only releases; **Test** also offers test releases and takes whichever verified one is newer. |
| **Download source** | Where manifests and packages are downloaded from, the same setting as in **Config > Advanced** (综合设置 > 高级选项) (see [where downloads come from](#where-downloads-come-from)). It is saved at once here, and the list offers **Custom accelerator address** (自定义加速地址) once **Config > Advanced** holds a usable address. Changing it keeps a found update; a check or download under way keeps the source it started with, and the next one (**Check for updates**, **Resume** (继续), **Update now** (立即更新)) takes the new one. |
| **Check for updates at startup** (启动时自动检查更新) | Off by default. Checks once after start and shows a found update without taking focus. |
| **Download updates automatically** (自动下载更新) | Off by default; only with the option above. Downloads and verifies a found update in the background, then shows it. It never installs. |

Turning an automatic option off stops it at once; turning it on takes effect at the next start
(until then the option reads `Check for updates at startup (from next launch)` or `Download
updates automatically (from next launch)`). Opening the page does not use the network.

**Check for updates** reads the [update sources](#where-updates-come-from). When a newer version
has a package for this installation, the **New version available** window shows it. Nothing is installed
until you click **Update now**, which downloads the package unless **Download updates
automatically** already did (**Pause** (暂停) / **Resume** / **Cancel** (取消); a paused or
cancelled download continues where it stopped), verifies its signature, and installs it. While it
downloads, **Check for updates** and the **New version available** window show the package's
source (`Source: GitHub`), its recent speed and the time left once they can be measured, and for
a few seconds why the download changed source when it did (`GitHub was too slow; switched to …`):

| Installation | What **Update now** does |
| --- | --- |
| Windows installer (`-setup.exe`) | Closes the program normally (saving as on any exit), runs the new installer, which reopens the program. |
| Windows portable zip | Unpacks the new zip into the program folder (in a hidden `.lizzieyzy-update` folder), closes the program normally, then a copy of the program replaces the folder's files with the new ones and reopens it. The folder stays a portable folder: no installer runs and nothing is registered with Windows. |
| macOS app | Replaces the app bundle and restarts the program. |
| Linux AppImage | Replaces the AppImage file and restarts the program. |
| Linux deb | Hands the verified package to the system package manager: the system asks you to authorize it (polkit's prompt, which shows the `apt-get install` command), `apt-get` installs it, and the program restarts once the new version is installed. The program stays open meanwhile and never writes the installed files itself. |

A package that fails verification is deleted and never installed. A failed installation leaves
the installed program as it was and says so; if the Windows installer cannot start after the
program has closed, the program opens again with that message, and **Check for updates** → **Update
now** tries again with the package already downloaded. Updates never touch settings, logs, saved
games, engines or weights.

For the portable zip, only the files the new zip contains are replaced (the portable marker among
them, so the folder stays portable); anything else in the folder (the program's data in
`user-data`, which a package may not contain, your own files, the board synchronization tool's
settings) stays. A folder that cannot be
written (for example under `C:\Program Files`) is reported before the program closes, and
nothing changes. If a file cannot be replaced after the program has closed (another copy of the
program, or another program, still uses it), every file already replaced is put back and the
program reopens with a message. If the replacement is interrupted (the computer shuts down, say),
the next start puts the old files back, or finishes the update when every file had already been
replaced.

The portable update never writes or deletes through a link. When a file it would replace, or a
folder on the way to it inside the program folder (the hidden `.lizzieyzy-update` folder
included), is a symbolic link or a directory junction, the update stops there: the files already
replaced are put back, nothing outside the program folder is changed, and the program reopens
with `The update stopped at <location>: it is a link or a junction, …`, naming the full location.
Replace it with an ordinary folder or file and update again. When the next start puts back an
interrupted update and meets such a link, it does not restore through it and says `The last
update did not finish, and some original files could not be restored yet: <location> is a link
or a junction, …`; the update's working folder is kept. When the link is a folder inside the
program, once it is replaced with an ordinary folder or file the next start finishes putting the
files back. When the link is the update's working folder `.lizzieyzy-update` itself, it holds
what the next start needs to put the files back (the record of the update and the original
files): put that folder, with its contents, back in place of the link as an ordinary folder, then
start the program again. An empty folder in its place does not bring the original files back; the
program then stays partly updated, so download it again from the Release page. The log names such
a location relative to the program folder (for example `readboard is a link`), not by its full
path.

For the deb, the program asks for no password itself and never uses `sudo`: authorization is the
system's own prompt. The package must be the offered version of the installed package for this
architecture, or it is refused before the prompt. `apt-get` runs with `--no-remove`, so it
installs missing dependencies but never removes another package for the update. The result is
read from the package manager's records, not from the download or the command alone:

- Dismissing the prompt, or closing the program while it is shown, installs nothing. (After a
  wrong password the system's prompt asks again.)
- When the system grants no authorization, or the session has no polkit prompt to ask with
  (a desktop session normally has one), nothing is installed, and the program shows the command
  that installs the verified package from a terminal: `sudo apt install '<package>'`.
- If the package manager refuses or fails (another package operation holds its lock, a
  dependency cannot be installed), the installed program is unchanged and the program shows the
  package manager's own error lines. **Update now** tries again with the package already
  downloaded.
- If the installation stops part-way and leaves the package unfinished, the program says so:
  `sudo dpkg --configure -a` finishes an interrupted installation; otherwise install the package
  again.

If the program is closed after authorization, while the package manager is still installing, the
installation continues; the next start reports it only when it did not install the new version.
The complete output of the package manager is in the program's log.

The package is checked while this program runs as you, and the package manager then reads the
same file from your cache folder as the administrator; as with any package you install from your
own folders, programs running under your account are trusted with that file.

The package is kept in the program's cache folder (`updates/<version>`); downloading another
version removes it.

### Where downloads come from

**Download source** decides where program updates (their manifests and packages), engine
packages and the two b10 weights on GitHub are downloaded from. **Config > Advanced** and
**Check for updates** show the same saved setting; the first saves it with the
dialog's **Apply** (确定), the second at once. A choice **Check for updates** saves while the
dialog is open replaces the **Advanced** rows unless they were edited; an edit made before that
save does not overwrite it: **Apply** stops, and the row says `The download source was just
changed in Check for updates; …` and shows the saved choice.

| Choice | Addresses tried |
| --- | --- |
| **Automatic** (自动), the default | Starts from the file's official addresses (GitHub, any official mirror in the manifest and, for a package of an **Official** release, [the website mirror](#the-website-mirror) once it is approved; when more than one official source exists, they are probed in parallel first), or directly from a recently selected faster source cached within the last 24 hours under the same network and proxy environment when it is still permitted and able to serve the target file. Only when official sources are slow (connecting over 3 seconds, or sustained below 1 MB/s for 5 seconds), stalled (5 seconds without data) or fail does it probe built-in accelerator sites (reading at most 256 KiB per candidate, never counted in download progress) and switch when a candidate is at least 50% faster (or without a speed margin on stall or failure). A source with 3 consecutive real source failures is cooled down in **Automatic** mode for 24 hours (lifted by a network or proxy change, a successful manual speed test, or a successful download; cancellation, losing probes, and local disk or invalid-proxy errors are not counted). Route caching never runs background probes and never replaces signed update manifest checks (see [where updates come from](#where-updates-come-from)). This version ships one admitted built-in site: **GH-Proxy** (`https://gh-proxy.org/`). |
| **GitHub only** (仅 GitHub) | For a file on GitHub, its GitHub address alone: no mirror, accelerator or custom address. |
| An accelerator site (currently **GH-Proxy**) | A file's GitHub address through the chosen site first, then GitHub directly. No mirror and no other site. Built-in sites are maintained with each release (never fetched from a remote list) and identified by a stable ID (`gh-proxy` for **GH-Proxy** at `https://gh-proxy.org/`). **GH-Proxy** was admitted after checking its public terms of service, HTTPS delivery, `Range` resume, zero cross-origin redirect and full-file SHA-256 integrity on a catalog GitHub Release archive (direct mainland-China speed gain was not locally measured; users can verify or override it with **Download speed test** (下载源测速) or **GitHub only**). |
| **Custom accelerator address** (自定义加速地址) | The same through the address entered in **Config > Advanced**: the `https://<server>/` address followed by the whole GitHub address (see [Engines](engines.md) for its form). |

Whatever the choice, files that are not on GitHub (katagotraining.org weights, the NVIDIA
runtime) keep their own addresses, the proxy in the network settings is used (a manual proxy that
cannot be reached is not bypassed), and every file is checked the same way: engine packages and
the catalog's weights against their pinned size and SHA-256, weights from the online list as
[Engines](engines.md) describes, update packages against their signature. The
custom address is kept while another choice is selected. A site or custom address may hand a
download on (redirect) only over HTTPS within that site or to GitHub; a redirect anywhere else
gives that address up, and the download tries GitHub next. A chosen site that this version no
longer offers, or a custom address with a user name or password that an earlier version saved,
is not used and nothing is sent to it or to another accelerator in its place: downloads come from
GitHub alone, and both places say so until another choice is made or the address is corrected.

When resuming a download, the app accepts a partial response only if its range starts at the
saved offset, ends at the file's last byte and agrees with any known file size. If the range
ends early, the next source can still resume at the saved offset. If a source sends the whole
file instead, the app checks the first block for an error page before starting over with that
response. The downloader checks the completed file's expected size and digest, when available,
before replacing the existing file.

**Config > Advanced** also includes **Download speed test** in the same group. Before
starting, it lists the destinations that the current choice permits: **GitHub only** contacts
`github.com` alone (no third-party site); **Automatic** tests GitHub and any accelerator sites
built into the version; a chosen site or **Custom accelerator address** tests that site and GitHub
only. Clicking **Test speed** (开始测速) reads up to 1 MiB of an actual catalog Release file per
source via bounded HTTP `Range` requests (stopping at 1 MiB even when a server ignores `Range` with
`200 OK`), using the saved network proxy and the same redirect rules as downloads, without writing
to disk or changing download progress. HTTP errors, login or error pages, non-matching file headers
or lengths, and abnormal `Content-Range` responses are reported as failures rather than speeds.
Each row shows **First byte** (首字节), **Speed** (速度) or the failure reason, and **Test speed**
turns in place into **Stop test** (停止测速) while running and **Retest** (重新测速) afterwards.
If the test cannot start, the reason appears here. Stopping the test or closing **Config**
keeps completed measurements, including results that arrive just as you stop.
**Use** (选择) and **Keep Automatic** (改回自动) only update the **Download source** draft on the
page; nothing is saved until **Apply**.

Earlier versions had **Update source** (更新源) and a **GitHub download accelerator** (GitHub
下载加速地址). Their settings become **Custom accelerator address** with that address when an
accelerator was set, otherwise **Automatic**; the proxy is kept. The settings file keeps the
earlier form until the settings are next saved.

### Downloading a package

Downloads use the proxy set in the program's network settings (an invalid or unreachable manual proxy
is never bypassed with a direct connection). A package can come from several addresses, which
**Download source** chooses (see [above](#where-downloads-come-from)): under **Automatic**, a single
official address starts right away, while multiple official addresses are probed in parallel to pick
the faster one, and built-in accelerator sites are probed only when official sources are slow or
fail; under the same network and proxy environment, a recently selected faster source stays
eligible for direct reuse for 24 hours (re-probing if it later slows down, stalls or fails), and
any source with 3 consecutive real source failures is avoided in **Automatic** mode for 24 hours
until a network or proxy change or a successful manual speed test clears it (manually selecting a
site still tries it directly, and **GitHub only** never reuses a cached mirror or accelerator).
Network or proxy changes clear cached routes and cooldowns immediately and discard late results
from downloads or speed tests started before the change; under a chosen site or **Custom
accelerator address**, that address is used first and GitHub is the only fallback; under **GitHub
only**, only GitHub is contacted.
The route cache identifies a manual proxy by a SHA-256 digest of its host and port. Surrounding
spaces and ASCII letter case in the host do not affect reuse. The fingerprint and its debug
output contain only the digest for a manual proxy.

Under **Automatic**, when connecting takes more than 3 seconds or throughput stays below 1 MB/s for
5 continuous seconds, the downloader probes remaining permitted candidates (at most 256 KiB per
candidate, stopping at 256 KiB even when a server ignores `Range` with `200 OK`, rejecting HTML/JSON
error pages and abnormal `Content-Range` responses, and never adding probe traffic to download
progress). While the current transfer is still making progress, it switches only to a candidate at
least 50% faster; when no better candidate is found, the progressing connection is kept. When 5
seconds pass without data, or when an address cannot be reached, disconnects, fails TLS, redirects
outside allowed hosts, answers with an HTTP error or error page, or delivers a file of the wrong
size, it switches to the next available source without requiring a speed advantage. Each address
keeps the connection retries of engine downloads (two more attempts, half a second apart, when no
connection can be made), and retries across sources are bounded so downloads never ping-pong between
sources.

Only one source writes the partial file at a time. The next address continues from the part that has
arrived when the server answers with a matching `206 Partial Content`, or restarts cleanly from byte
0 when `Range` is ignored without concatenating duplicate bytes; error pages and mismatched range
responses are rejected before overwriting a valid partial file. When an address resumes a part that
another address delivered during the same download and the file then fails its size check, the
corrupt partial file is discarded and that address downloads it once more from byte 0 before the
remaining addresses are tried. Local filesystem write errors and invalid proxy settings stop the
download immediately without trying another source, and an existing verified file is never replaced
by an unverified one.

The download fails only when every allowed address failed; the message then says why the last
address failed (it could not be reached, did not answer in time, did not have the file or answered
another HTTP error, broke off part-way, had its HTTPS connection intercepted, failed the secure
connection or its certificate, redirected to a site that is not allowed, did not continue the
download correctly, or sent a web page instead of the file), and **Change download source**
(修改下载源) appears: in **Check for updates** it shows the **Download source** row above it, in
**New version available** it opens **Config** at that row; **Retry** (重试) in **Check for
updates** or **Update now** then downloads again with the source saved. A package this computer
could not write says instead whether the disk is full, the cache folder may not be written or
another local error stopped it. A package whose signature or version binding does not match, or
that still has the wrong size from the last address, is deleted and refused as an integrity
error, without **Change download source**: it is never retried as a network error against another
address, and an installed version is never downgraded. **Pause** and **Cancel** stop both the active transfer and
any in-flight probes immediately, keep the partial file so **Resume** continues from it, and try no
further address. The log records probed sources, switches and each address tried, without
credentials.

## Where updates come from

A release of this program is published with an update manifest, `lizzieyzy-tauri-update.json`,
that lists its packages. The program does not read the repository's latest release: the
manifest of the newest release is copied to a *pointer release* (see
[the pointer releases](#the-pointer-releases)),
`tauri-stable` for releases and `tauri-beta` for test releases. The pointer releases are read in
two repositories, in this order:

1. `wimi321/lizzieyzy-next`, the repository of LizzieYzy Next (Java)
2. `qiyi71w/lizzieyzy-desktop`

**Official** reads the `tauri-stable` manifest of both; **Test** reads the `tauri-stable` and
`tauri-beta` manifests of both. They are all read at the same time, and the check waits for every
one of them, however early another answers. A manifest counts only for the channel it was
published for: a test release on `tauri-stable` is passed over, and so is a release on
`tauri-beta`. A repository that cannot be reached, has no pointer release yet, or returns a
manifest that is malformed, unsigned, signed with another key or on the wrong channel is skipped.

Under **Automatic**, once [the website mirror](#the-website-mirror) is approved, the program also
reads its copy of the `tauri-stable` manifest, whether the update channel is **Official** or
**Test** (a **Test** check takes it as its release-channel manifest); the mirror carries no
`tauri-beta` manifest. It is the same signed file as on the pointers and counts as an official
source, judged like the others: a newer manifest that GitHub gives wins over an older copy there.
Like any official address, a usable copy there within 5 seconds also means no accelerator is asked
for that channel. The mirror can supply an update, but it may lag behind GitHub. If no newer
version is found, only a direct GitHub response with the same highest release sequence can
confirm the mirror's manifest. **GitHub only**, a chosen accelerator and a custom address never
read the mirror.

Each channel numbers its releases with a release sequence, and every repository and mirror of a
channel carries the same signed manifest for a given number (see
[the release manifest](#the-release-manifest)). Of a channel's manifests, the one with the highest
sequence is the channel's current manifest, whichever repository gave it and however quickly. A
release is withdrawn by a manifest with a higher sequence that names an earlier version (see
[withdrawing a release](#withdrawing-a-release)). The program
remembers, per channel, the highest sequence it has accepted and which manifest that was
(`update-releases.json` in the local data folder, see
[Settings and data](settings-and-data.md#data-folders)), and never uses a manifest with a lower
sequence: an outdated copy, such as an accelerator's cache or a replayed old manifest, cannot bring
back a release that a newer manifest withdrew, also after a restart. The record is saved before a
result is shown.

Of the current manifests (one for **Official**, two for **Test**), the program offers the newest
version that is newer than the running program and has a package for this installation; between
equal versions a release goes before a test release. When a channel's current manifest has no
package for this installation, an older manifest of that channel is not used instead. A withdrawn
release is not offered again: a check that finds the withdrawal replaces its offer, and a package
of it that was already downloaded cannot be installed through that offer any more. When another
window of the program accepted the withdrawal, **Update now** (立即更新) on the old offer checks
again instead of installing. An installed program is never downgraded. The result of a check is
one of these:

| Result | When |
| --- | --- |
| `An update is available.` | A current manifest names a newer version with a package for this installation. |
| `A newer release exists, but no matching installable update is available.` | A current manifest names a newer version, but none has a package for this installation. |
| `There is no newer version on the official channel.` (**Test**: `No verified official or test release is newer than the installed version.`) | No newer version, and GitHub directly supplied every current manifest. |
| `No newer version was found. The official website mirror may be out of sync, …` | The mirror supplied the current **Official** manifest, but GitHub did not confirm its sequence directly. Check again later. |
| `No newer version was found, but this time the update information came only through a third-party accelerator, …` | No newer version, but a current manifest came only through an accelerator: its signature shows who published it, not that nothing newer exists. **GitHub only** confirms it. |
| `No newer version was found, but the update sources returned only release information older than what this program has already accepted, …` | Every signed manifest was older than the accepted one. |
| `The update sources gave two different update manifests for the same release. …` | Two signed manifests of one channel have the same sequence but different contents, or one differs from the manifest accepted with that sequence. The check uses neither, whichever source or speed, and accepts nothing. |
| `Could not check the official channel. …` and the other failures | No source gave a usable manifest. |
| `This program could not read or save its record of update releases, …` | The record cannot be read (it is kept as it is, never taken for empty) or the newly accepted sequence cannot be saved. Nothing the check found is used. |

**Test** also says when one of its channels gave no usable manifest (`Check incomplete: …`).

The program verifies the signed manifest with its built-in update key before it shows a version,
offers a release link or uses a package address. The signature covers the channel, release
sequence, version, publication date and release link, and every platform entry including its
size, addresses and package signature. A malformed package signature makes the manifest unusable.
Each package's separate signature is checked against the package after downloading and again
before installing (see [update signing](#update-signing)).

With an accelerator chosen in **Download source**, each manifest is read at its accelerated
address first, and at GitHub only when that gives no usable manifest: one that cannot be read,
fails verification, was published for the other channel than its pointer's, or is older than the
accepted one. No other accelerator is asked. **GitHub only** reads the manifests at GitHub
directly. **Automatic** reads them at GitHub (and the website mirror's, once approved), and also
through each built-in accelerator site (currently **GH-Proxy** at `https://gh-proxy.org/`) for a
channel that no official address gave a usable manifest within 5 seconds (or at all). The
program's log has one `update check:` line per manifest address read (`website mirror` for the
mirror's), with its version and release sequence or why it was not used, then the
result of the check and any release sequence it accepted. When the saved manual proxy cannot be
used to make any connection, the check fails with that reason, and each manifest address the check
would have read has its line saying `not read: no connection can be made through the saved proxy
(<reason>)`.

## Update signing

Each package the program installs carries a signature made with the project's update key
(the Tauri updater's minisign key). The program contains the public key and checks the signature
after downloading and again before installing; the signature also binds the package to the
version it was published as, so an old signed package cannot be offered as a newer version.

This key is separate from operating system code signing: Windows packages are not code-signed
and macOS apps are ad-hoc signed (see [Installing](installing.md)), so the system's first-start
prompts for a downloaded package are unchanged.

A build without the update public key cannot check for updates and says so; the current
published builds have no update key yet.

## Publishing a release (maintainers)

### The update key

Create the key once, on a trusted machine, with a strong password:

```sh
npx tauri signer generate -w ~/.lizzieyzy-tauri-update.key
```

This writes the private key (`.key`, encrypted with the password) and the public key
(`.key.pub`). Keep the private key and its password outside the repository, never in a log, an
issue or CI output, and keep an offline backup of both: a lost key means installed programs can
no longer be updated, and a leaked one lets anyone sign updates. Replacing the key needs a release,
signed with the old key, that contains the new public key.

The public key is not secret. It can be built in with `--update-pubkey`, or set as
`plugins.updater.pubkey` in `src-tauri/tauri.conf.json`. The pointer workflow reads it from the
repository variable `UPDATE_PUBLIC_KEY` (see [the pointer releases](#the-pointer-releases)).

### Building signed packages

On each build machine, with the private key in the environment of the Tauri CLI:

```sh
export TAURI_SIGNING_PRIVATE_KEY_PATH=~/.lizzieyzy-tauri-update.key
export TAURI_SIGNING_PRIVATE_KEY_PASSWORD=...   # read it from a password manager, not shell history
node tools/package.mjs --update-pubkey ~/.lizzieyzy-tauri-update.key.pub --out target/packages
```

Besides the packages, this writes for each update package a `.sig` file and
`<prefix>.update.json` listing the update entries of this platform: `windows-x86_64-nsis`,
`windows-x86_64-zip` (the portable zip), `darwin-aarch64-app` / `darwin-x86_64-app` (an extra
`.app.tar.gz`), `linux-x86_64-appimage`, `linux-x86_64-deb`.

For Linux, run `UPDATE_PUBKEY=~/.lizzieyzy-tauri-update.key.pub tools/packaging/build-linux.sh`
with the same two variables; the key files are mounted read-only into the build container.

### The release manifest

Collect the `.update.json` files from a trusted build of the release. On a trusted machine with
the Tauri CLI installed (`npm ci`), the same signing-key environment as above and the GitHub CLI
(`gh`, signed in or with `GH_TOKEN` set, with push access to both repositories the program reads:
GitHub lists draft releases only to such an account, and the tool refuses to sign without it), run
the manifest tool with the public key:

```sh
node tools/update-manifest.mjs --tag tauri-next-2026-12-20.1 --update-pubkey ~/.lizzieyzy-tauri-update.key.pub \
  --out lizzieyzy-tauri-update.json target/packages/*.update.json
```

For a test release, add `--prerelease`. The signed channel mark selects the channel regardless of
GitHub's pre-release setting. The tool checks every fragment against the tag and the package
signature format, signs the manifest locally, checks the result against the public key (so a
signing key that does not belong to it is caught here) and does not overwrite an existing output
file.

Each channel numbers its releases with its own *release sequence*, independent of the version
and of the other channel. The tool gives the manifest the channel's next one: in both
repositories the program reads, it reads the channel's pointer releases (see
[below](#the-pointer-releases)) and every `tauri-next-` release, drafts included, takes the
highest sequence among the manifests there that verify with the public key, and adds one; the
first release of a channel is `#1`. A manifest uploaded to its release, even a draft, therefore
holds its sequence before it reaches a pointer. Upload each signed manifest before signing
another release of the channel: two manifests signed before either is uploaded get the same
sequence, and the pointer step publishes only the first of them to reach a pointer. The tool
prints the sequence, for example
`update-manifest: 2612.20.1 (official #3, after #2, version 2612.13.1), … -> lizzieyzy-tauri-update.json`.
A release is signed once, and each release signed normally is newer than every release of the
channel signed before it. The tool refuses, without writing a file:

- a release that already carries a manifest signed for it in either repository: publish that
  file, or delete it from the release (in each repository that has it) to sign the release
  again;
- a version that a signed manifest of the channel already carries: run the pointer step for its
  release instead;
- a version older than one a signed manifest of the channel carries: making an earlier release
  current again is a [withdrawal](#withdrawing-a-release);
- a package file not named for its platform and the release's version as `tools/package.mjs`
  names it;
- a channel whose pointers carry two different manifests with the same sequence.

Upload the packages, their `.sig` files and the resulting `lizzieyzy-tauri-update.json` to the
matching release, then publish it. The same signed file is what every pointer and mirror of this
release carries; a repository that publishes the release too gets that file, never one signed
again.

The file is a JSON envelope with a `payload` string (the manifest's exact UTF-8 JSON text) and a
`signature` string (Tauri's base64-encoded Minisign signature of that text). Its authenticated
comment uses `version:lizzieyzy-update-manifest-v1`, reserved for manifests. Package signatures
use the actual app version and cannot authorize a manifest. Clients never obtain their public key
from an update source.

### The pointer releases

When a release whose tag starts with `tauri-next-` is published, the workflow
`.github/workflows/update-pointer.yml` runs `tools/update-pointer.mjs`, which copies the
release's `lizzieyzy-tauri-update.json` to the pointer release of the same repository:
`tauri-stable` for a release, `tauri-beta` for a test release. A missing pointer release is
created, marked as pre-release and not as the latest release, so the repository's latest release
stays the one it was (in `wimi321/lizzieyzy-next`, LizzieYzy Next (Java)'s), and no other release
is changed. The workflow verifies with the update public key in the repository variable
`UPDATE_PUBLIC_KEY` (the content of the `.key.pub` file) and fails when that variable is not set;
it has no signing key and copies the uploaded signed file byte for byte.

The step fails without writing when the tag is not a release tag `tauri-next-YYYY-MM-DD.N`, the
release is still a draft or has no manifest, the manifest does not verify with the public key
(another key, altered content, a package signature, a malformed envelope), it is not byte for byte
in the form `tools/update-manifest.mjs` writes or has an invalid date, it is for another version
than the tag's, or a package it lists is not an asset of this release in one of the two
repositories, at its GitHub address, named for its platform and version and with the listed size.
The workflow runs the step from the repository's default branch, whatever commit the tag is on.
GitHub takes the workflow file itself from the tagged commit, so tag releases only on commits
that contain this workflow.

Pointers are compared by release sequence, never by version. Before writing, the step reads the
pointer and the same channel's pointer in the other repository, and prints what each carries
(`found:` lines):

| The pointers carry | The step |
| --- | --- |
| An older sequence of the channel, nothing, or a manifest that does not verify or is of the other channel | Replaces the manifest (`replace:` or `upload:`). |
| This release's manifest, byte for byte, on this repository's pointer | Writes nothing and succeeds (`unchanged:`). |
| A newer sequence, here or in the other repository | Writes nothing and succeeds (`skip:`): a late or repeated run of an earlier release cannot take the place of a newer decision. |
| This sequence with other content, here or in the other repository | Fails without writing: one sequence is one signed manifest. Sign the release again to give it a new sequence: a withdrawal with `--withdraw` (its manifest stays on the release), any other release after deleting its manifest from the release. |

The newest decision of the channel that the pointer carried stays on it as
`lizzieyzy-tauri-update.previous.json`, which the program does not read; the step counts it like
the current one. Replacing goes through `gh release upload --clobber`, which deletes the old
manifest before uploading the new one, so while the upload runs the pointer briefly has no
manifest and the program reads the other repository. If the upload reports an error, the step
reads the pointer again: when the new manifest arrived after all, it succeeds; when the pointer
has no manifest, it puts the replaced one back (only a verified manifest of this channel) and
fails; run it again. If putting it back fails too, the step says the pointer has no manifest until
it runs again; the kept `lizzieyzy-tauri-update.previous.json` still stops an older release from
taking the empty place, and running the step again for the release completes it. An upload left
unfinished counts as no file.

Writing runs of the workflow in one repository take turns (one at a time); runs in the two
repositories do not wait for each other, and each pointer only ever moves to a newer sequence.
Run writes through the workflow rather than locally, so they take turns with it. If the release
was published before its manifest was uploaded, upload it and run the workflow by hand (*Run
workflow* on the Actions page) with the tag; clear *Only print what would change*, which is on by
default. With it on, or locally with `--dry-run`, the step reads the releases and prints what it
found, the target and the `gh` commands it would run, without writing:

```sh
node tools/update-pointer.mjs --tag tauri-next-2026-12-20.1 --repo qiyi71w/lizzieyzy-desktop \
  --update-pubkey ~/.lizzieyzy-tauri-update.key.pub --dry-run
```

It uses the GitHub CLI (`gh`), signed in or with `GH_TOKEN` set.

### Withdrawing a release

To take back a release (say `2612.20.2` has a serious problem), make an earlier release of the
same channel current again with a new sequence. On the signing machine:

```sh
node tools/update-manifest.mjs --withdraw --tag tauri-next-2026-12-20.1 \
  --update-pubkey ~/.lizzieyzy-tauri-update.key.pub --out lizzieyzy-tauri-update.json
```

The tool reads the newest signed manifest on that release, keeps its channel, version, packages
and release link, and signs it again with the channel's next sequence. It refuses when the release
has no signed manifest, when no pointer carries a release of the channel yet, or when the release
is not older than the one the channel's pointers carry (it is the current one, or newer). Upload
the file to that release in place of its manifest (`gh release upload tauri-next-2026-12-20.1
lizzieyzy-tauri-update.json --clobber`, in each repository that has the release), then run the
pointer workflow by hand for that tag with the dry run cleared. The pointer then carries the newer
sequence with the older version, and a late run for the withdrawn release leaves it as it is. An
installed program is never downgraded: one already on the withdrawn version stays on it until a
newer release. The next normal release of the channel must be newer than the withdrawn one.

### The website mirror

So that a first download from the project's website does not depend on reaching GitHub, the
current release of the **Official** channel can be mirrored to the project's Cloudflare R2 bucket.
This is off until the project owner approves the bucket, its budget and the access key: until the
repository variable `R2_SYNC` is `enabled`, the workflow below does nothing, and no release is
mirrored today. GitHub keeps every release whatever the mirror does.

The program reads the mirror only once the project owner has approved it for this program, in a
later version: this version sends it no request. Approved, under **Automatic** in **Download
source** (and never under another choice), the mirror's
`tauri/channels/stable/lizzieyzy-tauri-update.json` is one more official source of the
**Official** manifest (see [where updates come from](#where-updates-come-from)), and a package of
an **Official** release has a second official address, its file in `tauri/releases/<tag>/`, where
`<tag>` is the release tag of the manifest's version. The program probes both addresses, downloads
from the faster, and turns to accelerator sites only when both are slow or fail. A test release's
packages never come from the website mirror. Whatever address it came from, a package is checked
against its signature. Separately, the HumanSL model that LizzieYzy Next (Java) keeps in the bucket
(`models/humansl/b18c384nbt-humanv0.bin.gz`) can be approved as a second address of that model,
whatever **Download source** says (see [Play and training](play-and-training.md)).

After each successful run of the pointer workflow, a dry run included,
`.github/workflows/r2-release.yml` runs
`tools/r2-release.mjs`. It mirrors the channel's current decision: the manifest with the highest
release sequence on the `tauri-stable` pointers of both repositories (the one a pointer keeps as
`lizzieyzy-tauri-update.previous.json` included), verified with the update public key, whichever
release started the run. A test release never reaches the mirror, and neither do engine packages
or any other file. Of that release's files in this repository it takes the installers, the
portable zip, every update package (both macOS `.app.tar.gz` included) and the `.sha256` files;
each package must be listed in a `.sha256` file, and each one the manifest lists must be there at
its listed size. Everything goes under `tauri/` in the bucket:

| Object | Content |
| --- | --- |
| `tauri/releases/<tag>/<file>` | The release's files, downloaded from their GitHub address and checked against their size and SHA-256 before uploading; an update package must also match its signature in the signed manifest. The upload carries the SHA-256, which the store checks, and the object's size and SHA-256 in the store are checked afterwards. |
| `tauri/channels/stable/lizzieyzy-tauri-update.json` | The pointer's signed manifest, byte for byte: the mirror never signs anything. |
| `tauri/channels/stable/catalog.json` | The website's list of the release's files (below). |
| `tauri/sync.lock` | Held while a run writes. |

The catalog names the release (`tag`, `version`, its release `sequence` and the `release` page)
and lists each file with its `name`, `kind` (the part after `<name>_<version>_`, such as
`macos-arm64.dmg`), `size`, `sha256`, `url` and `github`, its address on the GitHub release. With
`"mirror": true`, `url` is the file's address in the bucket (under `R2_PUBLIC_BASE`); with
`"mirror": false`, `url` is the GitHub address too. A website reads the catalog, downloads from
`url`, and falls back to `github` when that fails; both carry the same file of the same release.

The catalog takes each file's `sha256` from the release's `.sha256` files, as GitHub serves the
release; a file goes into the bucket, and the catalog to the mirror, only once it matches that
and, for an update package, its signature in the signed manifest.

When the bucket cannot be read at all, the catalog included, a website finds the decision on
GitHub the way the mirror does: it reads `lizzieyzy-tauri-update.json` and
`lizzieyzy-tauri-update.previous.json` on the `tauri-stable` release of both repositories
(`https://github.com/<repository>/releases/download/tauri-stable/<file>`), keeps those that verify
with the update public key and are not test releases, and takes the one with the highest
sequence. That is the decision the mirror carries or is about to carry. Its signed payload names
the release page (`notesUrl`), where every file of the release is, and each update package's
GitHub `url` with its `size` and signature, which the update public key verifies.

A run changes the mirror in this order, so that the catalog never points at a file that is not
there:

1. While any file of the release is missing from the bucket, the catalog first points at GitHub
   for this release.
2. The missing files are uploaded and checked; files already in the bucket at the right size and
   SHA-256 are kept.
3. Once every file is in the bucket and served at its public address (checked with a one-byte
   range request), the manifest and then the catalog switch to the mirror.
4. Only then are the files of other releases under `tauri/releases/` deleted. Nothing else is
   ever deleted but the run's own lock, so LizzieYzy Next (Java)'s releases, catalog and update
   manifest, the HumanSL model and any other object in the bucket stay as they are.

| The run finds | It |
| --- | --- |
| The bucket with this release added, before any old file is deleted, over `R2_BUDGET` (counting every object in the bucket) | Uploads nothing, points the catalog at GitHub and fails. |
| A file at GitHub that does not have its listed size, SHA-256 or signature, an upload that fails, or a file the public address does not serve | Stops before switching, with the catalog on GitHub, and fails. |
| The manifest or catalog cannot be written | Fails; the catalog stays on GitHub and no old file is deleted. |
| A newer sequence in the bucket or on the pointers, at the start, before writing the manifest or the catalog, or before deleting any old file (a later run, or a withdrawal, got there first) | Writes nothing more and succeeds (`skip:`). |
| The bucket's manifest with this sequence but other content | Fails without writing. |
| The lock held by another run | Fails without writing; a lock not renewed for three hours is taken over. A working run renews its lock before each write, upload and deletion, and stops once another run has taken it over. |
| Everything already in place | Writes nothing but the lock (`unchanged:`). |

A failed run changes nothing on GitHub. Running the workflow again
(*Run workflow*, with *Only print what would change* cleared) completes the mirror of the current
decision, whatever earlier release failed; a withdrawal is mirrored like any newer sequence, its
earlier release's files uploaded again. Runs of the workflow take turns; LizzieYzy Next (Java)'s
publishing does not take turns with them, so `R2_BUDGET` must leave room for its next release
while both share the bucket.

The workflow uses the environment `website-mirror`, which should allow only the default branch:
secrets `R2_ACCESS_KEY_ID` and `R2_SECRET_ACCESS_KEY` (an R2 token with object read and write on
that one bucket), variables `R2_ENDPOINT` (the S3 API address,
`https://<account id>.r2.cloudflarestorage.com`), `R2_BUCKET`, `R2_PUBLIC_BASE` (the bucket's
public address, such as `https://download.example.com`) and `R2_BUDGET` (bytes). Only the step
running the tool sees them; pull requests never start the workflow. With the same values, a dry
run reads GitHub and the bucket and prints what it would upload, switch and delete, without
writing:

```sh
R2_ACCESS_KEY_ID=... R2_SECRET_ACCESS_KEY=... node tools/r2-release.mjs \
  --update-pubkey ~/.lizzieyzy-tauri-update.key.pub --repo qiyi71w/lizzieyzy-desktop \
  --endpoint https://<account id>.r2.cloudflarestorage.com --bucket <bucket> \
  --public-base https://download.example.com --budget 9000000000 --dry-run
```

It uses the GitHub CLI (`gh`) to read the pointers and the release. To try it against a local
S3-compatible store, pass that store's address as `--endpoint` and the bucket's address there as
`--public-base`, and `--github-base` for a server standing in for GitHub's release downloads.

### Trying an update locally

Acceptance builds (`--identity acceptance`) read the update sources from local servers instead of
GitHub when `LIZZIEYZY_TAURI_UPDATE_BASE` is set: a comma-separated list of base addresses, one
per repository in the order above, each serving `<base>/stable/lizzieyzy-tauri-update.json` and
`<base>/beta/lizzieyzy-tauri-update.json`. A repository without a base address (an empty item,
or one past the end of the list) is unreachable. These builds can also take a test public key
from `LIZZIEYZY_TAURI_UPDATE_PUBKEY`. Generate a separate test key, sign the packages and the
manifest with it, and never reuse the release key for a fixture. Write test manifests with
`--base-url` pointing at the local server. For local HTTPS servers (an accelerator stand-in, say),
`LIZZIEYZY_TAURI_TEST_CA` names a PEM certificate the build trusts besides the usual ones, and
`LIZZIEYZY_TAURI_DOWNLOAD_STALL_MS` shortens the 30-second wait for data before a download moves
on to its next address. `LIZZIEYZY_TAURI_TEST_DOWNLOAD_SITES` lists accelerator sites for
**Download source** in place of the built-in ones, as comma-separated `id=https://<server>/`
items each named by its id; under **Automatic** these are also the sites update manifests are
read through when no official address (GitHub, or a website mirror stand-in described below) gives
them in time. When `LIZZIEYZY_TAURI_UPDATE_BASE` or
`LIZZIEYZY_TAURI_RESOURCE_BASE` is set without `LIZZIEYZY_TAURI_TEST_DOWNLOAD_SITES`, built-in
accelerator sites are omitted so local acceptance runs never contact live public accelerators. The
record of accepted releases (`update-releases.json`) is per data folder, so a fresh data folder
starts with none.

`LIZZIEYZY_TAURI_TEST_R2_BASE` puts a local server in place of the website mirror, serving its
objects at the same paths, and `LIZZIEYZY_TAURI_TEST_R2` lists the parts of it the build may read,
`releases` (the **Official** manifest and packages) and `humansl`, separated by commas. Without
`LIZZIEYZY_TAURI_TEST_R2_BASE`, an acceptance build that has `LIZZIEYZY_TAURI_TEST_R2`,
`LIZZIEYZY_TAURI_UPDATE_BASE` or `LIZZIEYZY_TAURI_RESOURCE_BASE` set reads nothing from the mirror.
