# Installing LizzieYzy Next

LizzieYzy Next is distributed as one package per system, architecture and form. On Windows and
Linux it installs next to LizzieYzy Next (Java); on macOS it replaces the Java app (see
[macOS](#macos)). It never changes or deletes the Java program's settings. At each
start it only checks whether Java's usual settings folders contain a `config.txt`. It reads the
Java settings when you preview an import from LizzieYzy Next (Java), and reads the Java folder again
when you confirm the import, for what it copies (see
[Moving over from LizzieYzy Next (Java)](#moving-over-from-lizzieyzy-next-java)). It does not register itself
for `.sgf` or `.gib` files.

| System | Package |
| --- | --- |
| Windows 10 22H2 / 11, x64 | `lizzieyzy-next_<version>_windows-x64-setup.exe` (installer) or `lizzieyzy-next_<version>_windows-x64-portable.zip` (no installation) |
| macOS 15 or later, Apple Silicon | `lizzieyzy-next_<version>_macos-arm64.dmg` |
| macOS 15 or later, Intel | `lizzieyzy-next_<version>_macos-x64.dmg` |
| Ubuntu 24.04 / 26.04, x64 | `lizzieyzy-next_<version>_linux-x64.deb` or `lizzieyzy-next_<version>_linux-x64.AppImage` |

## Check the download

Every set of packages comes with a `.sha256` file listing the SHA-256 of each package. Compare it
with the file you downloaded before opening it:

- Windows (PowerShell): `Get-FileHash .\lizzieyzy-next_<version>_windows-x64-setup.exe`
- macOS: `shasum -a 256 lizzieyzy-next_<version>_macos-arm64.dmg`
- Linux: `sha256sum -c lizzieyzy-next_<version>_linux-x64.sha256`

The packages are not signed with a paid code-signing certificate, so the system cannot tell you
who published them; download them only from the project's GitHub Releases and check the hash.
The project's website may later offer the current release from its own mirror once that is
approved (see [Updates](updates.md#the-website-mirror)); it does not yet.

## Windows

**Installer.** Run the `-setup.exe`. It installs for the current user only and needs no
administrator rights; the default folder is `%LOCALAPPDATA%\LizzieYzy Next` and you can choose
another one. If the Microsoft Edge WebView2 Runtime is missing, the installer downloads and
installs it. Installing a newer version over an existing one updates it in place. If you choose
**Uninstall before installing** (安装前卸载) there, only the program is replaced: none of your data is deleted.
The installer and the uninstaller use the system's language: Simplified or Traditional Chinese,
Japanese, Korean, or English for every other one.

Uninstall it from *Settings > Apps*. Your data is kept unless you tick one of the two options,
which are independent and start unticked:

- **Delete settings and logs** (删除设置和日志) deletes everything the program keeps in its own
  system folders ([listed below](#where-your-data-is)): settings, themes, logs, the **Save and
  load** (存档与读档) slots, automatically recovered games, web page sign-ins and the passwords
  and keys saved on this computer, which a portable copy of the program on this computer uses too.
  The engines and games folder stays, also at its default place in those folders. If it was being
  moved and the move is not finished, a later installation finishes or undoes the move at its first
  start.
- **Delete engines and games** (删除引擎与棋谱) deletes the program's subfolders of the engines
  and games folder, whose real path the page shows, **with every file in them**, including games
  and weights you put there yourself. Deleted games cannot be recovered. Files outside those
  subfolders are kept, and the folder with them. A later installation uses the default place again.
  If the folder was being moved and the move is not finished, only the folder in use is deleted; the
  other place is listed and nothing in it is deleted.

Links (symbolic links and directory junctions) are not followed: what they point to is kept. The
engines and games are kept when their folder cannot be found (its disk is not connected), cannot
be read or lacks the file that marks it as the program's (`.lizzieyzy-next-data`), and when the
record of its place cannot be read. Nothing is deleted while another copy of the program is
running. The last page lists what was not deleted and where it is, including earlier places that
may still hold engines and games, so you can delete it by hand. Where it names a folder that also
holds something you did not select, it says what to keep. A silent uninstall (`/S`) and an
update never delete any of this data.

**Portable zip.** Extract the zip to a folder you can write to (not under `C:\Program Files`) and
run `lizzieyzy-next.exe` in the `LizzieYzy Next` folder. Nothing is installed, and the program
keeps everything it stores in the `user-data` folder next to it: settings, logs, engines and
weights, saves, downloaded updates and the web view's data. You can move the whole
`LizzieYzy Next` folder to another drive or computer and keep using it; engines set up from
downloaded or imported files start from the new place without any change, and so do the
pictures and stone sounds you chose. The empty file `.lizzieyzy-next-portable` next to the
program is what makes it portable; do not delete it. The passwords and keys the program keeps
in the system credential store are the exception, the iKataGo passwords of engine commands among
them: Windows encrypts them for your user account on this computer, so they stay in
`%APPDATA%\cn.lizzieyzy.desktop\secure-credentials` and have to be entered again on another
computer (an iKataGo engine there says no password is saved and opens its entry; see
[iKataGo](engines.md#ikatago)). The SSH host keys you trusted stay with them, in
`%APPDATA%\cn.lizzieyzy.desktop\ssh-known-hosts.json`, shared with the installed program, so a
changed server key that one program refuses is refused by the other too, before a saved password
is sent; on another computer remote hosts are trusted again. An iKataGo password that the
credential store has taken stays on this computer: the command in the settings names it only as
`{saved-password}`. A password typed into an iKataGo command, or left in it by an earlier version,
is moved there when the program starts or saves its settings, but `user-data\config.json` can
still hold it in plain text: right after the first-start copy below (which does not change
commands), when the command is not one the move applies to (see [iKataGo](engines.md#ikatago)),
when the credential store does not take it, when the settings could not be written back at start,
or in an **Engine game** (引擎对局) side whose command no longer matches an engine entry. Check
`config.json` before you share the folder.

The first time the portable program starts where LizzieYzy Next is already installed with its
settings, before the portable program has a `user-data` folder, it asks whether to copy that
data into the folder and shows the space needed. **Copy data** (复制数据) copies the installed
program's settings, engines, saved games, logs and other data with a progress bar, then starts
the program; the installed program's own folders are only read, never changed. **Cancel** (取消)
stops the copy and removes what was copied. Closing the window during the copy stops it,
removes the partial copy and quits. If a file cannot be removed, the program retries cleanup
at the next start before asking again.
**Start empty** (从空白开始) starts with nothing
copied, and the question never comes back. Closing the question, or pressing Esc at it, quits;
the next start asks again. Engine commands and other paths in the settings that lead into the
installed program's engines and games folder point to the copies in `user-data\resources`; a path
anywhere else (for example an engine kept in a folder of your own) is copied as it is and still
leads to that place. The passwords and keys in the system credential store (iKataGo passwords
included) are not copied, but on this computer the portable program uses the same ones, so they
need not be entered again.
Web page sign-ins (the installed program's web view data) are not copied: sign in to those pages
again in the portable program. Links in the installed program's data (symbolic links and
directory junctions) are not copied; when the copy leaves anything behind, the main window lists
it once after it opens, and it stays where it was. When the installed program has not finished
moving its version `0.1.0` data, nothing is copied: start the installed program once, then open
the portable program again. Engines and games are copied from wherever the installed program
keeps them. If that folder cannot be read, for example because its disk is not connected,
nothing is copied either: connect the disk and choose **Copy data** again. The same goes while the
installed program is moving that folder or was interrupted at it: let it finish, or start it once. The details are in
[Settings and data](settings-and-data.md#data-folders).

The portable program needs the Microsoft Edge WebView2 Runtime, which Windows 11 includes and
Windows 10 normally receives with Microsoft Edge. If it
is missing, the program says so in a message box, records the startup failure when it can and
exits; install the *Evergreen* runtime from
<https://developer.microsoft.com/microsoft-edge/webview2/> and start it again.

**First start.** Because the files are not code-signed, Windows Defender SmartScreen can show
"Windows protected your PC" for a downloaded installer or program. Click *More info*, check
that the publisher is shown as unknown and that the file is the one whose hash you verified,
then click *Run anyway*. Do not turn SmartScreen off.

**An engine reports Windows error 206.** When an engine stops while starting and its output
names a DLL that could not be loaded with `Error code 206`, the failure window explains that the
path is too long. Move the engine's whole folder, with the DLLs in it, to a shorter path (for
example `C:\katago`), then change the engine's command in the engine settings to the new path.
Never move single DLLs. Engines installed through **KataGo auto setup** (引擎一键设置) and the
NVIDIA runtime are kept in the data folder below (`resources`), so a very long user-profile path
also lengthens theirs.

**A download says its encrypted connection was intercepted.** Something between the program and
the download server answered the HTTPS connection with data that is not encrypted, and kept
doing so after the program's automatic retries. This is usually software on the computer that
filters HTTPS, such as an ad blocker (AdGuard) or an antivirus scanning encrypted connections:
exclude `lizzieyzy-next.exe` from its HTTPS filtering (or turn filtering off for it), then start
the download again. Without such software, check the network and proxy settings. Diagnostics
record the failure category, not the server response.

## macOS

Open the `.dmg` for your Mac's processor (Apple menu > *About This Mac*: "Apple M…" is Apple
Silicon, "Intel" is Intel) and drag *LizzieYzy Next* to *Applications*. The app of LizzieYzy Next
(Java) has the same name, so this replaces it, together with the engines and weights inside the
Java app; the settings and data of the two programs stay separate.

The app is ad-hoc signed and not notarized by Apple, so Gatekeeper blocks the first start of a
downloaded copy:

1. Open the app. macOS says it was not opened because Apple cannot verify that it is free of
   malware. Click *Done* (not *Move to Trash*).
2. Open *System Settings > Privacy & Security* and scroll to *Security*. Next to the message that
   *LizzieYzy Next.app* was blocked, click *Open Anyway*.
3. In the dialog that follows click *Open Anyway* again, then confirm with Touch ID or an
   administrator password.

The app then starts, and later starts open it without asking. This allows only this copy of the
app; do not turn Gatekeeper off. These steps were checked on macOS 27 on Apple Silicon; they have
not yet been checked on macOS 15 or on an Intel Mac.

The app carries the **Board synchronization tool(Simplified)** (棋盘同步工具(简易版)) with its own Java
runtime (about 60 MB of the download); no Java needs to be installed. Its first use asks for the
screen recording and computer control permissions, and after each update of the app they have to be
removed and allowed again: see [board synchronization](online-and-sync.md#board-synchronization).

The KataGo packages **KataGo auto setup** downloads for macOS are built for macOS 15 or later. On
an older macOS the program does not start them: the failure window (and **KataGo auto setup**'s
engine check) says which macOS the engine needs and which one this Mac runs. Upgrade macOS, use
**Remote Compute** (远程算力), or configure a local engine built for your macOS; downloading the
package again or adding DLL files does not help. Engines you configure yourself are not checked.

## Linux

**deb (Ubuntu).** `sudo apt install ./lizzieyzy-next_<version>_linux-x64.deb` installs the
program and the WebKitGTK and GTK libraries it needs; it then appears in the application menu as
*LizzieYzy Next* and as the command `lizzieyzy-next`. Installing a newer `.deb` upgrades the
package `lizzieyzy-next` in place; `sudo apt remove lizzieyzy-next` removes the program and
keeps your settings.

**AppImage.** Make the file executable (`chmod +x`) and run it. It contains its own WebKitGTK
and uses the system's GTK, Wayland and graphics libraries. It needs FUSE to mount itself
(`fusermount3`, from the `fuse3` package, which Ubuntu desktops include). Without FUSE it
prints "Cannot mount AppImage"; run it with `--appimage-extract-and-run` instead.

Both packages carry the **Board synchronization tool(Simplified)** with its own Java runtime
(about 65 MB of the download); no Java needs to be installed. In a Wayland session on Ubuntu 24.04
with GNOME 46 its first **Select Board** (框选棋盘) asks for GNOME's **Remote Desktop** permission;
other desktops and newer GNOME versions have not been tried. See
[board synchronization](online-and-sync.md#board-synchronization).

Packages are built on Ubuntu 24.04 and need at least its system libraries (glibc 2.39).

## Updating

**Help** (帮助) > **Check for updates** (检查更新) updates every installation from within the program; a
portable folder stays portable, and a deb is installed by the system package manager after the
system's authorization prompt. This needs packages built with the project's update key; the
current packages have none yet, so **Check for updates** says that this version has no update signing
key and does not go online. Until then, install a newer package by hand: run the newer installer,
replace the portable folder's files, the app in *Applications* or the AppImage file, or install
the newer `.deb` with `apt`. Your settings are kept either way. See [Updates](updates.md).

## Where your data is

Settings (`config.json`, `persist.json`, with your themes, opening libraries and credentials) and
the rest of your data (logs in `logs/journal-v1/`, engines, weights and automatically saved games
in `resources/`, saves) are kept per user, in folders named after the application identifier
`cn.lizzieyzy.desktop`:

| System | Settings | Logs, engines and other data |
| --- | --- | --- |
| Windows | `%APPDATA%\cn.lizzieyzy.desktop` | `%LOCALAPPDATA%\cn.lizzieyzy.desktop` |
| macOS | `~/Library/Application Support/cn.lizzieyzy.desktop` | the same folder |
| Linux | `~/.config/cn.lizzieyzy.desktop` | `~/.local/share/cn.lizzieyzy.desktop` |

On Linux, `$XDG_CONFIG_HOME`, `$XDG_DATA_HOME` and `$XDG_CACHE_HOME` take the place of `~/.config`,
`~/.local/share` and `~/.cache` here and below when they are set.

Version `0.1.0` kept everything in `%APPDATA%\cn.lizzieyzy.desktop` on Windows; a later version
moves its data over at the first start (see
[Data folders](settings-and-data.md#data-folders)). Engines, models and automatically saved games
are brought together in `resources/` at that start as well; going back to version `0.1.0`
afterwards is not supported.

The **Save and load** (存档与读档) slots (`save/save.json` with `game<N>.sgf`/`.png` and the
automatic slot `autoGame1`/`autoGame2`) are kept in the folder that holds `logs`. Saved games of
LizzieYzy Next (Java) come in only through the Java import, as copies; Java's own `save` folder is never
written.

The installer uses these folders; the portable zip keeps the same files in its own `user-data`
folder instead (see [Windows](#windows)). Uninstalling or deleting the program does not delete
these folders, nor an engines and games folder you put
[in another location](settings-and-data.md#location-of-the-engines-and-games-folder), except for
what you tick in the [Windows uninstaller](#windows); deleting a
portable folder deletes its `user-data` with it.

On macOS and Linux, removing the program asks nothing about your data. To delete it, close the
program first, then delete by hand. If the program ended while it moved the engines and games
folder, start it once more before that and before you delete any file below: it finishes or undoes
the move, and only then do you know where the folder is.

- **Engines and games**: the folder **Engine settings** (引擎设置) > **Location** (存放位置)
  shows; look it up before you remove the program. Unless you changed it, it is `resources` in the
  folder for logs, engines and other data above. If you chose another location, the file
  `engines-and-games-folder.json` in that same folder names it; delete this file too, so that a
  later installation uses the default place. If `folder-move.json` is there as well, a move to
  another disk is not finished yet. Delete the whole folder only if nothing of your own is in it.
  Copy the games you want to keep from its `games` folder first.
- **Settings and logs**: everything else in the folders above. To keep your engines and games, do
  not delete these, which are not settings or logs:
  - `resources`, and `engines-and-games-folder.json`, which names the folder when you chose another
    location;
  - `folder-move.json`, which the program needs to finish an interrupted move of the folder;
  - `strength-models`, `strength-humansl40-policy-cache`, `contribution`, `MyGames`, `EngineGames`,
    `AnalyzedGames` and `ContributeGames`: models, contribution files and automatically saved games
    of an earlier version that are not in `resources` (or the location you chose) yet. If you see
    any of them directly in the folder for logs, engines and other data, they have not been brought
    together: start the program once to do that, or keep them where they are;
  - anything whose name is one of these followed by a dot and more, such as
    `resources.move-0.1.0`, a copy that was cut off;
  - any other folder with a `.lizzieyzy-next-data` file in it, which marks an engines and games
    folder (the file is hidden: show it with Command-Shift-Period in Finder, or with `ls -a`), and
    any folder named like one in `resources`, such as `engines`, `weights` or `games`.

  Also delete
  `~/Library/Caches/cn.lizzieyzy.desktop` and `~/Library/WebKit/cn.lizzieyzy.desktop` on macOS, or
  `~/.cache/cn.lizzieyzy.desktop` on Linux. Saved passwords and keys are in the system's credential
  store: on macOS delete the entries whose names start with `cn.lizzieyzy.desktop.ai-commentary`
  in *Keychain Access*; on Linux run `secret-tool clear application cn.lizzieyzy.desktop`.

**Help** > **Diagnostics
and Logs** (诊断与日志) shows the log files of the running program.

If `config.json` is damaged (its content is not settings), the program keeps it in the same
folder as `config.json.unreadable-backup` (`.1`, `.2`, … when that name is taken) and starts with
the default settings. If the file cannot be read at all (its permissions changed, or it is a
link to a drive that is not there), or a damaged file cannot be kept as that backup, the program
starts with the default settings, leaves the file untouched and says why when you change a
setting: `config.json` is not written in that run. What the program keeps in other files, such
as the window placement in `persist.json`, is still saved. Once the file can be read again,
starting the program brings your settings back. A damaged file is not repaired: once the backup
can be made, the next start keeps it as described above and uses the default settings.

On Linux and macOS the settings files the program creates, and that backup, can be read by your
account only. Replacing a settings file preserves its Unix permission bits.

On Windows, new files inherit folder permissions. When replacing settings, game records or
exported pictures on a volume with file access lists (such as NTFS), the program checks the
temporary file's access restrictions before writing any content. If it cannot read or preserve
the original restrictions, the save fails and the original stays in place. In particular, it
will not replace a symbolic link or an EFS-encrypted file. For a link, save directly to its
target. For other failures, check file and folder permissions or choose another protected
location. FAT and exFAT have no per-file access lists; keep sensitive settings on a volume that
supports them.

Test builds named *LizzieYzy Next Acceptance* (`lizzieyzy-next-acceptance_…`) are for automated
testing. They use the identifier `cn.lizzieyzy.desktop.acceptance`, their own
install folder, package and data folders, and do not touch the normal program's data.

## Moving over from LizzieYzy Next (Java)

On first start the app opens its setup guide (**Settings** (设置) > **Initialization settings**
(初始化设置) opens it again later at the engine step). The first page offers **Full import**
(完整导入), **Engines only** (仅导入引擎) and **Start fresh** (全新开始). If the guide finds a
Java settings folder it selects full import; otherwise it selects a fresh start. You can still
choose either import and browse for the folder. A fresh start goes straight to engine setup.
Restarting keeps your choice. Once the import succeeds, restarting resumes at engine setup or
where you left off afterwards. The guide also covers rules, appearance, the win-rate graph and
analysis habits. Only values brought over by the import are marked as imported.

Before you import or download anything, the **Import settings** (导入设置) and **Engine** (引擎)
pages let you put the [engines and games folder](settings-and-data.md#location-of-the-engines-and-games-folder)
on another disk, or use one you already have, for example after reinstalling the system. The engine
page then offers the engine packages and weights in that folder, so you need not download them again.

**Help** > **Import settings from LizzieYzy Next (Java)** (从 LizzieYzy Next（Java 版）导入设置)
offers both imports later. [**Engines only**](settings-and-data.md#importing-lizzieyzy-next-java-settings)
adds selected engines without switching or starting one. Repair moved paths in the preview.
You can start an engine from the report or, if you kept an entry with missing files, fix its
command in the engine list first.
Expand each selected entry to copy its SSH or iKataGo password. Review any shared accounts
before confirming. You can leave the passwords in Java and enter them later in
**Engine settings** (引擎设置).
Finishing, skipping or confirming that you want to close the first-use guide applies your startup
choice unless an engine is already running. A full import outside the guide reloads engines
immediately. The full import preview
shows what needs attention (engines or files it cannot bring, values it cannot use, credentials,
settings whose feature is not available here yet) and which current settings it would replace. When
the import is confirmed, diagnostics record totals without the setting names or values.
Making the preview reads the Java
files and changes nothing. Nothing is written until you confirm, and a failed or cancelled import
leaves the current settings as they were.

Confirming reads the Java side again for the files the import copies: the strength models in the
Java folder's `strength-models` folder, the board, background and stone pictures Java's
settings point to and, when **Copy the engine files into LizzieYzy Next** (把引擎文件复制到
LizzieYzy Next) is ticked in the preview, the engine programs, dependencies, weights and configs
used from the Java folders. In the guide, expand **Engine details** (引擎明细) and select an
engine name to check where its files will be used and which engines share a config. Keep files still used
in their original locations (see
[Importing LizzieYzy Next (Java) settings](settings-and-data.md#importing-lizzieyzy-next-java-settings)).
If you copy more engines later, both import modes recognize unchanged shared configs.
If you edited a local copy, choose whether the new engines should use it or a separate
copy of the Java file.

Passwords and keys (analysis SSH, cloud engine, AI explanation, **Contribute** (跑谱贡献) account
and command) are copied only when you tick them; they go to the system credential store, never
into `config.json`, the report or the logs. The cloud engine's token and password are read from
where Java kept them (the system credential store or Java's own files) when you confirm with
their box ticked; on Windows the preview already looks them up and offers only those it finds (see
[the lookup order](settings-and-data.md#importing-lizzieyzy-next-java-settings)). For the AI
explanation key the preview only checks that Java kept one; the key
is read and copied when you confirm with its box ticked. Without a credential store they are
kept until you quit. In a full import, an iKataGo command's password goes to the credential store as the
import saves the settings, and the command keeps only `{saved-password}`; without a credential
store, or when the store does not take it, the command keeps the password as Java wrote it (see
[iKataGo](engines.md#ikatago)).
An engine command carrying a key or token comes over only when you tick that engine; an
engine-match side using such a command comes over with it. The analysis-engine command has no
such choice: one carrying a key or token is not imported (enter it again in the analysis
settings).

The import never writes the Java folder, its engines or its weights. On Windows and Linux
LizzieYzy Next (Java) keeps working side by side; on macOS installing this app has replaced the
Java app (see [macOS](#macos)), but Java's settings folder and the work data in it are left as
they were. Settings of the earlier LizzieYzy Next Tauri preview are not imported; SGF files it
saved open like any other SGF. This app does not register itself as the handler for `.sgf` files.
