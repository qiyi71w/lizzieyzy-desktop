# Platform verification

Resource acquisition and real engine analysis have been verified on Linux (private X11,
WebKitGTK), including downloads of the official KataGo v1.18.1 Eigen AVX2 AppImage and model
resources. Native integration runs have also exercised real CUDA analysis on Windows 11,
Metal analysis on macOS 27 / Apple Silicon, and CPU analysis on Ubuntu 24.04 GNOME Wayland,
with native Open/Save, SGF/GIB navigation, saved-record reopening and both window sizes.
Performance acceptance remains incomplete: macOS client working-set growth and GTK native-open
latency remain over budget. Some macOS 20-key navigation and GNOME small-window first-analysis
comparisons remain measurement-uncertain; these are not performance passes.

On Linux X11 with only VMware `vmwgfx` graphics cards, startup selects WebKit shared-memory
frame transport to avoid the observed DMA-BUF fence stall. GL rendering is retained; completed
frames are read back to shared memory, which has a copying cost. This does not select a software
renderer. Native Wayland, other graphics drivers and mixed-GPU systems keep their existing path.
Explicit graphics environment settings take precedence, including
`WEBKIT_DMABUF_RENDERER_FORCE_SHM=0` to retain WebKit's normal transport for diagnosis.
On Ubuntu 24.04 GNOME with Mesa 25.2.8 / VMware SVGA3D, the packaged compatibility route
has been exercised with both deb and AppImage: board display, keyboard focus, real analysis,
native Open/Save, record reopening and natural client/engine exit. The deb run covers both
window sizes; a native Wayland regression also passed without selecting SHM. This is functional
compatibility evidence, not a new performance pass or proof for other driver/WebKit versions.

**Board synchronization tool(Simplified)** (棋盘同步工具(简易版)) has been verified on Linux and macOS:

- X11, in a private X11 session (Xvfb with a window manager and a compositor) with the acceptance
  build, the `readboard_java/` prepared by `tools/readboard-java.mjs` (Temurin 25.0.5.1+2 runtime)
  and a CPU KataGo: the tool opened from the **Sync** (同步) menu and with `Alt+O` in the main
  window and in **Independent main board** (浮动主棋盘), read a board drawn in another window, turned
  its new move into a move of the record, clicked a move played here and KataGo's **Auto Play**
  (自动落子) move on that board, both confirmed by the next reading, and kept its **Two-Way Sync**
  (双向同步) choice after being closed and opened again. The acceptance deb (unpacked) and AppImage
  ran the menu, select-board and one-move sync part of this with their own runtime and jar.
- Ubuntu 24.04.5, GNOME 46, Wayland session, with the installed acceptance deb: the tool read a
  board shown in Firefox (a native Wayland window), turned its new move into a move of the record
  and clicked a move played here on that page, after GNOME's **Remote Desktop** dialog was granted
  with **Allow Remote Interaction**; closed and opened again, it did not ask again and synced and
  clicked as before. With the Java version's launch arguments (Temurin 21 or 25) the tool could
  read the page but its clicks reached only X11 windows, which is why a Wayland session adds
  `-Dawt.robot.screenshotMethod=dbusRemoteDesktop`. Other Wayland desktops, newer GNOME versions
  and Ubuntu 26.04 are not verified.
- Ubuntu 24.04.5, GNOME 46, X11 session, with the same installed deb: the tool got Java's
  arguments, no **Remote Desktop** dialog appeared, and it read a board in Firefox, turned its new
  move into a move of the record and clicked a move played here on it.
