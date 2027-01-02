# Settings, data and LizzieYzy Next (Java) import

Importing LizzieYzy Next (Java) settings and where the program keeps its data.

## Importing LizzieYzy Next (Java) settings

- To add engines without replacing settings, choose **Help** (帮助) > **Import settings from
  LizzieYzy Next (Java)** (从 LizzieYzy Next（Java 版）导入设置) > **Engines only** (仅导入引擎).
  You can also choose **Engines only** in the [first-use guide](installing.md#moving-over-from-lizzieyzy-next-java)
  or **Add** (新增) > **Import engines from Java** (从 Java 版导入引擎) in the
  [engine list](engines.md#engine-list-and-engine-options).
  Browse to the folder with `config.txt`. If the engines use paths relative to the Java program,
  also choose its program folder. In the preview, click a name to check the command and paths.
  Possible duplicates stay unchecked, even when you select all. Expand one to compare settings,
  then check it to add a separate entry under the name shown. To replace an idle entry instead,
  select the target in that row and check the row. Review all replacements together before
  confirming. Each keeps its position, category and default or last-used status. To replace an
  engine in use, first end the task and preview again. The report lists the results and lets
  you start an imported engine.

  **Imported from this source** (曾从此处导入) marks an engine that came from this very entry,
  through either kind of import. A full import leaves no such mark on an engine whose entry holds
  a credential. If the entry has changed in Java since, the preview lists the
  differences. When Java has or had several entries with the same name and command and it is not
  certain which one an engine came from, the mark is left out; the engine is still listed as a
  possible duplicate. Of each entry the settings keep only one-way fingerprints for this, never
  made from a password or another recognized credential. That Java listed several such entries
  stays recorded after the imported engines are deleted or replaced.

  SSH and iKataGo entries normally bring only their connection details. To copy a password,
  expand a checked entry and tick **Copy password for** (复制密码) beside the account. For an
  iKataGo client running over SSH, choose each password separately. Selecting all engines
  copies no passwords by itself. An entry that needs a cloud account or whose credentials
  cannot be safely separated is skipped.

  Review the listed entries before approving a shared password change. All entries with the
  same SSH user, host and port or the same iKataGo user name use that account's password.
  Choose just one password if the source has different ones for an account. Unchecking an entry,
  changing its replacement target or opening a new preview clears its permission. If the system
  credential store cannot save the change, retry without copying passwords. The report tells
  you which passwords to enter or check in **Engine settings** (引擎设置).
  After repairing local paths, check the password selections again. A selection carries over
  only if the entry, account, affected engines and stored password are unchanged.

  If files moved, expand an entry to choose its program, weights or individual configs.
  If other entries use the same file, even unchecked ones, the preview lists them and asks
  whether to change them too: **Change all** (一起换) or only this entry, such as
  **Change only #1** (只换 #1). To resolve relative paths again, change the Java program
  folder. For a moved directory, choose **Repair paths in bulk** (批量修复路径), enter the
  old and new full folder paths, then choose **Update preview** (更新预览). The subfolder
  structure stays the same. Repeat for other folders. These changes affect only local paths
  in this preview, not remote commands, existing entries or the Java files. Check the file
  destinations and select the entries to import.
  For an iKataGo entry with a password, choose a client whose file name starts with `ikatago`;
  other programs cannot use a [saved password](engines.md#ikatago), and the entry is skipped.
  If a repair means the existing entry you chose can no longer be replaced, choose again
  between keeping both and another entry before importing.

  Entries with missing files start unchecked. To keep one for later, check it yourself and
  confirm the missing files before import. The report lists entries that still need repair.
  Fix their commands in the engine list before starting them. If a file disappears during
  copying, the whole batch fails instead. Restore the file or update the path and retry.

  **Copy the engine files into LizzieYzy Next** (把引擎文件复制到 LizzieYzy Next) is on by default
  for this choice. Only the selected entries bring over files, including dependencies from
  their program folders. The estimate changes with your selection. Turn copying off to use
  the originals. Files outside the Java folders stay in place either way, and so does a CA
  certificate file named in a command, even if its program folder is copied. Keep any files still
  used in place: moving or deleting them can prevent an engine from starting. The report
  identifies engines that still use the Java folders and shows added space and files reused,
  counting shared files once under their first selected entry.

  A copied program keeps the file name its command uses, also when that is a link to a file
  with another name. If a different file in the copied folder has that name, the engine keeps
  using the original program and still needs the Java folder. The same goes for a program,
  weight or config whose copy would have both `'` and `"` in its path, which a command cannot
  hold: it is not copied. If copying would stop an iKataGo
  engine from using its saved password, the preview names the engine and the import waits until
  you turn copying off.

  During copying, choose **Stop import** (停止导入) to return to your selection. Stopping,
  closing during copying or a failed save leaves the batch unapplied. If the source changes,
  check the refreshed preview before retrying. Unchanged entries keep their selection.
  If the Java settings cannot be read, restore them and choose **Preview** (预览) again;
  the selection and repaired paths are kept.
  If another window has saved different settings, this window stops saving settings
  to protect those changes. Reopen the app before importing again.
- For **Full import** (完整导入), use the guide's **Import settings** (导入设置) step at the first
  start (no settings of this client yet) and **Help** > **Import settings from LizzieYzy Next (Java)**.
  Choose the Java settings folder (the one with
  `config.txt`; Java's per-user folders such as `~/.lizzieyzy-next` and, on Windows, the shared
  `LizzieYzyNext` folders are suggested when they exist). The preview shows how many settings come
  over and the engine list, and under **Needs attention** (需要留意) only what may need the user:
  Java files that cannot be read, invalid values, engines left out, settings this client does not
  support yet, saved games that cannot be read and, after the import, credentials that were not
  copied. Java window positions, settings Java no longer uses (including keys earlier Java
  versions left in `config.txt`, such as the Zen position estimate's), Java's own bookkeeping and
  what was not chosen are not listed. After the program has handled the credentials, it records
  import totals in the daily log, without setting names or values. Imported: record settings
  (load komi, go to last move, replace
  prompt), language, stone sounds on or off, **Board synchronization tool settings** (棋盘同步工具选项),
  **Do not play sounds during sync** (同步时不播放落子声) and the **Do not show again** (不再提示) of the
  **Custom Compute** (自建算力) pondering notice, the editing settings (double click, drag,
  right-click menu or back, new-board prompt, markup tools, **Other** (其他) board size), recent
  records, last folder, the engine list with its default and start-up choice,
  each engine's thread policy and benchmark results and its GTP configuration profile, analysis
  limits and interval, fast engine change, limit notice, **Automatically check that engines are
  alive** (自动检测引擎是否存活), KataGo rules, the start-up benchmark choice, the network proxy
  (**Download source** (下载源) and its custom accelerator address are this program's own and stay
  as they are; Java's `update-source` is reported as not carried over, see
  [Updates](updates.md#where-downloads-come-from)) and
  the board display settings (coordinates and **Board coordinates** (棋盘坐标)'s size and **Bold**
  (加粗), also those in themes, move numbers including the older `show-move-number` keys, **Win
  rates beside names** (姓名旁胜率) `show-name-winrates`, move-rank marks and judgement, candidate
  rows and options, next-move hints, sub-board mode, pure-network ownership style), **Large win
  rates** (黑白胜率大字)'s style, **Keep on top** (窗口置顶) and bounds (`big-winrate-*`; unlike
  Java's other window positions, these bounds are imported), the analysis-information settings
  described in [Analysis](analysis.md#analysis-information) (graph, **Kata Position** (Kata形势),
  scoring rules, AI match, **Independent candidates list** (独立选点列表) options, **Append
  candidate info to comment** (记录选点信息到评论中); Java's window and column positions are
  reported as not usable), **Automatically run quick analysis** (打开棋谱后自动快速分析), **Deep
  analysis settings** (精析设置) (with its **Remote engine** (远程引擎) and
  `analyze-update-interval-centisecssh`), **Deep analyze move range** (局部精析)'s range, the
  lightweight model choice, **Whole-game deep analysis** (整盘精析) depth
  (`ui.whole-game-analysis-deep-visits`) and the **Problem moves** (问题手) settings, the **New
  game** (新对局) dialog values, AI time, random start and **AI ponder** (AI后台思考)
  (`new-game-handicap` is Java's list position), the **Engine game** (引擎对局) dialog and **Engine
  game config** (引擎对局设置) values (`engine-pk-*`,
  `new-engine-game-*`, `engine-game-match-rules`, per-side time modes and resignation thresholds,
  the **Opening breadth** (开局广度) / **Opening aggressiveness** (开局激进度) values
  `engine-game-first-wrn`, `engine-game-second-wrn`, `engine-game-first-pda`,
  `engine-game-second-pda`, each read only within its range) and the automatic moves and engine
  match toolbar values in `toolbar-parameter`, and the **AI Coach** (AI 陪练) settings
  (`human-sl-training-last-settings`: the opponent `level` and **AI thinking time** (AI 思考时间)
  `pace` the newer Java saves, or an older Java's rank, preset and move time read as described
  under **AI Coach**; Java's `LIVE_FEEDBACK` is **Live feedback** (边下边提醒) and its retired
  `LIVE_CORRECTION` becomes **Live analysis** (边下边分析)), HumanSL model path
  (`katago-human-sl-model-path`), **Strength estimate** (棋力评估)'s **Prepare automatically while
  analyzing** (分析棋局时自动准备) (`strength-humansl-background-enabled`; the models in Java's
  `strength-models/` folder are copied into this client's, once, keeping their names) and
  **Phases** (分阶段) boundaries (`strength-phase-bounds`, imported only when usable as described
  under **Strength estimate**), the **Tsumego frame** (死活题) choices (`tsume-go-attaker`,
  `tsume-go-ko-threat`, `tsume-go-wall-distance`; an unknown choice acts like
  Java's **Auto detect** (自动检测) / **None** (无)), the **Tsumego** (死活)
  toolbar button (`show-tsume-go-menu`) and the **Capture Tsumego** (抓取死活题) thresholds
  (`capture-*`, the gray offset under Java's `capture-gray-percent`) — only values Java itself
  accepts. **Sensitivity** (灵敏度), which this client adds to the **Capture Tsumego**
  **Settings** (参数设置) for every way a problem picture is read, has no Java value and starts at
  `50` (a settings file without it reads `50`). **Hide the main window before capturing**
  (抓取前隐藏主窗口), also new, is saved only once switched (in the instructions window at once, in
  **Settings** by **Confirm** (确定)); until then, and in a settings file without it, it follows the
  displays: on with one, off with several (on Wayland, where the whole desktop is one picture,
  on). **Settings** saves its values only when each is a
  whole number in the range its label gives (`0`–`100` for **Sensitivity**); otherwise it names
  the first field that is not and stays open, and **Restore defaults** (恢复默认) fills in the
  defaults, and gives **Hide the main window before capturing** back to the displays, for
  **Confirm** to save. A value brought over from Java or kept in a settings file outside its
  range is read as the nearest value in range until it is saved again. **Sensitivity** tuned while
  aligning a picture or a capture is saved on its own and leaves such a value as it is.
  Java's own themes also come over: every folder of Java's `theme/` (in the Java folder, else the
  Java program folder) that holds a `theme.txt` becomes a theme of this client with the same
  name, together with the board, background and stone images it shows, found as Java finds them
  (relative to that theme's folder, or absolute) and copied into the theme. A TIFF picture, which
  Java reads but this client's window cannot show, is converted to a PNG of the same name
  (`board.tif` becomes `board.png`; a different picture already using that name in the theme gets
  the next free name, such as `board-2.png`). An image the theme
  itself lacks follows Java's fallback: the default theme's image setting (the theme keeps
  following it), else the file of that name in `theme/`, else the built-in picture. The theme
  Java had selected stays selected (a bundled theme deleted here is listed again), and Java's
  translated `默认` / `Default` entry selects the default
  theme. An untouched copy of a bundled theme is skipped; a changed one (its folder named in any
  letter case) becomes the user's copy of that bundled theme, whose own files are not changed.
  A user theme folder replaces only the theme of exactly its name, so folders such as `Mine`
  and `mine`, where the file system allows both, come over as two themes. A theme folder that cannot be read,
  whose TIFF picture cannot be decoded, or whose `theme.txt` holds values no theme can use (such
  as a colour channel above 255), is listed as not usable with those keys or that picture and is
  not imported; the other themes and settings still come over. `default` is
  this client's default theme and `java-soft` the theme Java's Morandi palette is here, so a Java
  theme folder named `default` or `java-soft` comes over as "default (LizzieYzy Next (Java))" or
  "java-soft (LizzieYzy Next (Java))" (and stays selected if Java used it). Such themes an
  earlier version imported as "default (LizzieYzy Next)" or "java-soft (LizzieYzy Next)" are
  renamed when the program starts, and the theme choice follows them, so importing again finds
  them instead of adding a second copy. If a theme of the new name already exists, the earlier
  one keeps its name, and an import that brings that Java theme lists the
  existing one as replaced, as for any other theme of the same name. Replacing
  a theme of this client with the same name is listed with the theme names and needs the same
  confirmation as other settings; the folders are written in the same change as the settings,
  so a refused or failed import leaves this client's themes as they were.
  Automatic-analysis conditions (`analyze-all-branch`, all ten `auto-ana-diff-*` keys,
  `exit-auto-analyze-by-pause`, `exit-auto-analyze-tip`) and `toolbar-parameter` slots 0–8,
  47 and 48 also migrate with Java's restore rules: an empty start becomes 1, empty time 2
  seconds, other empty limits stay empty, the time condition is on as Java always shows it, and
  the visit limits, auto-save and sides follow their saved choices.
  Java's marker for its own bundled KataGo package is reported as not
  applicable. Java's **Use no-capture rules for Gomoku** (五子棋无提子规则) is not imported: this
  client has no such setting, a record is a Go or a Gomoku record (see
  [Records](records.md#editing)). When it was on, the report adds a line for it saying `To play
  Gomoku, create a new Gomoku game record.` Engines keep using the Java engine and
  model files: relative paths are resolved as Java launches them (a bare program name is looked
  up on `PATH`; relative files, including a Java engine's `-jar` file, in the Java folder or an
  optional Java program folder), and missing programs or `-model`/`-config` files are listed
  without starting anything. A program folder that is this client's own installation (or inside
  it) is not used as the Java program folder, and the preview says so.
  When engines, or a customized local command of **Deep analysis settings**, use files
  inside the Java folder or the given Java program folder, the preview
  offers **Copy the engine files into LizzieYzy Next**, on by default,
  with an estimate of the space needed for your current selection. Turn it off to keep using
  the originals in the Java folders. For engines that require
  **Copy credentials** (复制凭据), the estimate includes their files only when you grant permission.
  It updates when you change that choice. If every file is already here, the preview says no
  extra space is needed. Whether a file
  is inside those folders is decided by where it really is, with links and `..` resolved: a file
  that really lies elsewhere, also when a command reaches it through a link or a `..` path, or a
  link deep in a copied program folder points out of the Java folders, is never copied, and the
  engine keeps naming it where it is. A file really inside is copied, also when the Java program
  folder was given through a link. With it ticked, the import copies before writing the settings, with progress and a
  **Stop copying** (停止复制) button; stopping or a failed copy leaves the settings and the
  engines and games folder unchanged. Each engine program's folder (for a `java -jar` engine, the JAR's
  folder) is copied whole, once however many
  engines use it, under `java-import/engines/` in the engines and games folder. For a program directly
  in a Java root only the program and adjacent libraries come over. A copied program keeps the
  file name its command uses, as described for **Engines only**; the one exception is a command
  with a password that starts an iKataGo client through a link not named `ikatago…`: its copy
  takes the client's own name, so that the password can be kept out of the settings.
  Select an engine name in
  the preview or report to see the original files, where each will be copied or reused and
  which other entries use it. Files left in place, including CA certificate files named in a
  command, are still needed: moving or deleting them can stop the engine from starting.

  Entries using the same configuration file share one copy. Editing that copy affects all
  those entries. Separate files stay separate even if they have identical names and contents
  or both contain factory settings. Multiple configurations keep their order. Standalone
  configs go under `java-import/configs/`; existing client configs are neither substituted
  nor overwritten. A weight in a copied program folder stays there without another copy.
  Standalone weights are reused by content; new catalog weights use the catalog name and
  other supported weights go into `weights/` as **Import custom weight** (导入自定义权重) does.

  A successful copy keeps source and entry identifiers, relative destinations and content
  fingerprints under `java-import/history/`, not commands or passwords. Keep these records
  with the resources. Without a matching record the importer does not assume an earlier
  program or config is the same source. If a program or one of its dependencies changes,
  the new version goes in a separate folder.

  Both import modes recognize a shared config after you reopen the client. Check the
  file details, or the choices below the list when a version has to be chosen, to see
  which entries use each local copy. If neither side changed, the new entry shares that
  copy. If only the Java file changed, the preview selects a separate copy of the new
  version. If you edited the local copy, choose whether the imported engines use the one
  **From LizzieYzy Next** (LizzieYzy Next 里的) or the one **From Java** (Java 版的), saved
  as a new file. You must choose when the two edits differ.
  Choosing a version for a new entry does not rewrite other entries or overwrite files.

  If you deleted a local copy, you can restore it from Java. Check the listed entries
  before confirming: they will use the restored file too. To leave them alone, copy
  the Java file separately. If the Java file is also missing, locate it before copying.
  If a program also reads the config under another name, restoring the missing copy
  reconnects both names. If the other file changed or the link cannot be verified,
  choose a separate copy instead. If the local file changes during import, check the
  refreshed choices before retrying. After import, the file details list the entries
  that now use the copy, including those that regained access to a restored file.
  Only one import
  at a time, of any running copy of this client, puts its files in place; another one meanwhile
  is refused until it is tried again. On a drive without hard links (exFAT or FAT, as on many USB
  sticks, for example under the portable program), the files are copied into place instead of
  linked. If a program also needs the same config under a second name beside the program,
  choose a drive with hard links: the import stops rather than creating two independent
  files. A file already at the destination is never written over. The commands then
  name the copies, saved relative to the engines and games folder. Copied engines are not engine
  packages: the report notes they are not managed here and can be replaced with this client's
  package in **Engine settings > Engine packages** (引擎设置 > 引擎包). On macOS, a local engine
  whose files were inside a LizzieYzy Next (Java) app that is no longer there (replaced by this
  client, moved or deleted) is marked in the report, which says to download an engine package
  instead. Remote (SSH) engines keep their command as written (their files
  are on the host) and need a key file that exists when they log in with a key; a default or
  last engine choice that points to a left-out engine is left out too. An engine whose command
  or name holds a credential, or a remote engine with a saved password, is imported only after
  ticking **Copy credentials**; **Deep analysis settings**'s remote password has its own box.
  Private fields among an engine's GTP or thread parameters are not imported; the other
  parameters are.
  Java's encrypted passwords go to the credential store described under [remote
  engines](engines.md#remote-engines), and credential values never appear in the preview, report
  or logs. Java writes an iKataGo password into the engine command in plain text; with **Copy
  credentials** ticked, the import moves it to the credential store in the same step that saves the
  settings, when the store takes it and the command is one the move applies to (see
  [iKataGo](engines.md#ikatago)): the settings are then never written with it, and the command and
  the **Engine game** sides that name it keep `--password "{saved-password}"`. Otherwise (no
  credential store, the store does not take it, or another kind of command) the command keeps the
  password as Java wrote it, in `config.json`. Folder names with characters such as `&` or `;`
  do not prevent the move: the import quotes such paths in the command. If an iKataGo command
  could still not use its saved password, or names no user (`--username`) to keep it for, the
  preview names the engine and what to do, and the import waits. What counts is where the files
  will be used from, so turning copying on or off can be the way out.
  Cloud provider settings, launch arguments, cached model catalog and custom links also migrate.
  Remembered cloud token and password each have a separate, initially unchecked consent box.
  On Windows they are looked up where and in the order Java reads them: first Java's system
  credential folder `%APPDATA%\LizzieYzy Next\secure-credentials` (`AppData\Roaming` in the user
  folder when `APPDATA` is not set), then `secure-credentials` in the Java settings folder and,
  for a portable Java, the older folders Java moves credentials from; when none has it, the value
  an older Java version left in `config.txt`. The preview offers only a token or password this
  lookup finds (without keeping the value), and the apply reads it through the same lookup, so
  what the preview offers is what is imported. A portable Java whose settings folder was moved
  out of its program folder leaves the lookup without a way to those older folders. So when, on
  Windows, the chosen settings folder is not inside a portable Java program and Java's settings
  say a Zhizi token or password was remembered that this lookup did not find (each is judged
  on its own, so one that is missing is enough even when the other was found), the preview
  shows the **LizzieYzy Next (Java) program folder** (LizzieYzy Next（Java 版）程序文件夹) row
  with a note (`LizzieYzy Next (Java) remembered the Zhizi Cloud sign-in details, but they were not
  found here. If they are still in the LizzieYzy Next (Java) program folder, enter that folder and
  preview again to import them.`); with the program folder entered, the preview and the import
  also look in that portable program's older credential folders, after the system credential
  folder as before, and the note goes once no remembered token or password is missing. The
  row shows as before
  when an engine's files were not found or a program folder was already entered, and other
  systems do not show it for this reason. On macOS and Linux Java keeps the token and password in the system
  keychain, which is read only for a consented apply, not for the preview. Credential-bearing custom
  links/arguments follow the engine's credential consent. A failed destination settings write
  rolls back staged credentials; an unavailable credential store keeps approved secrets only
  for this session and reports that limitation. The source Java credential store is never changed.
  The **Quick links** (快速启动) switch and program list migrate too; a list whose commands carry
  credentials comes over only after ticking its own box, and importing never starts a program.
  Once this client has its own settings, every setting the import would change is
  listed and replaced only after confirming. Before that (the first-use guide), only workbench
  state already chosen here needs confirming: a remembered folder, a panel arrangement, or panel
  sizes, automatic moves, toolbar, custom layouts, independent boards and engine-match settings
  changed from their defaults. Importing writes this client's `config.json` and
  `persist.json` together (a failed write leaves both unchanged; an existing settings file that
  cannot be read is not replaced), restarts the engines with the imported choice, and shows the
  report; the language applies after a restart. Java's files are never written. On Windows and
  Linux both programs can be used side by side; on macOS this app replaces the Java app of the
  same name (with the engines and weights inside it, see
  [Installing](installing.md#macos)), while Java's settings folder and the work data in it stay
  as they were.

## Data folders

The program keeps its files per user in two folders named after the application identifier
`cn.lizzieyzy.desktop`. The configuration folder holds the settings (`config.json`,
`persist.json` and their backups) and what belongs with them: your themes (`themes/`,
`hidden-themes.json`), imported opening libraries (`opening-libraries.json`), the copies of your
stone sounds (`sounds/`), the credential store's files (`secure-credentials/`) and the SSH host
keys you trusted (`ssh-known-hosts.json`). Everything else is in the local data folder: logs
(`logs/journal-v1/`), the engines and games folder (引擎与棋谱文件夹, `resources/`, described
below), the **Save and load** (存档与读档) slots (`save/`), the
board synchronization tool's settings (`readboard_java/`), the **AI Commentary** (AI 解说)
account list (`chatgpt/`), the update releases
this program has accepted (`update-releases.json` with its lock file `update-releases.lock`, see
[Updates](updates.md#where-updates-come-from)), and, once you chose another location for the
engines and games folder, the file that records it (`engines-and-games-folder.json`), with the list
of the files being moved (`folder-move.json`) until a move to another disk is finished. The empty
files `in-use.lock` and `folder-change.lock` there let the running windows of the program know of
each other.

| System | Configuration folder | Local data folder |
| --- | --- | --- |
| Windows | `%APPDATA%\cn.lizzieyzy.desktop` | `%LOCALAPPDATA%\cn.lizzieyzy.desktop` |
| macOS | `~/Library/Application Support/cn.lizzieyzy.desktop` | the same folder |
| Linux | `~/.config/cn.lizzieyzy.desktop` | `~/.local/share/cn.lizzieyzy.desktop` |

On Windows the configuration folder (Roaming) travels with a roaming user profile, while the
gigabytes of engines, NVIDIA runtime and weights stay on the computer. Downloaded program updates
wait in the system cache folder (`updates/` under `%LOCALAPPDATA%\cn.lizzieyzy.desktop`,
`~/Library/Caches/cn.lizzieyzy.desktop` or `~/.cache/cn.lizzieyzy.desktop`), and the web view
keeps its own data where the system web view puts it by default (on Windows and Linux, the local
data folder). A failure before the window opens (for example a missing WebView2 Runtime) is also
recorded by category when possible and, on Windows, shown in a message box. On Windows, when the Roaming
folder is redirected to a network location that cannot be reached as the program starts, the
program shows `LizzieYzy Next cannot start: the configuration folder cannot be accessed
(<location>).` with `Reconnect to the network or restore the location of the AppData folder, and
start the program again.` (or says the system does not give the folder's location) and exits when
the message is closed; it never starts with temporary settings. The portable program, whose
saved passwords and trusted host keys are in that folder (below), stops the same way.

The portable zip (Windows) keeps both folders in one: `user-data` next to the program. What
decides this is the empty marker file `.lizzieyzy-next-portable` in the program's folder, which
the portable zip has and the installer does not (whether the program counts as installed or
portable for updates is decided as before, by the installer's uninstaller next to it). With the
marker, everything above, the downloaded updates (`user-data\updates`) and the web view's data
(`user-data\EBWebView`) stay inside the program's folder, and the move from version `0.1.0`
described below never runs. Only the credential store's files and the SSH host keys you trusted
stay in the system configuration folder, in `%APPDATA%\cn.lizzieyzy.desktop\secure-credentials`
and `%APPDATA%\cn.lizzieyzy.desktop\ssh-known-hosts.json`, shared with the installed program on
this computer: Windows (DPAPI) encrypts the credentials for the user account and computer that
saved them, and the host keys decide which servers may receive those saved passwords, so a server
key one program refuses is refused by the other too. After the folder moves to another computer
the passwords and keys kept there are entered again and remote hosts are trusted anew. A
`user-data\ssh-known-hosts.json` from an earlier version is merged into the shared file at the
next start and then removed; for a host that both files trust with different keys, the shared
file's key is kept and the old file is left in place. An engine command is saved in `config.json` as
it is, so a password written into it is in `user-data`, travels with the folder and comes along
with the first-start copy. Only an iKataGo password that the credential store has taken stays on
this computer (the command names it as `{saved-password}`, see [iKataGo](engines.md#ikatago)); a
plain-text one is moved there at start or when the settings are saved, but stays in `config.json`
after the first-start copy (which does not change commands), for a command the move does not
apply to, when the store does not take it or the settings cannot be written back at start, and in
an **Engine game** side whose command no longer matches an engine entry. Check `config.json`
before sharing the folder. Since the settings keep paths inside
`resources/` relative to it (see below), engines start unchanged after the folder moves to another
drive or computer; the copies of chosen pictures (`themes\.images`) and stone sounds (`sounds\`)
are found in the folder's new place as well. Updating the portable zip replaces only the files the
new zip contains, the marker among them; nothing in `user-data` is touched.

At its first start, when there is no `user-data` folder yet and the installed program (the same
identifier) has a `config.json`, the portable program asks whether to copy the installed
program's data, with the space it needs. Before the question's window opens, the program makes a
hidden `.copying-existing-data` folder in `user-data`; while it is there without an answer the
question is still open (the question window's own web view data already sits in `user-data`), and
a `user-data` folder without it is the portable program's own and is never asked about. **Copy
data** (复制数据) copies the contents of the installed program's configuration folder and local
data folder into `user-data`, except the credential store and the SSH host keys (the portable
program uses the same ones on this computer, so nothing is entered again), the downloaded
updates, the `0.1.0` move's record and the installed program's web view data (web page
sign-ins are not copied and are entered again in the portable program); on Windows and macOS
these are left out whatever the letter case of their names. For an entry in
both folders (a version `0.1.0` folder that has not been moved), the one in the folder it belongs
to is copied. A link (a symbolic link or, on Windows, a directory junction, at any depth) is
neither copied nor made again in `user-data`, and what it points to is not read. The installed
program's files are only read; a folder of it that exists but cannot
be read stops the copy with its name, before anything is copied. On Windows, when the installed
program's move from version `0.1.0` (below) has started but not finished, nothing is copied:
the question stays and says `The installed LizzieYzy Next has not finished its 0.1.0 data
migration, so its data cannot be copied yet. Start the installed LizzieYzy Next once, then open
the portable version again.` An installed program that never ran a later version (its data still
in the `0.1.0` layout) is copied as usual. When whether the installed program has settings cannot
be checked (the folder denies access, for example), the question comes all the same and **Copy
data** stops with the reason; only a missing `config.json` means there is nothing to ask about.
The copy is put together inside
`.copying-existing-data`, where the paths the copied settings keep inside the installed program's
`resources/` are written in the `{resources}` form (so they name the copies in
`user-data\resources`), and it is moved into place only when it is complete, the settings last;
the names being moved are written down first. **Cancel** (取消), a failure or an interrupted move
leaves nothing copied in place: what was moved is removed at once, or at the next start before
the question when it cannot be removed then, and the next start asks again. Closing the question,
or pressing Esc at it, quits without an answer. **Start empty** (从空白开始) starts with nothing
copied. Either answer is recorded in `user-data\first-start.json`, and the question never comes
again. When the copy left something behind (a link, or an entry the installed program's `0.1.0`
move kept in the Roaming folder that the copy did not take from there), the main window shows
`Some items were not copied` once after it opens, listing each with the reason; those entries
stay where they were, unchanged. Diagnostics omit the names. When everything came over, there
is no such notice.

Moving over from version `0.1.0` (Windows): version `0.1.0` kept everything in
`%APPDATA%\cn.lizzieyzy.desktop`. At the first start of a later version, before it writes a log,
reads the settings or starts an engine, the program moves every entry of that folder except the
configuration files above to `%LOCALAPPDATA%\cn.lizzieyzy.desktop`, and then writes the paths
the settings keep into the old `resources/` in the `{resources}` form described below, so the
engines start from the new place without any change. On the same drive each entry is renamed.
When the Roaming folder is on another drive or a network share, every file is copied next to its
new place under a temporary name, checked against the original by size and SHA-256, and only then
given its name; the originals of an entry are deleted only after the contents of all its files
are written to the disk (flushed) and the copies are in place. Where the file system supports it
(NTFS on Windows), the copies' folder names are made durable on the disk as well. This makes such a
move a little slower; a read-only file stays read-only. A
file that already exists in the local data folder with different content is not replaced: the old
file stays in the Roaming folder. If that file is in `resources/`, the
settings keep pointing at the old file in the Roaming folder. Saved games (`save/`) move only
together: when the local data folder already has saved games, all of version `0.1.0`'s saved games
stay in the Roaming folder. Links in the old folder (symbolic links and directory junctions, at
any depth) move as themselves on the same drive. Across drives a link is neither copied nor
followed: it stays in the Roaming folder, and settings paths
that lead through it keep pointing at the Roaming folder; a `save/` folder holding a link stays
there as a whole, and when `resources/` itself is a link it stays, with every engine, weight and
config path still naming it. Entry names are compared as Windows compares them, so a `Themes`
folder is the configuration folder's `themes` and stays. Across drives, a folder of the old
folder that holds names the local data folder cannot keep apart (for example two names that
differ only in case, which a Roaming folder with case sensitivity turned on can hold) stays in
the Roaming folder as a whole; when
that folder is `resources/`, the engine, weight and config paths keep pointing at it there. What
a cut-off write of the settings leaves directly in the old folder (a `.lizzie-sgf-<n>-<n>.tmp`
file) stays where it is, neither
moved nor deleted. Each step is recorded in `migration-0.1.0.jsonl` in the local data
folder, so a move that is cut off (the computer turned off, the program ended) continues at the
next start, and a half-copied file is copied again. A settings file that cannot be read as
settings is left as it is by the move and then backed up as described below. When the Roaming
folder cannot be read,
nothing is moved: after the program starts it says
`Data of version 0.1.0 not fully moved`, before the first-use guide of a new installation, which
opens once that notice is closed; the next start tries again. Once the move has
finished it never runs again. Known limitation: going back to version `0.1.0` afterwards is not
supported; it looks in the Roaming folder and finds neither the moved engines nor the logs and
saves.

The engines and games folder is `resources/` in the local data folder unless you
[choose another location](#location-of-the-engines-and-games-folder). It holds everything large
or growing, so it is the one folder to back up or look in: engine packages and weights, models
and caches, what **Contribute** (跑谱贡献) downloads, and the automatically saved games. The
file `.lizzieyzy-next-data` in it marks it as this program's; leave it there.

Automatically saved games are in its `games/` folder, in the same place for every user. **File** (文件) >
**Open auto-saved games** (打开自动保存的棋谱) opens it, making it first when nothing has been
saved yet:

| Folder in `games/` | What is saved there |
| --- | --- |
| `MyGames/` | Games against an engine |
| `EngineGames/` | Engine games, with their summaries and winrate graphs |
| `AnalyzedGames/` | Automatic analysis of a record that has no file of its own |
| `ContributeGames/` | Games watched in **Contribute** |

Earlier versions kept these four folders, and `strength-models/`,
`strength-humansl40-policy-cache/` and `contribution/`, directly in the local data folder. The
first start of this version moves them into the engines and games folder, after the move from
version `0.1.0` above has finished and before anything reads the settings; a portable program does
the same in its `user-data`. On one drive they are renamed; across drives (when `resources/` is a
link to another drive) every file is copied, checked and written to the disk before its original
is removed. Of two files with the same name and content one is kept. Of two different game records
with the same name both are kept, the moved one as `<name> (2).sgf`; any other file that differs
stays where it was. Links are not followed: across drives they stay, and so does a link that
names its target relative to its own folder. Recent files and the folders the open and save
dialogs start in follow the games. Each step is recorded in `arrangement.jsonl` in the local data
folder, so a move that is cut off continues at the next start. When something stays behind,
`Some items were not moved to the engines and games folder` lists each item and the reason after
the program starts: at every start for what could not be moved, once for the rest. Known
limitation: going back to version `0.1.0` is not supported. It does not find the strength models
and **Contribute** files that were moved, and saves new games to the old folders; there is no
move back.

Downloaded and imported engine resources are in the same folder (`engines/<package>/` with a receipt,
`weights/`, `configs/gtp.cfg` and `configs/analysis.cfg` (created once from the package's example
files and never overwritten), `quick-analysis-models/` for the lightweight model, `runtime/nvidia/`
on Windows, `downloads/` for package archives; an
interrupted download stays next to its target as `<name>.part` and resumes from there); **Open
engines and games folder** (打开引擎与棋谱文件夹) in **Engine settings** (引擎设置) opens it.
Strength models imported for **Strength estimate** are in
`strength-models/` and HumanSL 40 policy caches in `strength-humansl40-policy-cache/`. On a drive without hard links (exFAT or FAT), the files put into `resources/` are
copied into place rather than linked, never over an existing file (see
[Engines](engines.md)).
`config.json` keeps a path inside `resources/` relative to it, written as `{resources}` followed
by the rest of the path (`{resources}/weights/…`; `{resources}\weights\…` on Windows), so engines
made from downloaded or imported resources (for example with **New from downloaded files**
(从已下载资源新建)) still start, unchanged, after the whole folder moves. This covers each
engine's command and the program, `-model` and `-config` files it names (also written
`-model=…` and `-config=…`, quoted or not, and paths in `-override-config` values), the record
that marks an engine as set up from a package, the commands and files kept with an engine's
benchmark and tuning results, the deep analysis command, the **Contribute** engine,
config and command, the two engines of an engine match, the quick-launch programs, the
lightweight model, the HumanSL model, the recent files, and the folders the open and save dialogs
start in (kept in `persist.json`). Paths elsewhere stay absolute, and commands that run on
another host (remote and cloud engines, a command that starts `ssh` or `plink`) are kept as
written. When the settings are read, `{resources}` at the start of a path, including one written
by hand, becomes the current engines and games folder when `/` follows it (on Windows also `\`); the
program, the engine settings and copied commands always show and use that real path. A
`config.json` with absolute paths, as version `0.1.0` wrote it, is read as it is; its paths
inside `resources/` become relative the next time the settings are saved. Known limitation: an
earlier version of this client reading a `config.json` with `{resources}` paths cannot start
those engines (it takes `{resources}` literally); editing those paths back to absolute ones, or
choosing the files again, makes them start there. **AI Commentary** keeps its ChatGPT
account list (no tokens) in `chatgpt/accounts.json` in the local data folder; on Windows the keys it
remembers are DPAPI-encrypted under `secure-credentials/` in the configuration folder, while
macOS and Linux use the Keychain and Secret Service. LizzieYzy Next (Java) keeps its own
`config.txt` and `persist` elsewhere (for example `~/.lizzieyzy-next/`); this client never writes
there. The first start is detected by the missing `config.json`; the guide's progress is kept in
it (a `config.json` without it counts as finished). A `config.json` that is there but cannot be used is not a first start. Content that
is not settings is kept beside it as `config.json.unreadable-backup` (then `.1`, `.2`, …; an
earlier backup is never replaced), as Java does with `config.txt`, and the file is rebuilt from
the defaults. Known limitation: an earlier version of this client reads a `config.json` saved by
a later one in this way when the later one stores a setting in a form it does not know (an engine
entry's **New-game komi** (新局贴目) is one); after going back to the later version, renaming that
backup to `config.json` restores the settings. Some values of the wrong kind fall back on their own instead, keeping the rest of
the file and making no backup: `engine.ruleSet` (then no rule set is chosen), `engine.categoryOrder`
(the order of the engine list's groups: names it does not know or repeats are skipped and missing
groups follow at the end; when it is absent or no list the order is Go, Gomoku, Caro; an earlier
version ignores it, shows that order, and drops the setting when it saves), **OGS game
records** (OGS棋谱)'s **After opening a game, this window** (打开棋谱后此窗口) (then **Fox kifu**
(野狐棋谱)'s choice applies) and the entries of its **Recent searches** (近期搜索) that are not text.
A file that cannot be read (a link whose file is away included), or whose content
cannot be kept as that backup, is left untouched: that run uses the defaults and refuses each
settings change with the reason; what it notes on the side in `config.json`, such as recent
files, lasts for that run only, and what is kept only in `persist.json`, such as the window
placement, is still saved. At the next start a file that was only out of reach is read as
usual, and a damaged one is kept as that backup once that is possible. Java differs here: a
`config.txt` for which `File.canRead()` is false it tries to replace with its defaults, and a
damaged one it tries to rebuild even when the backup could not be made; when that write fails,
Java does not start. The daily log records settings errors by category. On Linux and macOS the settings
files the program creates (`config.json`, `persist.json`, `ssh-known-hosts.json`) and that
backup are readable and writable by their owner only, as Java's `config.txt` is: a saved custom
link or command can carry a credential. A file that is already there keeps its permission bits
when it is saved again (Java makes it owner-only on every save).
Stone sound and byoyomi sound files chosen in **Config** (综合设置) are copied, when the settings
are applied, into `sounds/` in the configuration folder under a name made from their content (the
SHA-256 in hex plus `.wav` or `.mp3`), and `config.json` names the copies with the names of the
chosen files. Files named that way are the program's copies: one no stone sound or byoyomi sound
slot (across both byoyomi modes) names any more is removed. Other files put in `sounds/` are copied
like any chosen file and never removed. Choosing the original file again writes a missing or damaged
copy anew, and every sound using that copy plays it again without a restart. The stone sound volume
and files, and the byoyomi sound switch, volume, mode and files, are this client's own: importing
LizzieYzy Next (Java) settings and **Help** > **Clear all personal data** (清除所有个人数据) leave
them as they are.
**Board synchronization tool(Simplified)** (棋盘同步工具(简易版)) runs in `readboard_java/` of the
local data folder: the tool keeps its own settings there (`readboard_boofcv_config.txt`, written when
its window closes), and its help documents are copied there from the program's copy when they are
missing or differ.
**Contribute** runs KataGo in `contribution/` of the engines and games folder (its downloaded
models and finished-game SGFs stay there) and **Save all games** (保存所有棋谱) writes to
`games/ContributeGames/<yyyy-MM-dd-HH>/` there. The training password is kept in the system
credential storage like the keys above
(for the current run only where none is available) and never in `config.json`; a `password=` value
typed into the custom command is kept there too and saved as `password=******`, which the next start
fills back in.

## Location of the engines and games folder

**Engine settings** (引擎设置) > **Location** (存放位置) shows where the
[engines and games folder](#data-folders) is, the space it takes and the free space of its disk.
**Open engines and games folder** (打开引擎与棋谱文件夹) opens it, and **Open games folder**
(打开棋谱文件夹) opens the `games/` folder in it. Only this folder can be somewhere else: the
settings and logs of an installed program always stay in the system's folders.

**An engines and games folder you already have.** **Use existing folder** (选用已有文件夹) takes
a folder this program has used before, for example the one of an earlier installation or one on
another disk. Choose the folder itself or the folder that contains it; the program recognizes it by
the file `.lizzieyzy-next-data` in it. Before anything changes, the question shows the full path and
lists the engine entries, and the deep analysis, **Contribute** (跑谱贡献) and HumanSL settings,
whose files are not in that folder. The entries are kept as they are. After you confirm:

- the program uses that folder's engines, weights and configurations. Nothing of the two folders
  is merged;
- your automatically saved games are copied to it. A game that is already there is not copied
  again; two different games with the same name are both kept, the copied one as
  `<name> (2).sgf`. Recent files and the open record follow to the copies, and the record's unsaved
  changes stay unsaved. Links among the games are not copied: the program lists them, and you move
  or delete them first;
- the folder used so far stays as it is. **Location** lists it under **Earlier folders**
  (以前的文件夹) with its size, and the program no longer reads or writes it.

**Moving the folder.** **Move to another location** (移到其他位置) takes the whole folder, with
the files you put in it yourself, to a folder named `lizzieyzy-next-data` in the place you choose;
**Move back to default location** (移回默认位置) brings it back. If a folder with that name is
already there, the program offers to use it when it is an engines and games folder, uses it when it
is empty, and asks for another place otherwise. The question shows the full path, the space needed
and the free space. Engines and weights you keep in folders of your own are not moved.

- On the same disk the folder is renamed. To another disk everything is copied, each copy is
  compared with its original, and only then the program uses the new folder and removes the old one.
- Engine configuration files that name a place in the folder by its full path are listed. The
  program does not rewrite them; check them after the move.
- The move does not begin when the other disk has too little space, or when there are links in the
  folder (they are listed). When the folder itself is a link, first choose the folder it points to
  with **Use existing folder** (选用已有文件夹); nothing is copied for that, and the link stays.
- Engines copied from LizzieYzy Next (Java) can share one configuration file. Disks formatted as
  exFAT or FAT32 do not support that, so a folder with such engines cannot move there. Without them
  it can.
- Verified weights, benchmark and optimization results stay valid. One exception on macOS: the
  optimization result of an engine whose command has more than one `-config` has to be made again.

**Cancel** (取消) works until the new folder is in use; what was copied is removed, and the old
folder stays in use. Closing the program during the copy asks first and then does the same. If the
program is ended or crashes during a move, the next start puts it in order. To another disk: before
the new folder was in use, the old one is used and the partial copy is removed; afterwards the new
one is used and the rest of the old one is removed. On the same disk there is no copy: once the
folder has been renamed, it is used in the new place.

Only what the move copied is removed, and only while it is unchanged. A game you saved into the new
location during the copy stays there after **Cancel**, a failure or an interruption, and so does
what changed in the old folder or came into it later. The program lists these files separately
from copies or originals it could not remove. If the disk you moved to has been replaced by another
one when the program starts again, for example under the same drive letter, the rest of the old
folder is kept; connect the right disk and restart, and the program finishes the move.

While a move is unfinished, or when one begins during the copy, the portable program does not copy
the installed program's data and says why. Try again once the move is done.

While the folder is still empty (no engines, weights, models, downloads or games yet),
**Change location** (更换位置) creates a new one in the place you choose instead.

The program does not restart for any of these changes: the local engines stop, and afterwards go on
as they were; remote engines are not interrupted, and you can go on viewing, editing and saving
records. What needs the folder is off meanwhile and says why. **Cancel**, or a failure, leaves
everything as it was and removes what was copied so far. The change does not begin while a game, an
analysis of several moves or games, a benchmark, **Contribute**, a download, an import or another
task runs (the message names them), or while another window of the program is open. A program
started during the change says so and closes.

These places cannot be used: inside the current folder or around it, inside a program folder
(a portable one included) or a system data folder, a place that cannot be written to, and a path
with a comma, a double quote or a control character, which engine commands cannot carry. When the
local data folder does not support file locks (some network drives), the location cannot be
changed.

**Removable disks and network shares** can be used; the program warns about them where the system
tells what kind of disk it is. When the folder cannot be found, read or recognized as the program
starts, the program opens without local engines, says why and creates nothing there:

- **Retry** (重试) looks again. Once the disk is connected, the engines start as usual, without a
  restart; a remote engine you switched to meanwhile stays in use;
- **Choose another location** (选择其他位置) uses another engines and games folder or creates an
  empty one;
- **Use default location** (改用默认位置) goes back to `resources/` in the local data folder.

**Location** offers the same after the notice is closed. Until then, local engines, downloads,
imports and **Contribute** are off and say why, and games cannot be saved automatically; remote
engines and your own records work as usual. The program never switches to another location by
itself. Going back to version `0.1.0` is not supported here either: it only knows `resources/` in
its own data folder.

**In the first-use guide.** The **Import settings** (导入设置) and **Engine** (引擎) pages offer
**Change location** and **Use existing folder** while the folder is empty, with the same checks
and warnings. Engine packages, weights and the files copied from LizzieYzy Next (Java) then go
there. Once the folder has content, and on the page with the import's report, the guide only shows
it and links to **Location**.

**Portable program.** Its folder is always `user-data\resources`, and **Location** only shows it. To
put it elsewhere, close the program and move the whole program folder.