- macOS 27 (build 26A428) on an Apple Silicon Mac, with the acceptance-identity app from the
  Apple Silicon dmg (ad-hoc signed; the dmg carries the tool, its Temurin 25.0.5.1+2 runtime and
  their licences in the app bundle, and `codesign --verify --deep --strict` accepts the app): the
  Gatekeeper first-open steps in [docs/installing.md](installing.md) worked as written; opened from
  the **Sync** menu, the tool ran from the app's own runtime with Java's arguments, read a board
  drawn in another window, turned its new move into a move of the record and clicked a move played
  here on that board, confirmed by the next reading; after the program was quit and started again
  it kept its **Two-Way Sync** setting. macOS asked for screen recording and for control of the
  computer on behalf of the program, and neither needed a restart once allowed. The program then
  updated itself in place to a newer version: the tool ran from the new bundle's runtime and kept
  its setting, the new bundle passed the same signature check, and both permissions had to be
  removed and allowed again (see [board synchronization](online-and-sync.md#board-synchronization)).
  The Intel dmg was checked only for its contents and signature (its runtime started under
  Rosetta); the tool has not been run on an Intel Mac.
- Ubuntu 24.04.5, GNOME 46, Wayland session, upgrade, before the rename to LizzieYzy Next, while
  the deb package was still `lizzieyzy-next2`: the published 0.1.0 deb of the normal
  identity, which did not carry the tool, was installed and started, a settings file written by
  the tool (with **Two-Way Sync** on) was put in `readboard_java/` of its data directory, and the
  package was upgraded in place with `apt` to a normal-identity `lizzieyzy-next2` deb built from
  the code of that time (marked as a newer version for the test). The upgrade left the settings
  file unchanged; `Alt+O` in the upgraded program started the tool from the package's own runtime
  with the argument a Wayland
  session adds, the tool showed **Two-Way Sync** on as the file said, and it wrote the same
  settings back when its window closed. The current deb is the package `lizzieyzy-next`; going
  from an installed `lizzieyzy-next2` to it has not been tried.

**Capture tsumego** (抓取死活题) and the tsumego pictures have been verified with the acceptance
identity; the captured problem was a picture of 10 × 8 lines with 6 black and 4 white stones:

- Windows 11 x64 with two displays (100% and 150% scale, the second offset upwards), portable zip:
  each display got its own frozen picture; the problem on the second display was found and read
  correctly and Enter imported it. With **Hide the main window before
  capturing** (抓取前隐藏主窗口) off, then the default with two displays (it is on by default now),
  the main window stayed; with it on, the main window was left out of the pictures and Escape
  brought it back. **Open tsumego
  picture** (打开图片) through the system's file dialog and Ctrl+V of a copied picture
  each read and imported their problem.
- macOS 27 on an Apple Silicon Mac with one Retina display (scale 2), app from the dmg, after
  screen recording was allowed: the main window was hidden by default and left out of the picture,
  the problem was found on the double-scale picture and read correctly, and Return imported it;
  with the option off the main window stayed. Several displays are not verified on macOS.
- Ubuntu 24.04.5, GNOME 46, Wayland session, AppImage started through a desktop entry, with one
  display and with two (a virtual machine's two outputs side by side): the first capture showed
  GNOME's screenshot question while the main window was still shown. **Deny** ended the capture
  with the main window kept; **Allow** let the main window hide (the default on Wayland whatever
  the number of displays) and the whole-desktop picture open in one full-screen window, where the
  problem, also when it was on the second display, was found and read correctly, and Enter
  imported it.

On Windows only the **Board synchronization tool** (棋盘同步工具) is offered, as before. On Windows
11 x64, on an isolated desktop, the acceptance-identity portable zip, built before the rename to
LizzieYzy Next, showed no
simplified entry in the **Sync** menu or the bottom bar's **Sync** popup and opened the native
tool: its window appeared and the program reported it running. The installer, the portable zip
and the package manifest carry `readboard/` and no `readboard_java/`.

The release-candidate packages (version 0.1.0, both identities, every platform below) were built
from one commit and installed on real systems. They predate the renames: they
were named LizzieYzy Tauri, with the identifiers `io.github.qiyi71w.lizzieyzy-tauri` and
`io.github.qiyi71w.lizzieyzy-tauri.acceptance`. Under the intermediate name LizzieYzy Next 2,
already with the current identifiers, only the Windows packages of the normal identity were installed: on Windows 11 x64, on an
isolated desktop, the installer installed silently for the current user, the installed program
and the portable zip's program each started with a record and closed normally, and the
uninstaller removed the program, its uninstall entry and its shortcuts. A second set of the
earlier packages, identical apart from version 0.2.0,
served as the newer version. The packages of the normal identity carry no update key yet, so their
in-program update is not available; the in-program update routes were checked with
acceptance-identity packages signed with a separate test key and a local release source.

- Windows 11 x64, on an isolated desktop next to an installed LizzieYzy Next (Java), whose settings
  stayed unchanged: the normal installer installed for the current user, opened a record, ran
  next to the acceptance identity, was upgraded in place by the newer installer with settings
  kept, and was uninstalled with settings kept; the normal portable zip was extracted and
  started. The installer and the portable zip updated themselves from within
  the program; a wrong signature, a cancelled download, an installer that would not start, an
  unwritable or busy portable folder and an interrupted replacement each left the installation
  as it was, with a message. The uninstaller keeps the installer's remembered install folder
  (`HKCU\Software\qiyi71w\<product>`) as well as the settings.
- macOS 27 on an Apple Silicon Mac: the normal app from the Apple Silicon dmg (ad-hoc signed;
  Gatekeeper's assessment rejects it as not notarized) was copied to *Applications*, opened a
  record, ran next to the acceptance app, was replaced by the newer app and removed, keeping its
  settings both times. The Intel app was started only under Rosetta. The app updated itself in
  place; a package with a wrong signature and one that could not be unpacked left it unchanged.
  The Gatekeeper first-open steps in [docs/installing.md](installing.md) were checked on an
  earlier build with the same signing.
- Ubuntu 24.04 GNOME, Wayland (and one X11 session): the normal deb was installed with `apt`,
  started from the application menu and opened records, ran next to the acceptance deb, was
  upgraded in place and removed, keeping its settings; the normal AppImage ran through FUSE and
  was replaced by the newer file. The AppImage updated itself; the deb update went through GNOME
  Shell's own authorization prompt, both dismissed (nothing installed) and authorized.
- Ubuntu 26.04 in a container under a virtual X display (not a GNOME desktop): the debs of both
  identities were installed side by side, the normal deb upgraded and removed with its settings
  kept, the normal AppImage run; the deb update was checked with authorization, refusals,
  package-manager failures and interruption.

Not verified yet: Windows 10, macOS 15, Intel Macs, Ubuntu 26.04 GNOME, the Windows SmartScreen
prompt, and full input-method coverage on Windows and macOS.
