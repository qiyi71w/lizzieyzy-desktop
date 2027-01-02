# Engines

Local, remote and cloud engines, engine options, the GTP console, engine resources and
**Contribute** (跑谱贡献).

## Engine list and engine options

To [import selected engines from LizzieYzy Next (Java)](settings-and-data.md#importing-lizzieyzy-next-java-settings),
choose **Engines only** (仅导入引擎). You can add separate entries or replace idle ones.
Both have preload off. Importing does not switch engines or change your startup choice.
Expand a checked SSH or iKataGo entry to copy its password. The default keeps any password
already saved here. Check the report for accounts that still need a password. An iKataGo
command uses `{saved-password}` even when you leave its password in Java.
If you approve a shared password change, existing commands for that account also use
`{saved-password}`. Linked engine match settings follow the change. Remote commands
whose password depends on shell expansion or escaping are skipped. A session password
is not copied to the system store. After a restart, the saved password applies again;
if there is none, enter the password again. You can stop before the settings are saved,
even after file copying finishes or when importing connection details without files.

In the preview you can repair shared paths together or choose a file for one entry only.
If you confirm an import with missing files, edit that entry’s launch command before starting it.

- When [importing Java settings](settings-and-data.md#importing-lizzieyzy-next-java-settings),
  **Copy the engine files into LizzieYzy Next** (把引擎文件复制到 LizzieYzy Next) is on by default,
  for **Engines only** and **Full import** (完整导入) alike. The space estimate counts shared files
  once. Select an engine name in the preview or report to check file locations and shared
  references. Editing a shared config affects every entry using it. Separate source configs
  remain independent, even with identical contents. On a later import, check which entries
  use each version. Share your edited local copy to keep those entries in sync, or copy
  the Java version separately. Restoring a deleted copy also brings it back for every
  entry that still points to it. Changes to a program or its dependencies
  get a separate copy rather than replacing an older version. Copied KataGo programs remain
  external engines. Keep any files the report shows as still used in their original locations.

- Engines: the engine list (the **Engine list** (引擎列表) page of the **Engine settings** (引擎设置)
  window, opened by `Alt+X`, the engine menu's **Engine settings** and function search,
  also while a setup task such as a download runs; the window's navigation stays held meanwhile)
  adds, duplicates, edits, orders and removes engine entries with Java's fields (name, command
  with Java quoting, initial commands, board size, komi, default engine, preload, SSH connection).
  Under the page title is **Load at startup** (程序启动时自动加载) (**Default engine** (默认引擎),
  **Last engine** (上次的引擎), **Don't load** (不加载), **Manual** (手动)); below it the engines are
  listed on the left under **Add** (新增) ▾, **Duplicate** (复制) and **Delete** (删除), and the
  selected engine's fields are on the right, each side scrolling on its own (a window 600 px wide
  or narrower stacks them, the list about four entries high). **Add** ▾ opens a menu: **New from
  downloaded files** (从已下载资源新建) (the default item) adds, right below the selected entry (in the
  Go group when the selected entry is in another), a
  KataGo entry built from an installed engine package, a downloaded weight and the shared GTP
  config, with the command **Confirm engine setup** (确认引擎配置) writes for them and the name
  `KataGo (<model>)`; it is not saved until **Save changes** (保存修改). **Blank engine** (空白引擎)
  adds an empty entry at the top of the Go group and saves it at once.
  **Import engines from Java** (从 Java 版导入引擎) opens the engines-only import. If you have
  unsaved edits, save them, discard them or cancel to keep editing. This also applies when you
  open the import from the **Help** (帮助) menu.
  **New from downloaded files** is unavailable while a package, a weight or the config is missing;
  its tooltip names what is missing and the page to get it.
  The entries are grouped by engine category under the titles **Go** (围棋), **Gomoku** (五子棋)
  and **Caro**, at first in that order (a group without entries is not shown). Each entry shows its
  name (cut short with the whole name in the tooltip) with the tags
  **Default** (默认), **Preload** (预加载), **Remote** (远程) (an SSH or **Remote Compute** (远程算力)
  engine, or a command that starts `ssh` or `plink` by any path: the engines whose threads the host
  manages) and **Not identified** (未识别) (an entry whose game type is not known yet; it stands among
  the Go entries), and a
  summary: for a KataGo engine on this computer the engine package that holds its program (or the
  program's folder and name) and its weights' short name (network and training steps), for other
  engines the command line. To reorder, drag an entry by its grip (a line shows where it lands) or
  press `Alt+↑` / `Alt+↓` (`Option` on macOS) on the selected entry; an entry moves only within its
  own group. While more than one group is shown, each group's title has a grip too: drag it, or
  press `Alt+↑` / `Alt+↓` with the grip focused, to move the whole group. The order of the groups is
  saved at once and kept when entries change their game type. The engine numbers in the menus and
  `Ctrl+1`…`Ctrl+0` count the engines as the list shows them, so they follow it. `↑` / `↓`, `Home` / `End`
  choose an entry. The selected engine's fields come under its name and tags in the groups
  **Program and command** (程序与命令行) (**Name** (名称), the **Program** (程序), **Weights** (权重)
  and **Config** (配置) rows, **Game type** (棋类), **Command** (命令行) with **Generate** (自动生成) and **Strength
  settings** (棋力设置), **Initial commands** (初始命令), the thread setting), **Board** (棋盘) (**Board
  size** (棋盘大小) on one line, **New-game komi** (新局贴目)), **Loading** (加载) (**Preload**, **Default
  engine**) and **Remote**. **Game type** says how the entry's engine category
  is decided, with a line under it: **Auto-detect** (自动识别) (new entries) takes what the engine
  reports each time it starts and shows what it was identified as, or that it is not identified yet;
  **Go**, **Gomoku** and **Caro** set it by hand, and the engine's report never replaces that. Going
  back to **Auto-detect** from a choice by hand leaves the entry to be identified at its next start.
  When the category changes, by hand or by a report, a board size that is the old category's default
  becomes the new one's (19×19 for Go, 15×15 for Gomoku and Caro); any other size stays. By hand the
  **Board size** fields show it before you save. Saving a changed category moves the entry into that
  group.
  **Generate** asks which engine it is, then for its files: **KataGo** and **KataGomo
  (Gomoku/Caro)** (KataGomo（五子棋/Caro）) for the program, the weights (`.bin.gz`, `.txt.gz` or
  `.onnx`) and the config, with the same command for both. **KataGomo (Gomoku/Caro)** also puts an
  entry set to **Go** by hand back on **Auto-detect**. The weights chooser of **Other file** (其他文件)
  below takes the same formats. Whether an engine reads `.onnx` depends on its build: KataGo's ONNX
  Runtime and TensorRT builds do from 1.18.0; its other builds fail to start with one.
  Package setup, weight replacement and acceleration use the selected program's build, not
  the default engine. Among the available packages, TensorRT, DirectML and OpenVINO accept
  ONNX weights. A local model already assigned to Gomoku or Caro is excluded from Go setup
  even when the same file is reached under a different name.
  **Default engine** selects one entry for all game types. Saving a new choice clears the
  old one. If the choice is removed, the first entry with a command or a remote provider
  takes its place. Changing the order of the groups does not change this choice.
  **New-game komi** is the komi a new empty game on this engine starts
  with: **Follow rules** (跟随规则) shows, not editable, the komi of the classic rules chosen in the
  [rules panel](analysis.md#rules-panel) (7.5 when none is chosen) and names them under the row;
  **Fixed** (固定值) keeps the entry's own komi whatever rules are chosen, starting from the value
  shown. New entries follow the rules. Settings saved by earlier versions and engines imported from
  LizzieYzy Next (Java) keep one number per entry: 7.5, the old default, becomes **Follow rules**, any
  other number a fixed komi. **Duplicate** puts an identical entry right below the selected one,
  named **`<name>` copy** (`<name>` 副本), in the interface language, with the name ready to edit; it
  does not take the default mark. **Duplicate** or **Delete** on an entry from **New from downloaded
  files** that is not saved yet first asks to save it: saving it copies or deletes that
  entry, not saving drops it and ends there. For a KataGo engine that runs
  on this computer and whose command names its weights (`-model`, also written `--model`,
  `-weights`, `--weights`) exactly once, read with Java's quoting, three lists above the command
  show its program, weights and config (`-config`, `--config`; this row only when the command
  names one exactly once, and an option followed directly by another option names none and still
  counts); none show for remote, **Remote Compute** and non-KataGo engines. **Program** lists the
  installed engine packages, **Weights** the downloaded weights (a catalog weight with what it
  is), **Config** the shared GTP config; a file the command names that is none of these gets a
  group of its own (**External KataGo** (外部 KataGo), **Elsewhere** (其他位置)). Choosing an item
  replaces only that value in the command (quoted when the path needs
  it; spelling, form and every other part of the command stay as written: in the `-option=value`
  form only what follows the `=` changes, unless that `=` is inside quotes, when the whole token
  is written again), and editing the command reads the rows again. The last item, **Other file**
  (其他文件), opens
  a file chooser: for the weights and config in the current file's folder when the command names
  it by an absolute path whose folder exists (otherwise in the chooser's default starting folder),
  for the program the usual program chooser. A path holding both `'` and `"` cannot be written in
  a command and is refused; the change is part of the draft below. The other catalog operations,
  moves and the start-up choice are saved at once (a move,
  like any catalog operation, first asks about an unsaved draft; the default mark stays with its
  engine); the selected engine's fields are a
  draft: the window's footer says it has unsaved changes and offers **Discard changes** (放弃修改)
  and **Save changes**. Choosing another engine or a catalog operation (**Delete** included, before
  its confirmation) asks to save or drop the draft first, as Java does; closing the window asks to
  save, drop or keep it open (Java closed without asking); the window's other pages leave the
  draft as it is. When the selected engine is saved elsewhere meanwhile (**Use this weight**
  (使用此权重) or **Use this setup** (使用此配置) on another page, for example), the fields the draft
  did not change take the new values (the **Weights** and **Config** rows with them); a field
  changed in both places keeps the draft's value, is marked **Changed elsewhere** (已在别处修改),
  and the footer names it: **Save changes** keeps the values here, **Discard changes** takes the
  other ones. Unlike Java, which paused analysis
  while its modal dialog was open, the window is non-modal and analysis goes on; saving restarts,
  in its seat, a running
  engine whose command, initial commands, board size or connection changed, and leaves the others
  running. `Ctrl+1`…`Ctrl+0` switch the foreground engine; with fast engine change
  the previous engine keeps running for a quick switch back. Analysis menu items close or
  restart engines. As in Java, an engine's board size applies to a new empty game, and its
  new-game komi becomes the game komi unless the komi was set by hand (an engine that fails to start
  changes nothing); a cleared board takes the foreground engine's new-game komi. On a Gomoku record,
  or for a Gomoku / Caro engine, starting or switching engines or clearing the board does not write
  the entry's new-game komi into the Go session komi (see [Gomoku komi](records.md#gomoku-komi)).
  Changing an engine's new-game komi changes neither the current game nor the running engine. While an engine starts the status area shows `Engine is loading...`. When the engine
  fails before it is ready (it cannot be started, ends while starting, or a remote or Zhizi
  connection fails first), the status area shows `Engine failed to load` and the dialog for a
  failed start keeps the title `Failed to start the engine`. When the foreground engine ends or
  loses its connection after it was ready, a non-modal window reports the end under the title
  `Engine stopped unexpectedly` (its text still opens with Java's message that the engine process
  ended); the status area shows `Engine stopped unexpectedly` too unless the engine is started
  again automatically (below). An established Zhizi session that drops opens no such window
  (below). Engines report no percentage, so a
  section of the left card just above those lines (in **Double engine mode** (双引擎模式), a box
  above the main engine's strip on the left board) shows how long the start has taken, the last
  line the engine printed on stderr (KataGo's log time stamp removed, credentials masked) and
  **Show GTP console** (查看 GTP 控制台), which opens the GTP console window (also with Enter or
  Space when it has the keyboard focus). When the start will tune for the GPU it adds that a first
  run tunes and can take several minutes: KataGo OpenCL says so on stderr; a TensorRT KataGo
  (the packaged one) writes it only to its log, so the section says so when its tuning cache
  folder (`trtcache` under KataGo's `homeDataDir`) holds no cache yet — a cache made for another
  GPU or network still counts as one, and that start tunes unannounced. It goes once the engine is
  ready. After a failure it shows why: the engine's last stderr line when the process ended while
  starting, else the failure itself (an exit code, a refused start — a thread policy without a
  recommendation, or a packaged KataGo too new for this macOS, explained as in the failure dialog
  with both versions — a launch error, a remote or Zhizi connection failure, an answer the start
  could not use), in the interface's language where the program words it and with credentials
  masked. Its close box hides it; the next failure, also an immediate one with the same reason,
  shows it again. As in Java, an engine that ended and was not started again is still the current
  engine: **Restart current engine** (重启当前引擎) starts it again. During an engine game the
  list's changes are refused with a
  message; the list keeps the saved engines and the page keeps the selection and any draft.
- Choosing an engine: with **Load at startup** on **Manual**, each start that finds engines and
  none running opens **Choose engine** (选择要加载的引擎); with more than 20 engines the engine
  menu (and the secondary engine's menu in the dual-engine layout) ends in **More engine**
  (更多引擎), which opens **Choose an engine** (选择要切换的引擎) for any of them. Both list every
  engine as the engine list shows it: its number, name and tags (**Default**, **Preload**,
  **Remote**, and a board size other than 19×19 or a fixed komi, such as `13×13` or `Komi 6.5`)
  over its summary. As in Java no engine is chosen at first: click one to choose it, double-click
  it or press `Enter` to load it; `↑` / `↓`, `Home` / `End` move the choice. **No Engine**
  (不加载引擎) or `Esc` closes without loading. In a short window only the list scrolls; the
  buttons stay in view. Command lines show credentials masked, as the engine menu does. With more
  than ten engines a search field above the list filters them by name, summary or command line as
  you type and shows how many match; each keeps its number. A chosen engine that still matches
  stays chosen; otherwise the first match is chosen, also after clearing the field, and `↑` / `↓`
  and `Enter` work from the field. `No matching engines` shows when none match.
- **Automatically check that engines are alive** (自动检测引擎是否存活) (**Config** (综合设置) >
  **Advanced** (高级选项) > **Logging and analysis refresh** (日志与分析刷新), on by default, Java's
  `ui.auto-check-engine-alive`): when the foreground engine's process ends unexpectedly after it
  was ready, or a remote engine's command ends on the host or its connection is lost, the same
  engine starts again in the foreground. It is brought to the current position with the game's
  komi, rules and board size (the entry's komi and board size are not applied again), and it
  analyses again unless analysis is paused; a position the user moved to meanwhile is the one
  synced. Java's non-modal window for an engine that ended unexpectedly still reports the end, and
  the workbench stays usable; the status area shows the new start (`Engine is loading...`), not
  `Engine stopped unexpectedly`. When the restarted engine fails again before it is ready, the
  status area shows `Engine failed to load`. An established Zhizi session that drops never opens
  that window, and this setting does not apply to it. The foreground Zhizi engine is reconnected,
  at most three times in a row, also while it is lent to a background analysis such as automatic
  quick analysis: the status area shows `Engine is loading...` while it waits and reconnects,
  then `Engine failed to load` if the new connection fails before it is ready or the session is
  lost once more than it is reconnected (see the Zhizi notes below). It is not reconnected while a
  trial from the **Web Viewer** (Web 旁观), board synchronization's GMA or **Fox AI direct
  connection** (野狐 AI 直连) has it to itself, while it was left unrestored, or while a starting
  position is being set up; the engine keeps the failure, `Engine stopped unexpectedly`, and the
  status area shows it, except that while the history of a **Fox AI direct connection** game is
  being browsed the status area first shows that (`Browsing history — live play continues` or
  `Retained history only — live recovery is not admitted`, with `Return to live`). A Zhizi engine
  that plays in an engine game ends that game, like
  any participant that ends, and starts again once the game is over, back in the foreground seat
  if it held it and the seat is still free (`Engine is loading...`); when it was playing itself, its
  other session takes the seat instead and nothing starts. If that start fails before it
  is ready, no dialog opens and it is not tried again; in the foreground seat the status area shows
  `Engine failed to load`. Any other Zhizi engine that is not the foreground engine (the
  comparison engine in **Double engine mode**, or one kept for a quick switch) just ends, and the
  status area is not affected.
  Otherwise there is no restart when the setting is off, when the engine failed while starting,
  when it was closed, switched or ended by the user or at exit, when it was not the foreground
  engine, while it was lent to a background analysis (or being given back), or while it was left
  unrestored. An engine restarted this way is restarted again only after it produced an analysis
  line or a legal move, so an engine that keeps crashing is not restarted in a loop; a launch
  failure is reported like any start, and an engine that refuses the position it is brought to,
  or whose rules prompt for a record's rules it cannot apply is answered with No, is left
  unrestored (**Engine not restored** (引擎状态未恢复) in the status area, no dialog, no further
  attempt). The
  ending is noticed at once from the process or connection, not by polling. Unlike Java, a local
  engine is restarted too (Java's check missed a local process that had ended).
- KataGo search parameters (standard KataGo in the foreground; Leela Zero and Sai have the options
  below, `KataGoPda` builds their own parameters):
  - Top toolbar **PDA** (激进度) (`playoutDoublingAdvantage`) and **Breadth** (广度)
    (`analysisWideRootNoise`): ticking the box or each edit of the value sends `kata-set-param` at
    once and the analysis searches again; unticking sends 0. **PDA** follows Java: a value outside
    -3..3 only turns the field red and is still sent, and text that is not a number sends 0.
    **Breadth** follows the newer Java: while ticked,
    text that is not a number in 0..2 (an empty field too) only turns the field red; nothing is
    sent, the engine keeps the value in effect and the stored results stay, and the next valid
    value is sent as usual. A **Breadth** change lets every stored result give way to the next
    one. After an engine starts, both values are read back with
    `kata-get-param` and the toolbar shows what the engine holds (it keeps the user's own
    entries otherwise). The groups show only while the foreground engine is KataGo and no
    engine match holds the parameters: from its start until it has ended and given each engine
    its values back; then they show what the engine reports again. In a game against the AI both
    reach the playing engine, except **Breadth** in a Genmove game. When an analysis game turned
    **Breadth** off (**Disable analysisWideRootNoise in Game** (对局时不使用分析广度拓展)) and the user
    changed it during the game, the end gives back the **Breadth** field's value and ticks it again
    if **Breadth** (or its **Auto load** (自动加载)) was on before the game, else the engine keeps the
    last value sent. They are disabled while the engine is busy elsewhere (GMA, an unrestored
    engine, and for **Breadth** **Fox AI direct connection**, whose session owns the
    PDA edits; its **PDA** stays shown while it runs).
  - PDA **Black** (黑方) / **White** (白方) (`playoutDoublingAdvantagePla`, this product's; Java leaves
    it to KataGo, which gives the PDA to the side to move, so its bias changes sides with every
    move): while the toolbar's **PDA** is ticked with a nonzero value, two segments after its `...`
    choose the side the PDA favours whichever side is to move. The default is **White**: the PDA
    is mostly used in handicap games, where White gives the stones. A side saved by an earlier
    version, whose default was **Black**, reads as **White** once; a side chosen afterwards is
    kept. Choosing the
    other side sends `kata-set-param playoutDoublingAdvantagePla BLACK|WHITE` at once, without a
    restart; with a nonzero PDA the foreground engine's stored results give way (the **Double
    engine mode** secondary engine keeps its side and its results). The choice is saved with the other
    KataGo parameters and every ordinary KataGo gets it first when it starts, so it also decides
    which side KataGo's own moves favour in a game against the AI; a game never changes it. When
    a game against the AI starts while the engine's PDA is positive and the side the engine
    accepted is the human's colour, the AI plays cautiously, as if the human were the stronger,
    and a message window that leaves the board usable says so once, for example `PDA favors
    Black, the side you play, so the AI will play cautiously. To have the AI play to win, choose
    White next to PDA on the toolbar.` While the toolbar does not show these segments (the **PDA**
    group hidden, or the toolbar's PDA off after a GTP console write set the engine's) the message
    points to **Set engine parameters** (引擎参数) instead. A Genmove game says nothing when the
    engine's configuration sets `dynamicPlayoutDoublingAdvantageCapPerOppLead`: KataGo then
    chooses its own moves with its dynamic PDA, which favours the side behind whatever side is
    chosen, and only its analysis uses the toolbar's PDA and side. The program sees that setting
    in `-override-config` and in the `-config` files of an engine started on this computer (a
    later file over an earlier one); it does not see KataGo's own `default_gtp.cfg` of a command
    without `-config`, a file the config `@include`s, or an SSH engine's configuration, so such an
    engine's Genmove game still gets the message. An engine kept running (fast
    engine change, **Preload**) that takes the seat again gets the current side before it analyses
    when it holds another,
    including after a GTP console write the engine accepted: another side, or an empty value (or
    none), which returns KataGo to favouring the side to move. Choosing the lit segment, or the
    same side in the window, gives the foreground engine that side when such a console write
    left it holding the other side or none. The message checks the PDA the engine holds, including one an
    accepted console `kata-set-param` or `kata-set-params` set. The program always sends ordinary
    KataGo a side. A `KataGoPda` engine and an engine started for an engine match never get it.
    While an entry whose engine category is Gomoku or Caro is in front, the two segments are
    hidden, the parameters window described below has no side choice, and no side is sent or
    saved for it; the side saved before stays as it was (see
    [Gomoku and Caro engines](#gomoku-and-caro-engines-katagomo)).
    While the PDA is unavailable (GMA, an engine match, another holder) the segments are
    disabled. In GMA or while another holder has the engine, a side changed in the **Set KataGo
    engine parameters** (设置KataGo引擎高级参数) window is refused with the same notice, saving
    nothing; during an engine match the window locks the side with its rows (see below).
  - The engine menu's **Set engine parameters** (`Alt+D`) or the toolbar's **Params**
    (参数) opens **Set KataGo engine parameters** (without a loaded engine: Java's "no engine"
    hint). The rows start from the values the engine reports (as the toolbar shows them when they
    are the same value). **Confirm** (确定) applies only what was changed since the window opened:
    a changed row's value (0 when its switch is off) is sent and saved, a changed **Auto load** is
    saved, and an unchanged row never overwrites newer engine or saved values; **Auto load** makes
    every KataGo that starts get that value before the read-back (the **playoutDoublingAdvantage**
    (激进/保守程度) row is skipped for a `KataGoPda` engine); **Set In Toolbar** (在工具栏中控制)
    shows or hides the toolbar group. The **playoutDoublingAdvantage** row also holds the **Black**
    / **White** choice (shown while the row's PDA is nonzero; it follows the toolbar's choice until
    changed here and is applied by **Confirm**) and a note that dynamic PDA
    (`dynamicPlayoutDoublingAdvantageCapPerOppLead`) only affects KataGo's own moves in games
    against it and is set in the engine's configuration file, taking effect after a restart.
    While an engine match holds the parameters both rows are locked, with the line
    **During an engine game, change this in Game parameters.** (引擎对局中请通过“对局参数”修改。)
    under them, and **Confirm** saves only **Auto load** and **Set In Toolbar**. Without
    **Auto load** a starting engine keeps its own configuration values. The eight Java keys of
    these controls are taken over by the LizzieYzy Next (Java) import. Function search shows a hidden
    group, and a hidden top toolbar, for the current run without changing the saved choices.
  - **Search threads (this run)** (搜索线程数（本次运行）) in the same window belongs to the running
    KataGo process only and is never saved. Opening the window shows the last value this process
    confirmed (**Reading** (读取中) / **Refreshing** (刷新中)) and reads
    `kata-get-param numSearchThreads`; a failed read shows **Refresh failed** (刷新失败). Ticked
    with a whole number 1–1024, **Confirm** sends `kata-set-param numSearchThreads N` (**Confirm**,
    **Cancel** (取消) and closing wait for the
    answer) and saves the other rows once the engine accepts it, as they are then (a row edited
    while waiting is saved and sent as edited); an invalid number or a refusal
    (with the engine's reason) leaves the window open. Unticking an override of a local engine asks
    whether to restore the startup source (KataGo configuration file, saved benchmark
    recommendation with its value, or explicit launch command); confirming restarts the engine,
    brings it back to the current position, reads the new process's value and saves the other
    rows, and only then analyses again (unless analysis was paused). An SSH / **Remote Compute** /
    `ssh`
    command engine cannot be restored from here and
    keeps its override ticked; its state is unknown until set. A restarted engine, or another
    engine process, starts without the override, and the window reports a stale engine if the engine changed while
    it was open. Requests are refused while the engine is occupied (games, matches, GMA, a lease,
    an unrestored engine, a restart in progress; **AI Coach** (AI 陪练) searches with its own engine
    and does not count) and fail after 8 s without an answer.
- Leela Zero / Sai options: with Leela Zero or Sai in the foreground, the engine menu's **Set
  engine parameters** (`Alt+D`) or the toolbar's **Params** opens **Set Leela/Sai engine
  parameters** (设置Leela(Sai)引擎高级参数) with Java's four rows (**Max RAM limit**
  (最大允许使用的内存), **Max visits limit** (最大计算量), **GTP lagbuffer** (GTP延迟时间), **Resign
  winrate** (认输胜率); the labels give Java's ranges, which are not checked). **Confirm** saves
  the rows and sends `lz-setoption name <option> value <value>` for each row whose switch is on,
  then the analysis searches again; an empty value sends nothing. A row with its switch and
  **Auto load** on is sent to every Leela Zero / Sai that starts. In an analysis-mode
  engine match, **Max visits limit**'s **Auto load** sends
  `lz-setoption name Visits value 1000000000` to the Leela Zero / Sai participants before the
  game; when the game ends, a participant that keeps running gets back the visits limit it was
  last given (**Auto load** at its start or **Confirm** here), confirmed before it is handed back
  (Java left the
  1000000000 in place). The rows are global, as in Java, and the twelve Java keys are taken over
  by the LizzieYzy Next (Java) import. Other engines never get `lz-setoption`: for an engine that is neither
  KataGo nor Leela Zero / Sai (Sayuri, Pachi, Leela 0.11, unknown engines) the entry shows Java's
  "not Leela or Sai" notice instead of the window, where Java would open it.
- **PDA**'s `...` button: with an ordinary KataGo it opens **Set KataGo engine parameters** located
  at the **playoutDoublingAdvantage** row (scrolled to, outlined and focused, as function search
  locates a setting); function search's **Open PDA options** (打开 PDA 选项) presses the same
  button. With a `KataGoPda` engine in front it opens the dedicated **KataGoPda PDA settings**
  (KataGoPda 激进度设置) dialog. The button is hidden while an engine match holds the parameters.
  Choose **Disable** (不启用PDA), **Dynamic** (动态PDA) with a nonzero coefficient, or **Static**
  (固定PDA) with a value (one of the three, as a segmented control).
  **Apply** (确定) saves the choice; **Cancel** leaves it unchanged. An empty value is saved
  without sending a command. Only an engine whose GTP name begins with `KataGoPda` receives `pda`,
  `dympdacap`, `getpda` or `getdympdacap`.
  **Auto load these PDA settings (every PDA engine)** (自动加载此PDA设置(每个PDA引擎)) applies the saved
  choice after startup read-back and again on the first white move
  of a handicap game. These are the Java implementation's triggers, not every new game. Like
  Java's saved command, the automatic apply of **Dynamic** sends only `dympdacap <coefficient>`,
  so the engine keeps (and the toolbar shows) its own PDA; only **Apply** also sends `pda 0`.
  The six Java PDA-dialog settings import as a mode, numeric values and an automatic-apply
  choice; an invalid `auto-pda` command is reported as an invalid value, never stored as a raw
  command. Explicit mode/value keys take precedence; a parsed command supplies missing fields.
- With a `KataGoCustom` or `KataGoPda` engine, right-click an empty intersection for
  **Increase priority** (优先分析此点) (`setmaxpolicy <coordinate> 1.1`) or **Clear priority**
  (清除优先分析) (`clearpolicy`). Choosing a priority point starts analysis if it is paused.
  Reported priority candidates remain visible beyond the
  candidate-count and low-visit display limits, and a result that came while the point was chosen
  keeps it as a candidate for **Strength estimate** (棋力评估), as Java does. A move clears the
  temporary priority selection without sending `clearpolicy`; it is not saved in the record or
  preferences.
  The private protocol is covered with controlled engines; acceptance by a real KataGoPda
  binary remains unverified.

## Gomoku and Caro engines (KataGomo)

- KataGomo engines are configured like any other GTP engine (command line with `gtp`, weights,
  config; **Generate** in the engine list has a choice for them). Each engine entry has an engine
  category: Go, Gomoku or Caro. Under **Auto-detect** the entry takes the category its engine reports
  each time it starts, from the `kata-get-rules` answer the
  program already asks for at start-up: rules with `sixwinrule` are Caro (KataGomo's `Caro2024`
  build; this wins when an answer has both fields), rules with `basicrule` are Gomoku
  (`Gom2026`), any other rules are Go, and so is an engine that reports none (Leela Zero and
  similar). The category is saved with the entry; until the engine reports again it is spoken to as
  that category, so an entry whose command now starts another kind of engine changes over at its next
  start. A Zhizi entry's category goes with its chosen model instead. Choosing a category under
  **Game type** in the engine list sets it by hand; the engine's report never replaces that
  choice. Either way a board size that was the old category's default follows the category (see
  [Engine list](#engine-list-and-engine-options)). Changing an entry's category in the engine list
  restarts its running engine, which then speaks the new category's protocol.
- **Load at startup** › **Default engine** loads the global default, regardless of the open
  record. On upgrade an explicit startup choice wins, followed by a marked default (Go first
  if several were marked), then the first usable entry in saved order. Empty entries are
  skipped. **Last engine** loads the last selected foreground engine that finished starting and
  syncing, or the default if the remembered entry is missing. A failed start, a background
  preload and a temporary local fallback for an unavailable account do not replace it.
  An automatic reconnection can finish a pending selection. If the attempt ends, restarting
  the engine later keeps the previous choice. Select the engine explicitly to remember it
  once it is ready. This also works for an engine already running as a temporary fallback.
- Game type mismatch: when the open record is not empty and the running engine's category is not
  the record's game type (a Go engine on a Gomoku record, a Caro engine on a Go record, and so
  on), the analysis pauses and the record stays as it is. The card above the status panel says
  `Game type mismatch, analysis paused`, names both, and offers
  **Switch to "<engine>"** (换用「…」), the matching default or first matching entry available
  for the foreground (excluding the comparison engine), and **Engine settings**. **Resume analysis** (继续分析) in
  bottom bar is unavailable meanwhile, with the reason in its tooltip. Analyses that would borrow
  the running engine (**Reuse current foreground engine** (复用当前前台引擎), and the other cases
  that borrow it) do not use it either: automatic quick analysis waits, and **Flash analysis**
  (闪电分析) and **Whole-game deep analysis** (整盘精析) say the analysis is paused. This holds from
  the moment the mismatch starts: a rule changed while flash analysis borrows the engine (a
  Gomoku engine's record made Caro, or a Zhizi `renju` model's record made Freestyle) ends the
  flash analysis with that reason before its next position, and also when the change comes while
  the last position's result is still awaited: the run ends with that reason instead of
  completing. The analysis resumes by
  itself once the categories match again (another engine, another record, or the entry's
  category changed). In the dual-engine layout a compare engine of another category pauses only
  that engine; its strip says `Game type mismatch, paused`.
- An empty record follows the engine: choosing an engine of another category while the record
  has no moves turns it, once the engine is ready and the record is still empty, into a record
  of the engine's category: a Gomoku record with the engine's current rule (Freestyle when it
  reports none) or a Caro record, or a Go record, at the board size of the engine entry as an
  empty board always does. A notice at the bottom of the window says what the board became. At
  startup the empty record follows the same way, without the notice. An engine that is not
  identified yet is a Go engine until it is: a KataGomo engine chosen for an empty Go record
  starts with Go start-up rules, and the record follows it once it reports its category.
- The program speaks to a Go engine exactly as before. A Gomoku or Caro engine is spoken to as
  KataGomo expects:
  - Rules: it never gets KataGo rules (`kata-set-rules`), not even the start-up rules the KataGo
    rules panel applies at every start: KataGomo has no such rules and refuses the whole command,
    keeping its own settings (checked with real Gomoku and Caro builds).
    A Gomoku engine gets the open record's rule as `freestyle`, `standard` or `renju` when it
    starts and whenever the record's rule changes; these change only the basic rule. A Caro engine
    gets no rule command. While the record is a Caro record, a Gomoku engine is not given a rule.
  - `komi` carries the **Draw bias** (和棋归属) (−10 to +10, sent as a whole number such as
    `komi 8`), sent at start-up and again whenever it changes. A Gomoku record never sends a Go
    komi, whichever engine analyses it.
  - The PDA side is never sent: `kata-set-param playoutDoublingAdvantagePla` is a Go parameter
    that KataGomo answers with an error. An entry whose category is Gomoku or Caro does not get
    it when it starts or takes the seat again, and while such an engine is in front the toolbar
    shows no **Black** / **White** segments after **PDA** and the **Set KataGo engine
    parameters** window no side choice in its row, so no side can be chosen for it; the side
    saved under a Go engine is kept and neither sent nor replaced. The **PDA** value itself is
    shown and edited as before. An entry not identified yet still shows the choice and gets the
    side, as a Go engine does (see below). The hidden controls were checked with a scripted
    KataGomo stand-in for Gomoku and Caro, with a real KataGo as the Go control.
  - Analysis requests never ask for ownership (**Kata Position** (Kata形势) asks a Go engine for
    it) nor for `rootInfo` or a focus, which KataGomo refuses; any ownership it reports is
    ignored. Its `scoreLead` / `scoreMean` values are not a score: the score of its candidates
    and of the position stays empty. Win rates are the engine's own.
  - Commands typed in the **GTP console** (GTP 控制台) reach the engine as usual. KataGomo's VCN
    commands (`vcfb`, `vctw`, `novc`, …), `mm` (maximum moves) and `fpw` (first pass wins) are set
    only there: syncing the position, browsing and sending the record's rule never change them.
    A rule typed in the console (`renju` and so on) lasts until the record's rule changes or the
    engine restarts. `komi <value>` typed in the console on a Gomoku record sets the draw bias, as
    the toolbar does (rounded to a whole number and held to −10 to +10); the record's komi stays.
- An engine that has not been identified yet is a Go engine until its first `kata-get-rules`
  answer. When it starts on a Gomoku record, its start-up `komi` is already the draw bias, and
  KataGo start-up rules wait for that answer: a Go engine gets them right after it, a KataGomo
  engine never. The same holds for an entry on **Auto-detect** that was a Gomoku or Caro engine when
  it last started: if it now reports Go, it gets the KataGo start-up rules and the PDA side then.
- Automatic quick analysis, **Flash analysis** and **Batch deep analysis** (批量精析)
  ask the analysis engine about a Gomoku record with that record's rule in the form
  KataGomo's analysis engine reads (`{"basicrule":"FREESTYLE"}`, `"STANDARD"`, `"RENJU"`, or
  `{"sixwinrule":"SIXWINRULE_ALWAYS"}` for a Caro record), without `komi` and without ownership,
  whatever **Use current engine rules** (使用当前引擎规则) or specified rules say; Go records are asked as
  before. The analysis engine command is generated from the engine's GTP command as for KataGo
  (`gtp` becomes `analysis`). An analysis engine of another game type than the record does not
  analyse it, and how that is found depends on where the command comes from. A command that
  still belongs to an engine entry is judged beforehand, and no analysis process is started. A
  command that belongs to no entry (written by hand, imported, or made from an entry that has
  become another engine since) is started and asked, and when it refuses the record's rules
  that is treated as a probable mismatch. See
  [an analysis engine for another game type](analysis.md#analysis-engine-game-type).
- These protocols follow KataGomo's source (`Gom2026` and `Caro2024`) and are covered with
  scripted engines. KataGomo's official `Gomoku_20250206` Windows build (TensorRT, RTX 50
  package) was also run with the program: identification as a Gomoku engine, the three rule
  commands, the draw rate and draw bias, a game against it to its end, an engine game between two
  of its entries and **Batch analyze**. It is a KataGo 1.12.4 build: it refuses `boardsize 19` in
  its 15-line binaries, ownership and `rootInfo`, and the `playoutDoublingAdvantagePla` parameter,
  so an entry not yet identified answers a few of the Go start-up commands with an error before it
  reports its category; this does no harm. A move on a Renju forbidden point is taken as an
  ordinary move by the engine (it does not lose), so its evaluation of such a position is that of
  the stones alone.

## Remote and cloud engines

- <a id="remote-engines"></a>Remote (SSH) engines: the engine list's **Remote** group (the **Remote
  engine (SSH)** (远程引擎（SSH）) switch, then **Address** (地址) with IP and **Port** (端口), **User
  name** (用户名), **Sign in with** (登录方式) **Password** (密码) or **Key file** (密钥), and the
  **Password** field or the **Key file** with **Browse** (浏览); the table's **Remote**
  column) and **Deep analysis settings** (精析设置)'s **Remote engine** (远程引擎) (the same rows) run the
  command on the host over SSH (a port that is not a number
  means 22). An engine command runs exactly as written; the analysis command gets the same
  `analysisPVLen` and thread overrides as a local one, like Java. Paths, models and files belong
  to the host, so thread benchmarks, GTP configuration detection, **Generate** and resource
  management are not offered for such engines. The host key is trusted on first use and kept in
  `ssh-known-hosts.json` in the system configuration folder, with the saved passwords (the
  portable program uses the installed program's file, see
  [Data folders](settings-and-data.md#data-folders)); a different key is refused before anything is
  sent, and the failure dialog shows both SHA-256 fingerprints with **Trust new key and retry** (信任新密钥并重试),
  which trusts only the key shown there and starts the engine again in the seat
  it failed in (in **Double engine mode** a
  secondary engine stays the secondary one). When `ssh-known-hosts.json` exists but cannot be read
  or is not valid, every connection is refused before anything is sent, as in Java, and the file
  is left as it is (**Trust new key and retry** does not rewrite it either); the failure names the
  file so it can be repaired or restored. Moving it away makes the next connection to each host
  trust the key that host offers. The same file holds the key of the Zhizi model list's server
  (Cloud engines,
  below). When `ssh-known-hosts.json` is a symbolic link, a newly trusted key is written to the
  file it points to and the link stays; a link whose target does not exist yet counts as no
  trusted keys, as in Java, and the target is created. The connection offers the SSH library's modern
  algorithms first and, after all of them, the SHA-1 ones older servers may be limited to: the key
  exchanges `diffie-hellman-group14-sha1` and `diffie-hellman-group-exchange-sha1`, and the message
  authentication codes `hmac-sha1-etm@openssh.com` and `hmac-sha1`, as Java offers them. A current
  server still agrees on the same algorithms as before; `diffie-hellman-group1-sha1` is not offered.
  Unlike Java, CBC-mode ciphers (`aes128-cbc` and the like) are not offered, because SSH's CBC mode
  is open to known plaintext-recovery attacks; a host set up to offer only CBC ciphers cannot be
  reached. Passwords never go into `config.json`: they are kept
  by the system credential store (Windows DPAPI, macOS Keychain, Linux Secret Service), or only
  until quitting when that store is unavailable; the password field shows which and is left empty
  to keep it. A typed password replaces the saved one only when its settings are saved. Remote
  engines refresh at **Config** > **Advanced** > **SSH analysis refresh interval** (SSH 分析刷新间隔). Failures say what happened: a refused login (Java's **Remote SSH engine
  connect error: Authentication failed!** (远程引擎连接错误: 认证失败!)), a connection or
  key-exchange failure or timeout (3 s each), a missing password, the
  remote command ending on the host (its exit code or signal), or a connection lost without the
  command's end, when whether it still runs on the host is unknown (keepalive every 10 s, lost
  after three unanswered). A configured engine whose login or connection failed opens the engine
  list with that engine selected afterwards (Java opened its engine dialog). Closing or switching
  the engine sends `quit` and closes its input; a
  command still running 3 s later (also one that has stopped reading its input) is sent `KILL`
  where the server honours signals, and the channel is closed. A remote engine that ends on its
  own or loses its connection is started again over a new connection (**Automatically check that
  engines are alive**, above).
- <a id="ikatago"></a>iKataGo: **Generate**'s iKataGo choice opens an account form (**Choose
  platform** (选择平台)) for the platform, the user name and the password, then asks for the iKataGo
  client program. The command it writes ends in
  `--username "<user name>" --password "{saved-password}"`: the password itself is kept in the
  system credential store (Windows DPAPI, macOS Keychain, Linux Secret Service) under that user
  name, with its letter case, and never goes into `config.json`. A command counts as an iKataGo
  command when it is one simple command: its program's file name starts with `ikatago` (in any
  letter case), it has exactly one `--password` value, and outside quotes it separates its parts
  with spaces only (no tab or line break) and holds none of `;`, `&`, `|`, `<`, `>`, a backtick or
  `$(`. Text inside quotes does not count here, so a quoted program path with spaces or `&`, or a
  password holding such characters, is recognized and moved as usual; spaces and line breaks
  before or after the whole command do not count either. Other programs' `--password` values are left as written,
  and so is any other command: one with more than one `--password` value, one that falls back to a
  second client (`||`), runs another command after it, or separates its parts with tabs is saved
  and started as written, local or remote: its password is not moved or filled in, it is never
  refused for a missing password, and its row says nothing about a saved password.
  - The command row says where the password is: `The iKataGo password is kept in the system
    credential store`, or, where no credential store is available, `The iKataGo password is kept
    only until you quit; enter it again next time`. A new scan replaces the saved password once the
    engine list is saved; **Discard changes**, or quitting without saving, keeps the
    earlier one, and a scan with an empty password field keeps it too.
  - Starting the engine gives the client the saved password in place of `{saved-password}`. The
    engine list shows the command with the placeholder; failure messages show it with the
    password masked (`--password <redacted>`). Engine journals omit the command line.
    The client prints the password itself
    when its login fails; that text is masked as a whole, whatever characters the password holds, in
    the failure message, the GTP console, the logs, diagnostics and the performance page's
    benchmark output. A local engine gets the saved password
    only when none of its arguments after the program holds a backtick, `$(`, a tab or a line
    break, even inside quotes, or consists only of `;`, `&`, `|`, `<` and `>`: such a command (for
    example one whose user name holds a backtick) is started as written, the client gets
    `{saved-password}` itself and the login fails. Keep these characters out of the user name.
    Entries with the same user name share one password: a new scan updates it for all of them, and
    deleting an entry does not delete the password.
  - When no password is saved for the command's user name (on another computer, or after a run
    that kept it only until quitting), the engine is not started: `No iKataGo password is saved for
    <user name>, so the engine was not started. Use “Generate” to enter the password again, save,
    then start the engine.` A command with the placeholder but no `--username` is refused the same
    way with `This iKataGo command has no --username, so no saved password can be found and the
    engine was not started. Use “Generate” to make the command again, save, then start the
    engine.` Closing the message opens the engine list on that entry, whose row says the same;
    generate the command again and save. The
    performance page's benchmark and the GTP configuration reading refuse such an entry the same way.
  - A remote (SSH) iKataGo entry gets its password put into the remote command as it connects,
    quoted for a POSIX shell. On a Windows host whose SSH default shell is `cmd`, a password with
    `\` or `"` in it may reach the client changed, and the login fails.
  - A password written into an iKataGo command (by an earlier version of this client, by hand, or
    by a full LizzieYzy Next (Java) import with **Copy credentials** (复制凭据), see
    [Importing LizzieYzy Next (Java) settings](settings-and-data.md#importing-lizzieyzy-next-java-settings))
    moves into the credential store by itself: when the program starts, whenever it saves its
    settings, and as a Java import saves them. The store takes the password first; only then does
    the command become `--password "{saved-password}"`, and an **Engine game** (引擎对局) side that
    remembers exactly that command is rewritten with it, so nothing has to be entered again. A
    command without `--username` is left as it is when the program starts or saves its settings;
    a full Java import, for a local or remote (SSH) engine, does not start with such a password:
    its preview names the engine, and you add the user name in Java or leave **Copy credentials**
    off for it. Several entries with one user name keep the
    password of the last one in the list, which also replaces a password saved before.
  - For typed passwords and full imports, where no credential store is available or the
    store does not take a password, the command keeps it as written and the engine starts as
    before; the password then stays in `config.json`. When the settings cannot be written after
    the store took the password, a settings save or a Java import puts the store back as it was,
    so the engines keep their earlier password. At start the store is not put back: this run uses
    the password the store now holds, `config.json` still holds the typed one, and the next start
    tries again.
  - An **Engine game** side remembers the whole command it was played with. A side whose entry was
    edited or deleted after that game names no entry's command, so a password in it stays in the
    settings as written; choose that side's engine in **Engine game** again and save.
  - An earlier version that does not know the placeholder sends `{saved-password}` to iKataGo as
    the password and the login fails; generate the command again in that version.
- Cloud engines: **Remote Compute** is the last page of the **Engine settings** window (below).
  The bottom toolbar's **Remote Compute** button and function search open that window at this
  page,
  or show it in the open window; the window's navigation switches to it in place. While a download,
  check or benchmark runs, the navigation is held (each entry says why) but these entries still
  show **Remote Compute** and the page stays usable. Its drafts (typed fields, model and plan
  choice) and an engine switch it started stay while the window is open, whichever page shows,
  and end when the window closes; the remembered account fills the sign-in fields only where
  nothing was typed or ticked before it loaded. **Zhizi Cloud** (智子云算力) supports password/code
  sign-in,
  password reset, account balances, usage and credit details, available models, membership
  and balance orders. **Custom Compute** (自建算力) takes a `ws://` or `wss://` KataGo Analysis
  WebSocket link, including one imported from a QR image. It is not a raw GTP-over-WebSocket
  endpoint. In a
  page area narrower than about 640 px the page stacks its two columns, and a column too narrow
  at the interface font puts the labels of **Connection mode** (连接方式), **Zhizi model** (智子模型)
  and the sign-in fields above their fields, so the fields keep room for their values and the
  sign-in hints.
  - Sign-in and account refresh do not start an engine. **Enable Zhizi Cloud** (启用智子云) or
    **Enable custom compute** (启用自建算力) explicitly selects and starts the configured service;
    **Continue to WeChat Pay** (继续使用微信支付) separately authorizes an
    order. Failed or uncertain order creation is not automatically retried. Closing a payment
    window stops local polling, not an order already created by the service. Check the account
    or order before paying again. Service fees and remote resource lifetime remain with the
    provider; closing a socket is not proof that a billed resource has been released.
  - The **Zhizi model** list comes from the service over SSH, with the connection account the
    service hands out for the signed-in session: after sign-in, when the center opens with a list
    that is older than six hours or not from the service, and with the refresh button next to the
    list.
    That server's host key is checked against `ssh-known-hosts.json`, the same trusted keys as
    remote engines (above), before the account's password is sent: the first key is trusted
    without asking; a different key, or a file of trusted keys that cannot be read, refuses the
    refresh. Below the list the center then says why, with both SHA-256 fingerprints and
    **Trust new key and retry** for a changed key, which trusts only the key shown there and
    refreshes again; an unreadable file is only explained. The saved list stays, so **Enable Zhizi
    Cloud** still starts with it.
  - The **Zhizi model** list is a list rather than a drop-down: each row is a weight from the
    service's list with what it is for under it. The program knows the Gomoku weights by name:
    `renju`, `freestyle` and `standard` are for 15×15 records of that rule (`15 lines · Renju`
    and so on), `bigboard` for 16×16 to 20×20 Gomoku records of any rule except Caro
    (`16–20 lines · any rule`) and `caro` for 15×15 to 20×20 Caro records (`15–20 lines · Caro`);
    the KataGo weights it knows say `Go`. Any other name says `Unknown weight, not checked`. A
    row that is not for the open record carries **Not applicable** (不适用), whose tooltip names
    the record; choosing such a weight puts a line under the list saying that the analysis
    pauses while it is in use. Arrow keys, Home and End move the choice in the focused list.
  - The Gomoku weights the service starts are offered whether or not its model list names them
    (the service currently lists only its KataGo weights). Which ones are offered this way was
    established by starting them on the real service: `renju`, `freestyle` and `standard`. The
    service has no `bigboard` or `caro` weight at present, so those two appear only if its list
    names them. Weights added this way follow the service's own rows, marked `Not in the
    server's list`. A refresh of the list keeps one of them chosen instead of
    replacing it with the service's default, which it still does for any other weight the
    service does not list.
  - When the service has no file for the chosen weight, the start fails and is not retried: the
    engine is left stopped and the failure says **The Zhizi service has no weight “caro”.
    Choose another one in Zhizi model.** (智子服务没有「caro」这个权重，请在智子模型中换一个。),
    with the weight's name. Nothing of Zhizi is left connected, so another weight can be enabled
    at once. This applies to Go and Gomoku starts alike.
  - Playing a Zhizi entry against itself opens two connections on the same account. Each is
    billed separately. This worked with **On-demand 1x** (按量 1x). Two simultaneous connections
    on a monthly VIP plan have not been verified. If the service refuses a connection, the match
    message identifies the participant by its original number and name, even after a colour
    swap. A connection limit is shown only when the service reports it explicitly.
  - The chosen weight decides the Zhizi entry's engine category when Zhizi is enabled: a Gomoku
    weight makes it a Gomoku engine and `caro` a Caro engine, so the entry is grouped
    with the other engines of that category (the entry's **Game type** note says
    `Set by the Zhizi model chosen in Remote Compute`); a known KataGo weight leaves a Go
    entry, identified at its start as before; for a weight the program does not know, the entry
    takes the open record's category unless its category was chosen by hand. A Gomoku or Caro
    Zhizi entry asks the service for `--engine-type gomoku` with the chosen `--kata-weight`, in
    place of the plan's `--engine-type go`; a Go entry starts with the plan's arguments as they
    are. A Gomoku weight chosen while a record of another size is open sets the entry to a size
    the weight plays (15×15, or 16×16 for `bigboard`).
  - A known weight that is not for the open record pauses the analysis like a game type
    mismatch: the card above the status panel says `Zhizi model doesn't fit, analysis paused`,
    names the weight, what it is for and the record, and offers
    **Zhizi model**, which opens this page. **Resume analysis** is unavailable
    meanwhile. A weight the program does not know never pauses it. A Gomoku weight on a Go record
    (or a KataGo weight on a Gomoku record) is the usual game type mismatch. A Zhizi compare
    engine in **Double engine mode** pauses the same way when its category is the record's but
    its model does not fit the record's rule or size: only that engine pauses, and its strip says
    `Zhizi model doesn't fit, paused` (`Game type mismatch, paused` stays for another category).
  - Changing the record's rule between Freestyle, Standard and Renju sends the running Zhizi
    engine the rule command alone; it is not restarted. Choosing another weight restarts it.
  - Gomoku on Zhizi works with on-demand and membership plans alike and uses the same sign-in and
    billing as Go. An on-demand session on the real service has been run with `renju` (start,
    analysis with the draw rate, a rule change, a change to `freestyle`, disconnecting); the
    membership path has been exercised against a local fake service only.
  - Remember-token and remember-password choices are independent. Secrets use the native
    credential store, with a visible session-only fallback when it is unavailable; neither is
    written to `config.json`. Logout clears the account credentials. A custom link can itself
    contain a credential: its saved URL is part of this client's private configuration, so do
    not share that file. Diagnostics omit passwords, tokens and credential-bearing URLs.
    When the saved startup choice is Zhizi but no token is available, startup uses the first
    usable local engine for that session, if one exists. The saved provider, default engine and
    last-engine choice stay unchanged.
  - Switching replaces the foreground engine and synchronizes the current board, komi and
    rules. Automatic quick analysis borrows a cloud foreground engine rather than launching a
    separate local process, and so do **Flash analysis**, **Batch deep analysis**
    and **Whole-game deep analysis** while **Deep analysis settings**' command
    was never edited and its **Remote engine** is off. A switch succeeds once the new engine has confirmed
    the board sync; only then does successful cloud/local switching run the normal analysis
    preload entry. **Switch to local engine** (切换到本地引擎) selects the first local entry whose
    executable and referenced model/config/JAR files exist. The engine menu's **Shut down engine >
    Shut down current engine** (关闭引擎 > 关闭当前引擎) disconnects it; closing the center alone
    leaves an established engine running. Closing the engine while a switch is still starting
    it (for example **Shut down all engines** (关闭所有引擎)), or switching to another engine, ends
    that switch: the center becomes usable again and reports that the switch did not complete.
  - The center's footer shows the state of the main and comparison Zhizi engines' connections
    whatever engine is chosen: `Main/comparison Zhizi engines: disconnected`,
    `Main/comparison Zhizi engines: connection retained`, or
    `Main/comparison Zhizi engines: task or connection change active` while one is starting,
    switching, restarting or held by a task.
    **Disconnect Zhizi engines** (断开智子引擎) there ends the connections of the foreground, the
    comparison (**Double engine mode**) and the kept-for-quick-switch Zhizi engines, and drops a
    Zhizi switch the center still has under way; a late answer to that switch neither reconnects
    nor is shown. Function search's **Disconnect Zhizi engines** is the same action: while the
    center is open it runs through the center, so both can be used while that switch is under way.
    Local engines and **Custom Compute** keep running and keep their places. A Zhizi seat it
    empties stays empty: the saved provider and engine choices are unchanged and no other engine
    is started, so the footer then reads **No active primary engine** (当前无活动主引擎), as it does
    after **Shut down all engines**, and its status dot
    follows the engine again (grey with no foreground engine). A sign-in, verification-code,
    password-reset or sign-out request still under way when the disconnect finishes keeps the
    account controls disabled until it returns, so **Send code** (发送验证码) cannot be sent a
    second time meanwhile (Java enabled them again as soon as the disconnect finished). It is
    refused, with a message, while a Zhizi engine is starting, switching or restarting, takes part
    in an engine game, or is held by a running game or analysis task; finish that first. The
    reconnection of a lost session (below) is the exception: it can be disconnected at any
    moment. A switch
    to Zhizi counts as switching until the new engine has confirmed, or refused, its first board
    sync. Independent analysis work that runs its own engine (**Deep analysis settings**' command)
    is not covered and is ended on its own. The note under the button says so too: closing the
    connection, or the client, does not confirm that the service has stopped billing. Removing a
    Zhizi entry from the engine list ends its connection at once. Differences from Java: the
    footer follows the connections as they change (Java reads them every 500 ms); Java does not
    count an engine held by a task as busy; Java refuses the disconnect while a lost session is
    being reconnected; and Java keeps a selected engine that left the engine
    list. These paths were exercised against a local fake service only; a live Zhizi session has
    not been tested.
  - Reconnecting a lost session: an established Zhizi session that is lost is connected again at
    most three times in a row, 1, 2 and 4 seconds after each loss. A reconnection that produced
    an accepted analysis result, or a legal move in a game, starts the count again. While it
    waits and connects, the engine is a starting engine: the status area shows `Engine is
    loading...` and the center's footer
    `Main/comparison Zhizi engines: task or connection change active`. A session lost
    again after the third reconnection is not reconnected: it is reported like a start that
    failed (`Zhizi Cloud closed the connection before it was ready. Try again later.`), the
    foreground seat is left empty, and Zhizi is used again by enabling it or starting the
    engine anew. When the service cannot be reached at all, the one reconnection waits its
    second, makes the three attempts of a start and stops with that start's failure.
    **Disconnect Zhizi engines** ends a reconnection at once, whether it waits, connects or
    brings the engine back to the position, and nothing connects afterwards. Each reconnection
    asks for a fresh socket token. Java reconnects at once every time a session is lost,
    without a limit, and refuses the disconnect meanwhile. Covered with a local fake service
    in core tests; whether the live service ever drops a session right after accepting it, and
    whether it bills a reconnection, is not known.
  - Zhizi uses HTTPS account operations and its Socket.IO v4 transport. Like Java's
    socket.io client, the session joins the namespace named by the (decoded) path of the address
    the socket token gives, and an address with its own query sends that query in place of the
    token's. A startup has at most
    three connection attempts with a fresh socket token for each; temporary token-service
    failures share that budget. A refusal that names authentication, the plan, the balance or
    the account (the words Java's transport treats as final) does not retry, nor does a proxy
    that asks for credentials (407), whether to a `ws` upgrade or to the tunnel of a `wss`
    link. Each attempt must receive the Engine.IO open within 30 seconds, as Java's socket.io
    client does, and within 60 seconds join the session's namespace and have the engine report
    ready.
    A Zhizi start that fails says why, in the failure window and in the center's status: the
    socket token request failed (with a specific message for the service's known failure keys),
    the service or the proxy could not be reached (also when the session did not open in time),
    the service refused the session, it closed the connection before the engine was ready, or the
    engine was not ready in time. The failure window keeps the plan of the start that failed
    even when it opens after other windows. A
    refusal shows the first line of the service's message only when that line names no
    credential, address, account, long number or structured data. On the VIP plan (also when
    the plan is left empty) a plan or quota refusal adds the hint to switch **Connection mode** to
    **On-demand 1x**.
    A proxy setting that cannot be used at all (no host or port) fails before any attempt, with
    the general message.
    Account HTTP and both cloud WebSocket transports use the selected direct, system-proxy or
    manual-proxy mode. Invalid or unavailable manual proxies never fall back to a direct connection.
    An established Zhizi analysis that has no accepted visit
    progress for 20 seconds triggers the foreground recovery path, independently of the ordinary
    alive-check preference. Late data from a retired connection cannot update the board. Custom
    WebSocket failures use the normal engine failure/restart policy. On a custom link, any new
    command ends a running analysis query, as on a local KataGo, and the service is told to
    terminate it, so browsing to another position starts that position's search; an engine move
    asked with analysis keeps that move's evaluation. An explicit `stop` is confirmed only after
    the service sends that query's final result and its terminate acknowledgement, even when later
    commands were already answered; when that happens while a newer analysis is reporting, the
    confirmation follows the end of that analysis, so its reports stay with it. A refused
    terminate fails the custom engine, as in Java.
  - Local protocol fixtures, a fake service (see [Development](development.md#acceptance-channel)) and the Linux desktop exercise these paths.
    Signed in to the live Zhizi service on Windows, the account, usage and credit details and the
    payment page (without an order) work, and one authorized **On-demand 1x** start analysed
    through the live service before switching back to the local engine. **VIP monthly** (VIP 包月)
    starts, paid orders, longer
    billed sessions and independently hosted custom-service acceptance have not been run;
    fixture success is not a claim of current provider availability.

## GTP console and logs

- GTP console (`E`; also **Window** (窗口) > **Panel** (面板) > **GTP console**, the function search,
  **Contribute**'s **Full Console** (完整控制台) and the analysis progress window's **GTP console**)
  shows the engine traffic and sends commands. Its resizable window uses the same title bar and
  interface colours as the main window. It minimizes with the main window, closes with the
  program and can move onto another screen. Its close box, `Esc` (from any
  of its controls) or the same entries again hide it, keeping its text, without stopping the
  engine. It opens again where it was and at the size it had, also after a restart, and a console
  shown when the program closed opens again at the next start (**Reset window positions**
  (重置界面位置) forgets both). A console closed maximized opens maximized, and un-maximizing
  returns it to where it was last
  moved or resized. On Windows with screens at different scaling it opens on the screen it was
  on, at the same position and content size in that screen's pixels. The first opening places
  it inside the main window's bottom right corner; saved bounds that no longer lie on any screen
  go there too, keeping their size where the screen has room for it (otherwise cut to the
  screen). While a modal dialog is open in the main window, commands typed
  in the console are not sent; while **Flash analysis**'s progress window disables the workbench,
  the console stays usable. Like Java, `komi <v>` sets the
  game komi and `undo` steps back in the record; other commands that would change the engine's
  board (`play`, `clear_board`, `place_free_handicap`, …) are refused because the record owns the
  position. [Diagnostics](interface.md) records engine starts, switches and exits, command types,
  response times and outcomes. During analysis each interval reports output lines and bytes,
  accepted updates and visits. A quiet interval with no updates helps locate a stall after a restart.
  Background analysis also records when a query was sent, whether the engine answered or rejected it,
  and how long it took. A waiting entry means a query or a Leela summary table was still outstanding.
  **Full Logs** (完整日志) with the **Engine/GTP** (引擎/GTP) scope adds individual output sizes
  and timing. Neither journal stores command arguments, response text or board data.
  With **Keep logging GTP when the console is hidden**
  (控制台隐藏时仍记录 GTP) (**Config > Advanced > Logging and analysis refresh**, on by default)
  turned off, a hidden console records only engines
  that are still starting; once an engine is ready its traffic appears only while the console is
  shown. A failing
  engine shows Java's failure dialog with its output, and **Copy error** (复制错误) and **Export
  diagnostics** (导出诊断包) at the start of its footer (Java keeps those two in a separate details
  window); engines that
  fail together (a startup engine and a preloaded one, say) each get their own. Four causes of a
  failed start get their own explanation in that dialog, in all six languages:
  - Windows error 206 while loading a DLL (a start-up output line such as `Could not load library
    cudnn64_9.dll. Error code 206`): the path is too long; move the engine's whole folder, DLLs
    included, to a shorter path such as `C:\katago` and change the engine's command in the engine list
    to the new path, without moving DLLs on their own. The explanation is added under the failure
    message; Java lists it with the DLL, source and detail of each finding, which this client
    shows in the failure dialog as the engine's output. Path lengths and other numbers in the output, other
    loader errors (a missing DLL, a bad image, an entry point) and success messages do not count.
    The explanation comes with the failure of an engine that ends while starting, such as the
    foreground or comparison engine; of a **Flash analysis** analysis process (**Whole-game
    lightning overview** (整盘速览（闪电）), **Deep analyze move range** (局部精析) or **Deep analyze
    all branches** (全部分支精析)) or a **Batch deep analysis** one that ends before answering its
    first query; and of **Contribute** when its last launch ends before it started a game (its
    `Starting game` line or a game
    snapshot). Each of them is read on its standard output as well as its error output. An
    analysis process that had answered a query, or a **Contribute** launch that had started a
    game, gets the ordinary failure message without it. **Whole-game deep analysis**'s own analysis
    session reports only its
    general error, without these explanations, as in Java.
  - An ONNX Runtime older than the engine needs (a start-up output line such as `The requested API
    version [24] is not available, only API versions [1, 17] are supported in this build. Current
    ORT Version is: 1.17.1`, from KataGo's ONNX builds such as DirectML and OpenVINO). The output
    names only the version that was loaded, and the explanation gives that version, then the
    Windows cause observed with the DirectML package, worded as a possibility: a process started
    with the "prefer system images" mitigation, which child processes inherit and the app cannot
    turn off for the engine, makes KataGo load the older `onnxruntime.dll` in
    `C:\Windows\System32` instead of its own (the same package started without it runs). That
    happens when the app is opened by a program whose processes carry the mitigation, so it
    suggests closing the app and opening it again from the Start menu or File Explorer. It comes
    with the same failures as the error 206 explanation.
  - A downloaded macOS engine on a macOS older than the one it was built for: the start is
    refused before the engine runs, with the required and the running version and what to do
    (upgrade macOS, use **Remote Compute**, or choose a local engine made for this system). See
    [Engine resource sources](#engine-resource-sources).
  - A downloaded Windows CUDA or TensorRT engine whose NVIDIA runtime files are missing: the start
    is refused before the engine runs, so Windows shows no "DLL not found" box for it, and the
    explanation lists the missing files and says what to do (install them on **NVIDIA GPU speed**
    (英伟达显卡提速组件) in **Engine settings**, or add the folder that holds them to the
    system `PATH` and restart the app). The files count when they are in the engine's folder, in
    the app's own NVIDIA runtime, in the Windows system folders (`System32` and the Windows
    folder) or in any folder on the `PATH` the app was started with, so a
    CUDA 12.8 / cuDNN 9 (and for TensorRT, TensorRT 10) install of your own works; the file names
    pin the major versions and CUDA 12.8's NVRTC, and a mismatch beyond that shows when the engine
    runs. Java also required the runtime manifest its own installer writes, which turned a
    system-wide install away. Engines you add yourself are not checked. The engine check of
    **Engine packages** (引擎包) reports the same case as a missing dependency without starting the engine.

  Engines are ended (`quit`, then killed after 3 s) when the application exits, including
  application Quit.
- Diagnostics and the exported ZIP use only predefined categories and numbers for engine events.
  The failure dialog filters sensitive text with a port of
  Java's credential sanitizer (`--password …`, `token=…`, JSON credential keys, authorization
  headers, URL user info, encoded forms); the live console shows raw traffic like Java, except
  an iKataGo engine's password. Text
  around the masked values stays as written: Java also decoded `\\`, `\"` and `\u…` escapes
  in any text holding one, turning `\\server\share` into `\server\share`. Only a credential
  that escapes hid (`passw\u006frd=…`) is written in the decoded text, masked. A value between
  escaped quotes (`password=\"two words\"`, `-pw \"two words\"`) is masked up to the closing
  escaped quote, an unquoted value goes on through quoted text joined to it as one launch
  argument (`password=abc"two words"`, `password=abc\"two words\"`, masked whole up to the
  next argument), and a percent-encoded assignment behind `\u0025` (`password\u0025\u0033d…`)
  is found and masked; Java left part of these values visible.

## Engine resources and performance

- Engine resources (the **Engine settings** window, non-modal, with the pages **Overview** (总览),
  **Engine list** | **Location** (存放位置), **Engine packages**, **Weights** (权重管理), **NVIDIA GPU speed**,
  **Performance optimization** (性能优化) | **Remote Compute**: the toolbar
  **Engine settings** button and the **AI is not ready - click to repair** (AI 未就绪 · 点击修复)
  banner shown while no engine has a command open it at **Overview**, the engine menu's **Engine
  settings** (`Alt+X`) at **Engine list**, the bottom bar **Update weights** (更新官方权重) button at
  the weights page and its **Remote Compute** button at **Remote Compute**; function search
  reaches each page by its name): this client does not bundle an engine. **Location** shows where
  the engines and games folder is and lets you move it or use another one (while the folder is
  empty, the first-use guide offers another one too), see
  [Location of the engines and games folder](settings-and-data.md#location-of-the-engines-and-games-folder).
  Opening the window detects the computer (OS,
  CPU architecture and threads, memory, NVIDIA GPUs through `nvidia-smi` with VRAM, driver and
  compute capability, Apple chip and Rosetta through `sysctl`, CUDA/cuDNN libraries and the OpenCL
  driver on Linux, `OpenCL.dll` on Windows); a value that cannot be read is shown as unknown.
  Without an NVIDIA GPU the **GPU** (显卡) row (on **Overview** and the guide's **Engine** (引擎)
  step) names the system's graphics adapters instead, one per line, without VRAM:
  `Win32_VideoController` on Windows (software
  adapters such as virtual or remote displays left out), the DRM cards' PCI IDs looked up in
  `pci.ids` on Linux, `system_profiler` on Intel Macs; Apple silicon shows its chip. These names
  are for display only: the recommendation still follows the NVIDIA, OpenCL, CPU and Apple checks.
  **Check this computer again** (重新检查本机) (on **Overview** and **Engine packages**) detects it
  again and rereads the installed engines, weights and configurations. **Overview** starts with
  the engine status: the running engine (the foreground engine once it is ready) with its name,
  program (the engine package and its version, or **External KataGo**), weight and **Running**
  (运行中), plus **Default engine** when the running engine is another entry; with no engine
  running (also while a non-default engine is still loading), **Engine not started** (引擎未启动)
  with the default engine and its weight, and **Start**
  (启动), which switches to the default engine (**Engine is loading** shows while it starts); with
  no engine entry, **No engine yet** (还没有引擎) and **Go to Engine packages** (去引擎包页). A
  remote or non-KataGo engine shows its program instead of a weight. Next to it are **Choose
  existing KataGo** (选择已有 KataGo) (the chosen engine and weight then appear below with **Use
  this setup**) and **Technical details** (技术详情), which opens the engine, weight, GTP config
  and analysis config paths (**Not found** (未找到) when missing) with **Copy paths** (复制路径),
  **Open engines and games folder** (打开引擎与棋谱文件夹) and **Repair analysis
  config** (修复分析配置) (available once a GTP config is installed); it stays open while the
  repair it started runs. Then come this computer and the recommended package with its reasons
  and missing dependencies, marked **In use** (正在使用) while the running engine is that package
  and **Installed** (已安装) otherwise; **Show in Engine packages** (在引擎包页查看) opens **Engine
  packages** at that package's row. **Engine packages** lists every KataGo package for this
  platform in three groups (stable, optional, experimental), one row each named by the hardware it
  is for (for example "CPU (processors with AVX2)", "ROCm gfx110X (AMD RX 7000 series)", "DirectML
  (any DirectX 12 GPU)"), with its package id, KataGo version and size beneath; **Details** (详情)
  shows its source, license, runtime needs, capability, the recommendation's reasons and, once
  installed, where it is and the result of its own last start-up check. Both **Overview** and
  **Details** list under **Missing dependencies** (缺少依赖) what detection reports absent or could
  not read (an NVIDIA GPU or driver, the OpenCL driver, AVX2+FMA, Linux libraries or an unreadable
  library cache, FUSE). On Windows, they list only the NVIDIA runtime groups whose files are missing
  from both the app's runtime and the system search paths, using the same check as the acceleration
  page. The package's runtime requirements remain visible even when installed. What an experimental
  package needs that detection does not check (a DirectX 12 GPU, a matching Intel GPU or NPU, the
  AMD GPU family) is a separate **Requires** (需要) row. A row's state is **In use**, **Installed**
  or **Downloading** (正在下载), and its one action follows from it: **Download** (下载) when it is
  not installed, **Use this setup** when it is, **Reinstall** (重新安装) for the package in use (and
  in **Details** for any installed one). The OpenVINO row chooses between running on the Intel GPU
  or NPU. A task (download, check, import, repair, cleanup) stops where it started: the button
  that started it becomes **Stop download** (停止下载), **Stop check** (停止检查), **Stop import**
  (停止导入), **Stop repair** (停止修复) or **Stop cleanup** (停止清理) while it runs, its accessible
  name too (unavailable, with **Stopping** (正在停止) in its tooltip and accessible description,
  while it stops) and turns back when it ends. A reinstall started in a package's **Details** keeps
  that **Details** open until it ends. A task started outside this window (the first-use guide,
  **AI Coach**, the detection when the window opens) stops at the resource it works on: the
  weight's card, table row or **Quick-curve lightweight model** (快速曲线轻量模型) / HumanSL block,
  the package's row (also for the guide's check of an installed package), the heading of **This
  computer** (这台电脑) on **Overview**, or **Choose existing KataGo**. Meanwhile the other buttons
  that would start a task or change a resource are unavailable (their tooltip says why), read-only
  ones still work, and the window's navigation is held. The window's footer shows the task's name,
  its object, done / total and percentage over a thin bar, without a stop button; for a download
  it also shows the source it comes from (`Source: GitHub`), its recent speed and the time left
  (speed and time left only once they can be measured: not while connecting, paused or checking,
  nor the time left when the size is unknown). When the download changes source, that place says
  why for a few seconds (`GitHub was too slow; switched to …`). On another page the footer
  is a button back to the task's page, the one way past the held navigation, and back on
  **Weight management** it shows the tab (and the official row) the task belongs to; a cleanup reads
  **Cleaning** (正在清理) there. The performance page's benchmark stops with its own **Stop
  benchmark** (停止优化) (unavailable, with **Stopping** in its tooltip, while it stops).
  The model choices (balanced, strongest (default),
  lightweight) are on **Weight management**. Nothing is downloaded, installed, switched or replaced
  without a click and a confirmation; experimental packages (Windows DirectML, OpenVINO, ROCm) are
  never
  recommended and ask first. Downloads resume and can be stopped (the partial file is kept for a
  later resume; a stopped or failed NVIDIA runtime download counts at once toward the download
  cache that **Clean TensorRT cache** (清理 TensorRT 缓存) removes).
  Each request of these tasks (the files, and the NVIDIA manifests before the
  runtime's archives) whose connection cannot be made (refused, or a name that does not resolve)
  or whose HTTPS connection is answered with data that is not TLS is made again after half a
  second, at most twice, a file resuming from its partial file.
  An engine package (including first-use guide downloads) and the two b10 weights on GitHub (including
  the quick-analysis lightweight model) share the same adaptive download path, governed by
  **Download source** (下载源) in **Config** > **Advanced**, next to **Network proxy** (网络代理),
  and in **Check for updates** (检查更新) (see [Updates](updates.md#where-downloads-come-from)).
  Under **Automatic** (自动), a single official address starts directly; when multiple official
  addresses exist they are probed in parallel first, and built-in accelerator sites are probed
  (at most 256 KiB per candidate, never counted in download progress) only when official sources are
  slow (connecting over 3 seconds, or sustained below 1 MB/s for 5 seconds), stalled (5 seconds
  without data) or unavailable. While a transfer is making progress, it switches only to a candidate
  at least 50% faster and keeps the progressing connection when no better source is found. Under
  the same network and proxy environment, a recently selected faster source can be reused directly
  for 24 hours for any file it is allowed to serve, re-selecting if it becomes slow, stalls or
  fails; a source that hits 3 consecutive real source failures is temporarily cooled down in
  **Automatic** mode for 24 hours (lifted by a network or proxy change, a successful download, or a
  successful manual speed test; cancellation, losing probes, and local disk or invalid-proxy errors
  are not counted, and no background probing runs). Changing the network or proxy clears cached
  routes and cooldowns and ignores late results from earlier runs. Under **GitHub only** (仅 GitHub),
  GitHub-hosted files use GitHub alone with no mirror or accelerator, never reusing cached
  third-party routes. With an accelerator chosen, such as the built-in **GH-Proxy** (`https://gh-proxy.org/`)
  or **Custom accelerator address** (自定义加速地址),
  the file is asked for at that `https://` address followed by the whole GitHub address (for example
  `https://example.com/https://github.com/…`) first (even if cooled down in **Automatic** mode), and
  falls back to GitHub only on stall or failure; no other accelerator is tried.
  The custom address is empty by default and is not imported from LizzieYzy Next (Java). It takes
  an address of the form `https://<server>/` (a port and a path may follow the server's name),
  written in plain ASCII characters without spaces, `\`, `?` or `#`; a missing `/` at the end is
  added. It takes no user name or password: an address such as `https://user:password@<server>/`
  is refused too. Anything else is refused when the settings are applied: the field turns red with
  the reason under it (`Enter an address in the form https://<server>/, without a user name or
  password.`), the dialog stays open and the saved value stays. An address with a user name or
  password that an earlier version saved is not used: engine package and update downloads go to
  GitHub alone, **Config** > **Advanced** shows the field as invalid when it opens, and the
  program does not rewrite the saved value on its own. Program updates read their manifests
  through the accelerator too: one that still serves an older copy delays updates until it
  refreshes (see [Updates](updates.md#where-updates-come-from)). A download moves on to another
  permitted address without requiring a speed margin when the current one cannot be reached, sends
  no data for 5 seconds, disconnects, fails TLS, redirects outside allowed hosts, answers with an
  HTTP error or HTML/JSON error page, or delivers a file whose size or SHA-256 does not match (that
  partial file is discarded). Only one source writes the partial file at a time; the next address
  continues from the part that has arrived on a matching `206 Partial Content`, or restarts cleanly
  from byte 0 when `Range` is ignored, without concatenating duplicate bytes or letting error pages
  overwrite a valid partial file. When an address resumes a part that another address delivered
  during the same download and the file then fails the size or SHA-256 check, the bad partial file
  is discarded and that address downloads the file once more from byte 0 before remaining addresses
  are tried. Local write errors and invalid manual proxy settings end the download immediately
  without trying another address, and an existing valid file is never replaced before verification
  succeeds. Only when every allowed address fails does the download fail, with the last address's
  reason. Diagnostics record outcomes without the download addresses.
  Stopping a download stops both the active transfer and any in-flight probes immediately, keeps the
  partial file for resume and tries no other address. The two b10 networks on GitHub follow
  **Download source** like the packages and are checked against the catalog's size and SHA-256
  whichever address delivers them;
  katagotraining.org's weights and the NVIDIA runtime keep their one address and never go through an
  accelerator. A download that still
  cannot reach its server says why (the network error). One whose HTTPS connection was
  intercepted says so instead and asks, when the computer runs software that filters HTTPS (an ad
  blocker such as AdGuard, or an antivirus scanning encrypted connections), to exclude the
  program from that filtering, otherwise to check the network and proxy settings. Diagnostics
  omit the TLS error text. The official weight list and the update manifests make each request once
  (see [Updates](updates.md#downloading-a-package) for program updates).
  Engine packages and the three Java models are checked against pinned SHA-256 digests and sizes,
  the NVIDIA runtime against versions and digests built into the program (CUDA runtime, cuBLAS,
  nvJitLink, NVRTC, cuDNN and TensorRT): NVIDIA's release manifests only say where to download,
  and a manifest naming another version or digest is refused with the expected values. The
  strongest network is checked against the digest katagotraining.org reports; other weights
  from the online list are only checked against their download size (at least 1 MiB). The online
  list keeps only rows whose download link is `https://` on katagotraining.org or one of its
  subdomains and ends in a plain weight file name (`.bin.gz` or `.txt.gz`, no folders); other
  rows are left out, as in Java. A mismatch
  deletes the partial file and is reported. **Import package** (导入引擎包) (**Offline install**
  (离线安装) on **Engine packages**) installs a package zip downloaded earlier, for a computer
  without network access; the dialog says so first, and the zip
  is accepted only when its size and SHA-256 match one of this platform's packages in the built-in
  catalog. Importing an experimental-backend catalog package through the default entry without
  selecting and confirming that backend under **Experimental backends** (实验后端) fails with its
  own localized reason directing you to **Experimental backends** (no second detail line).
  **Import custom weight** (导入自定义权重) copies a weight file into the program's
  weights folder: `.bin.gz`, `.txt.gz` or `.onnx`. Only the file name's
  extension is checked, not the content; other files, `.onnx.gz`, `.zip` and files without an
  extension included, are refused and nothing is copied: the failure window (`Could not import
  custom weight`) gives the reason in the interface language with the formats it takes (`This
  file type isn't supported, so nothing was imported. Choose a weight file ending in .bin.gz,
  .txt.gz or .onnx.`). A failed resource task's window is titled after the operation that was
  asked: `Could not check this computer`, `Could not download`, `Engine check failed`, `Could
  not choose existing KataGo`, `Could not repair TensorRT`, `Could not clean TensorRT cache`,
  `Could not import custom weight`, `Could not import package`, `Could not import HumanSL model`
  or `Could not repair analysis config`; an operation refused on the spot, before any task
  starts, opens the window with the same title. Failures of the first-use guide's tasks and of
  a setup's preview and its confirmation keep `Auto setup failed`, the title Java gives every
  resource failure. When the failure has a reason of its own (a file type that is not
  supported, a package that does not match the catalog, a refused HumanSL model, a failed
  integrity check and the like), the window shows that one line in the interface language and
  diagnostics record the failure category (**Help** > **Diagnostics and Logs** (诊断与日志));
  only a general failure adds a second line with the detail, its sensitive parts removed.
  A download that no allowed address delivered says so, with why the last address failed, and
  offers, for a download started in this window, **Retry** (重试). When the file comes from
  GitHub, the message and the footer also offer **Change download source** (修改下载源), which
  opens **Config > Advanced** at **Download source**; **Retry** then starts it again with the
  source then saved. A file with addresses of its own, such as a weight from the KataGo training
  site, does not follow the download source and is not offered it. Closing **Engine settings**
  and opening it again keeps the failure and its buttons until another task starts (the check
  that opening it runs does not clear them). A download this computer could not write says
  whether the disk is full, the folder may not be written or another local error stopped it,
  without blaming an address and without either button; a file that fails its size or SHA-256
  check keeps its integrity message and is not offered as a network retry. The downloads inside
  **Repair TensorRT** are told the same way; a failure while installing files that have already
  arrived is a general failure, not a download's.
  The copy keeps the file's name and extension, a name already taken gets `-1`, `-2`, … before
  the extension, and the weight is listed under **Custom weights** (自定义权重), where **Use this
  weight** writes its path into an engine entry's command line. An existing KataGo
  can also be chosen. Installing a package creates `configs/gtp.cfg` and `configs/analysis.cfg`
  in the engines and games folder from the package's example files when they are missing and keeps
  existing ones; when one of those places holds a folder, a link or anything else that is not a
  regular file, the install fails (`The engine package was not installed: the config file location
  below holds a folder, a link or something else that is not a regular file. Move or rename it, then
  install again.`, with the location under it), the package is not recorded as installed and what
  is there stays as it is. If installation fails or is cancelled, the previous package is restored.
  The installer removes only its own unchanged config files, and only if it can rule out an
  open writer. On macOS it keeps all newly created configs, even if they appear unchanged.
  The result lists the new files it kept. Retrying uses the
  existing files. On a drive without hard links (exFAT or FAT, as on many USB sticks, for
  example under the portable program), installing a package, importing a custom weight or HumanSL
  model and creating a missing config copy the file into place instead of linking it, and an
  existing file is never written over. Every downloaded or imported package is started right after installing for
  `katago version` (and, for NVIDIA drivers between 528.33 and 570.65, KataGo's one-second
  inference probe); the window's foot reports the install with the check's result (a passed check
  adds that **Use this setup** makes the package the engine, except for the package the engine in
  use already runs), and a package
  that does not start stays installed with the failure on its row, which stays after other packages
  are checked. The version command has 8 s (20 s for NVIDIA packages). When it runs out of time,
  or fails without an answer that names a cause (an unrecognised exit or launch error; a wrong
  architecture or missing library is reported at once), it is run once more after a quarter
  second and that answer stands, because a newly installed KataGo's first run can take 6–8 s in
  macOS's first-launch check, which the second run does not repeat (Java repeats only the start
  failure). Stopping the check before the second run starts keeps the first run's answer and
  starts no second run. Like Java's check, a pass means the version command succeeded (with the
  CUDA probe where it applies), so it reads **Version check passed** (版本检查通过); a backend
  failure those commands do not exercise, such as a GPU runtime that fails to load, first shows
  when the engine starts, in its loading card and failure dialog. Reinstalling the
  package the running engine uses starts the newly installed files
  for the check (the running engine is not switched). There is no separate verify
  button. **Use this setup** checks an installed package first when it has not been checked since
  it was installed. It and **Use this weight** (**Weight management**) open **Confirm engine
  setup**, where **Apply setup** (应用设置) is the main button (Enter) and **Cancel** (Esc) changes
  nothing: choose
  the weight and, under **Engine entry** (引擎条目), the entry. **Use this setup** offers **Add a
  new managed entry** (新增托管引擎条目) or an entry to update; **Use this weight** only replaces the
  weight of an existing entry and never adds an entry, and lists only the entries whose command
  names `-model` exactly once. The engine in use is selected first unless it already
  uses that weight, then the first entry that does not; new engines come from
  **Engine packages** or the **Engine list**. With no such entry, **Use this weight** is
  unavailable and its tooltip names those two pages. Java's **Use this weight** instead added a
  `KataGo · <weight>` entry running the engine in use (or reused an identical one), made it the
  default and switched to it. The update list holds the entries this dialog created (by ownership, even after their files
  were changed, while the command is still a KataGo on this computer) and local KataGo entries
  whose command names one `-model`; remote (SSH, **Remote Compute**, `ssh …`) engines and other
  programs, including KataGomo (an entry this dialog created included, once its command became one) and KataGo
  commands without `-model` are not listed. An
  update keeps the entry's name and other fields and changes its command only: **Use this
  weight** replaces the `-model` value. If changing it would also select a different program,
  configuration or auxiliary model, the change is refused. **Use this setup** regenerates a managed entry's command
  and, in an entry you wrote, replaces the program, `-model` and `-config` values, leaving every
  other argument as written (the same quoting rules as the engine list's **Program**, **Weights**
  and **Config** lists). **Use this weight** accepts local weights, including those marked
  **In use**, except files used by Gomoku or Caro entries. The chosen entry decides, by its own
  KataGo version. The next step shows the name and the command before and after, the
  changed part marked, each line wrapping only at its spaces, also those inside a quoted path (a
  run without spaces, such as `-config` or a folder name, moves to the next line whole when it fits
  there; one longer than the line breaks inside it), and saves only after confirming; a value the
  command does not name exactly once, a path holding both quote kinds, a Transformer weight for an entry
  whose KataGo is older than 1.17 or whose version is not known yet (start that engine once), or
  **Use this setup** with an engine that has no passed check refuses the change with the
  reason and nothing saved. If the CUDA check fails for a weight, choose another weight in the
  first-use guide or **Overview** and try again without importing the package again. The new
  choice must pass its own check. A new entry can be named there; left blank it is `KataGo (<model>)`,
  the placeholder shown. **NVIDIA GPU speed** is about NVIDIA only: on Windows its CUDA and
  TensorRT runtime rows list the runtime files found neither in the app's own runtime, the
  Windows system folders nor on the system `PATH` the app was started with (after changing
  `PATH`, restart the app). The CUDA row
  names both ways to supply them: the download below, or adding their folder to `PATH` and
  restarting. Get the CUDA and TensorRT engines from **Engine packages**. On other systems,
  **NVIDIA GPU speed** links to the packages available for that computer. On Windows,
  **Install CUDA/cuDNN runtime** (安装 CUDA／cuDNN 运行库) downloads the missing CUDA 12.8 / cuDNN 9
  runtime, and **Repair TensorRT** (修复 TensorRT) reinstalls the
  CUDA engine package (HumanSL CUDA companion), the TensorRT engine package and the TensorRT 10.9
  runtime, each after confirming (drivers are never installed). Only HumanSL needs the CUDA companion.
  To enable TensorRT or switch to CUDA, select a local Go KataGo entry to update or add a new one, and select the weight.
  Check the proposed change before applying it. The selected engine becomes the default only
  if requested or if there was no usable entry. Switching remote providers preserves the
  default too. Opening the **Weight management**
  page loads the official network list from katagotraining.org (its networks table, with the
  strongest
  network's digest and size from its API); a window open or **Refresh** (刷新) starts one load,
  and none while one is running. The official table is that list in katagotraining's order,
  with Elo, release date and
  the **Official strongest** (官网最强) and **Latest** (最新) markers; the recommendation cards stay
  as quick choices and their weights are not repeated as table rows, except katagotraining's
  strongest and latest networks, which keep their rows and markers when a card offers them. A
  card's title and note come
  from its catalog entry (architecture, family and purpose tier, such as **Transformer 11B ·
  strength first** (Transformer 11B · 棋力优先)), and the card of the catalog's default model ends
  in **(recommended)** (（推荐）), so the cards follow an update of the recommended weight. The page
  is not tied to the running or default engine. Weights used by Gomoku or Caro entries remain
  visible but are excluded from Go setup and package checks. Use **Engine list** to edit a
  KataGomo entry directly. The table's **Architecture**
  (架构) column reads TF or CNN where the architecture is known: for an official network from the
  list, for a custom weight from the model name in a KataGo weight file's header. A weight that
  gives neither, such as a custom `.onnx` model, shows `—` there and no architecture in its
  details. A selected network's details give **Architecture**, Elo, size,
  date and markers, and **Source: katagotraining.org** (来源：katagotraining.org), a link that opens
  the network's file address (its tooltip) only
  for a network of the loaded list at its own official address.
  A failed load shows the
  reason above the table (the cards and a previously loaded list stay). **In use** (使用中) marks a
  weight that any local entry of the engine list uses (a remote engine's files are on its host:
  SSH, **Remote Compute**, or a command starting `ssh` or `plink`), in the table's state column and
  beside a card's button, its tooltip naming those entries (`Engine entries using it: …`); it does
  not stop **Use this weight**.
  **Downloaded** (已下载) and **In use**
  follow the model's identity: a digest when both sides have one, else a model header naming one
  katagotraining network, else the file name (Transformer headers name only the architecture), so
  an entry's weight counts wherever it is; a relative `-model` is the file the engine opens from
  where it starts (the command keeps it as written). The file **Use this weight** takes is the copy
  in the weights folder, else an entry's copy, whichever is still there; an entry naming a file
  that is gone still marks the weight **In use**, and with no copy here the weight offers
  **Download** instead of **Use this weight**. Java's page head showed the engine in use's
  weight, and **Use this weight** was unavailable for it.
  Official models are named by family and purpose (for example **10B · balanced speed**
  (10B · 速度均衡) and **10B · lightweight fast** (10B · 轻量快速)).
  Selected-move focus is not supported by these releases.
  Network access follows **Settings** (设置) > **Network proxy** (direct by default, system,
  or a manual HTTP proxy).
- Engine performance: the engine list has Java's thread policy (CFG uses the engine's config file;
  Benchmark uses the measured recommendation and sends `kata-set-param numSearchThreads` at start),
  **Performance check** (性能检测) opening the performance page, **Generate** to build a command
  from chosen files (including the iKataGo account form, whose password goes to the credential
  store, see [iKataGo](#ikatago)), and **Strength settings** for engines
  that publish a configuration schema (saved with
  the entry, the engine's config file is not edited). The official benchmark runs only when
  clicked, or after start-up when **Run smart benchmark on first launch** (首次启动智能测速) is
  turned on (off by default); it can be stopped. The performance page keeps the run's whole
  output (sanitized, each line cut at
  300 characters) in a box that scrolls back to its first line: new lines are followed while the
  box is at the bottom and leave it where it is once scrolled up, the output stays after the run
  until the next one starts, and **Copy all output** (复制全部输出) copies it. A run that prints
  more than 5,000 lines keeps the last 5,000 and says how many earlier ones were not kept; the
  window's footer shows only
  the latest line. Its recommended search threads stay in use until the policy is changed or
  measured again; the measured server threads and batch size apply only while the engine, model
  and config are unchanged, and the page then marks the result as historical. Measured analysis
  settings saved with an engine (for example in a configuration imported from Java) still apply;
  this product does not import measured reports. When the inspected engine has them, the page
  names the scenes (**Live analysis** (实时分析), **Whole-game analysis** (整盘分析)) and shows
  **Restore original settings** (恢复原配置) beside **Run official quick optimization again**
  (重新运行官方快速优化), which removes them after a confirmation (a running engine, the
  **Double engine mode** secondary one included,
  starts again with the restored settings and keeps its seat). They and Apple Silicon tuning apply
  only while the content of the engine, model and config still matches, which is checked before
  the engine starts without blocking the window. Apple Silicon deep tuning is experimental and
  asks first.

## Contribute

- **Contribute** (KataGo distributed training, the engine menu's **Contribute** submenu;
  **Settings** > **Show contribute menu** (显示跑谱贡献菜单) hides it):
  **KataGo Distributed Training Settings** (KataGo分布式跑谱设置) keeps Java's fields (engine path,
  optional config, custom command with the Java SSH remote, user name, password, simultaneous
  games, ownership, no rating games, auto save) and **Configured Engines** (已配置引擎) fills the
  path from a saved engine. The line under the fields says what this
  client knows: an official package it installed shows its catalog status (a package marked
  unsupported, the Windows DirectML and OpenVINO builds, cannot be started; the others are not
  verified by this client against the training server); any other engine or command is unknown
  and still allowed. **Start contributing!** (开始跑谱贡献!) starts `katago contribute` with Java's
  command line (the
  password is masked wherever the command is shown) after closing the analysis engines and
  opening a new empty board. The **KataGo Distributed Training** (KataGo分布式训练) window shows
  the console, the tip, the watched game (type, komi, result, rules) and Java's game/move
  navigation, auto play, **Pause** (暂停) / **Resume** (恢复), **Normal stop (delayed)** (顺序结束(延迟)),
  **Force Stop** (强制结束(立刻)) and **Save all games** (保存所有棋谱). While it runs the board cannot
  be edited and other engine work (including **Remote Compute** and applying a settings import) is
  refused; while paused
  both are free again. A record opened while paused is left alone: the watch's auto play and later
  moves of the watched game only reach the contribution's own board, and choosing the game in the
  list shows it again. **Contribute** does not start while a **Try** (试下) or a GMA move holds
  the engine. A
  crash restarts it up to three times (a missing CA bundle adds KataGo's `cacert.pem` once); a
  build without distributed support or one the server rejects stops at once with the engine
  failure window and **Restart** (重启引擎).
  A KataGo older than the server accepts is stopped with a link to the releases page. Closing the
  application stops the contribution process.

## Engine resource sources

The trusted catalog (`crates/lizzie-core/resources/catalog.json`) pins qualified official
KataGo release assets separately for each platform and backend: v1.18.2 for CUDA and v1.18.1
for the other upstream packages. The macOS Metal packages are self-contained builds made by
this project from the official v1.18.2 tag (`.github/workflows/katago-macos.yml`,
`tools/katago-macos/build.sh`) and published as release assets of this repository; they carry
the licenses of KataGo, of the components vendored in its source and of every bundled library,
and the build stops when one is missing.
Each package records its own origin, source tag and commit, release, licenses, archive and
executable SHA-256 digests and sizes. Downloads and offline imports must match that identity;
installation checks the root executable and all required files and directories before activation.
Packages live in `engines/<id>-<archive-sha256-prefix>/`, so a new package does not replace one
an existing entry still references.

The two macOS packages also record the oldest macOS they run on (`minimumMacOS`, 15.0: the
`MIN_MACOS` build target of `tools/katago-macos/build.sh`). On an older macOS, read from
`sw_vers -productVersion`, every start of an installed package's engine is refused before its
process runs (the foreground and secondary engines, engine games, the analysis processes,
benchmarks and the GTP configuration), and so is **KataGo auto setup** (引擎一键设置)'s **Engine
check** (引擎启动检查). The failure dialog, or **KataGo auto setup**'s status and message, explains
which version is needed and which one runs; analysis processes other than **Whole-game deep
analysis** and benchmarks report it through their usual failure message, while **Whole-game deep
analysis** reports only its general engine error, as for any start failure of its
session. Engines the user configured, packages without that record and other systems are not
checked, and an unreadable version is not treated as older. Java runs the same check before
each bundled launch, reading
the oldest version from `macOSMinimumVersion` in the `source-build.json` beside the engine
executable, where this client reads the package's `minimumMacOS` record; its engine check
stopped without an answer there, which this client shows instead. The error 206 explanation
and this refusal have been tried with stand-in engines only, not on a real Windows path that
is too long or on an older macOS.

Official Linux executables are AppImages and require `/dev/fuse` plus `fusermount` or
`fusermount3` on PATH. Recommendations check each package's system libraries, the CUDA/cuDNN
library versions the system loader actually selects (read from its cache and soname links),
minimum NVIDIA driver and CPU AVX2/FMA requirements. Unknown facts remain
unknown and explicit verification reports runtime failures. Windows NVIDIA runtime components
come from NVIDIA's redistributable archives: CUDA runtime 12.8.57, cuBLAS 12.8.3.14, nvJitLink
12.8.61, NVRTC 12.8.61, cuDNN 9.8.0.87 and TensorRT 10.9.0.34 are pinned by version and SHA-256,
with license files kept next to the installed libraries.

Analysis is supported. Point evaluation is not supported by these releases. Official
non-ONNX builds include upstream distributed support and are offered to **Contribute** as not
verified by this client; DirectML and OpenVINO builds do not support it and cannot be started
there.
Models remain the b11 network from katagotraining.org (KataGo Neural Network License) and the
two b10 networks from the KataGo v1.17.1 release; the HumanSL network `b18c384nbt-humanv0` from
katagotraining.org's extra models is pinned for **AI Coach** only. License references are shown
per asset; official
packages do not need the `licenses/` folder or `source-package.json` that LizzieYzy Next (Java) packages carry.

### Recommended weight updates

The recommended weight is the model the catalog's `defaultModelId` names; first-run setup and the
recommendation cards read it from the catalog, and the app never asks katagotraining for it at run
time. `.github/workflows/recommended-weight.yml` runs weekly and on demand (`workflow_dispatch`)
on the default branch only (its first step compares the exact ref, case included, before any
repository code runs), with only `contents: write` and `pull-requests: write` and no secrets
besides the workflow's own token. It runs `tools/recommended-weight`, which reads
katagotraining's strongest-network API with the app's own rules: the download URL must be the
network's file name under `https://media.katagotraining.org/uploaded/networks/models/kata1/` and
the name must pass the catalog's name check. When that network is already the recommended weight
the run changes nothing. Otherwise it checks that the API's creation date is a real date and that
the API's Transformer mark (`kata1-tf<n>-`) agrees with the app's Transformer classifier, then
downloads the file, checks its size and SHA-256 against the API, checks that the model header names
the same network, and checks the KataGo version a Transformer network needs (1.17.0) against the
oldest engine package in the catalog. It then changes only that model's file name, download URL,
release date, size, SHA-256, architecture, display family and minimum KataGo version. The body
lists the old and new model, their Elo from katagotraining's networks list (only a plain rating
such as `14637.2 ± 16.0 - (4,338 games)`; `未知` otherwise or when the list has no entry), the
sources and the digests; text from katagotraining is escaped before it reaches the body. A body of
60000 bytes or more, or a title (also the commit message) over GitHub's 256 characters, fails the
check. Any failed check fails the run with the reason in its summary, before anything is pushed.

`tools/recommended-weight/publish.sh` then publishes the change. Before pushing it asks GitHub for
this repository's open pull request from `automation/recommended-weight` to the default branch
(the REST pull request list filtered by `owner:branch`, so a fork's pull request from a branch of
the same name is never touched); a failed query stops the run with nothing pushed. It
force-pushes the fixed branch, then edits that pull request once GitHub reports the pushed commit
as its head, or opens one when there was none. A failure after the push says in the run summary
that the branch head may have changed while the pull request body did not.

A pull request the workflow's token creates or updates runs its `pull_request` workflows only after
a maintainer with write access approves them, and the repository has no pull request check for the
catalog: before merging, a maintainer checks out the pull request's head, runs
`cargo test -p lizzie-core --test resources` and records the head SHA and the result on the pull
request. The repository must allow GitHub Actions to create pull requests (Settings → Actions →
General → Workflow permissions).

The tool runs offline on recorded responses: `cargo run -p recommended-weight -- --catalog <file>
--work-dir <dir> --body <file> --recorded <dir>`, where the directory holds `strongest.json` (the
API answer), optionally `networks.html` (the networks page) and the network file under its own
name. Without `--recorded` it reads katagotraining. `publish.sh` chooses the pull request with
`recommended-weight select-pr` on GitHub's answer.
`node tools/cargo-test.mjs -p recommended-weight` covers the unchanged case, the update, each
refusal, the pull request choice and `publish.sh` (on Unix, with
recorded GitHub answers and stand-in `gh` and `git`) with recorded responses and small stand-in
network files.

### KataGo release updates

`.github/workflows/katago-release.yml` drafts the catalog update for a new KataGo release. It
runs weekly and on demand under the same rules as the recommended weight workflow: on the
default branch only, with the exact ref checked first; with only `contents: write` and
`pull-requests: write` and no secrets besides the workflow's own token, which the check step does
not get. It runs `tools/katago-release`, which reads the latest release of `lightvector/KataGo`
from the GitHub API and looks at every catalog package whose `origin` is `official-release` and
whose version is older than the release's tag.

For each such package it reads the platform, backend and variant from the current file name (the
Eigen or AVX2 build, the CUDA version together with the cuDNN or TensorRT major version, the GPU
architecture of a ROCm build) and looks for the one release asset with the same three; library
versions finer than that (cuDNN 9.8.0 to 9.10.0, ROCm, ONNX Runtime, OpenVINO) may differ.
`+bs50` builds are never used. The asset is downloaded from the address the app builds for it and
checked against the size and SHA-256 the release gives; the executable's size and SHA-256 are read
from the zip, and the updated entry is installed into a scratch directory with the app's own
installer (archive paths, required files, executable digest). Nothing downloaded is run. Only then
does the entry's file name, size, SHA-256, executable size and SHA-256, required files, version,
release tag, source tag and source commit (the commit the tag points at) change. The required
files are the ones the entry listed that the package still has, followed by the executable,
`default_gtp.cfg`, `analysis_example.cfg` and every top-level library (`.dll` on Windows, `.so` on
Linux) and directory not listed yet. Every other field and every other byte of the catalog stays
as it was, including the project's macOS builds and the models.

A package with no such asset, with several, or one the app's installer refuses keeps its entry,
and the pull request body lists it with the reason; it also lists the release's assets that no
entry took. When no package can be updated, the run changes nothing and its summary lists the
kept entries. A failed download or digest, a latest release whose tag is not `vX.Y.Z` or that is a
draft or prerelease, a tag commit that cannot be read, an updated catalog that fails validation, a
body of 60000 bytes or more and a title over 256 characters each fail the run before anything is
pushed. Text from the release is escaped before it reaches the body.

The body ends with the maintainer's to-do list: check each updated package on its platform and
hardware (it starts, reports the new version and analyses); update the `KATAGO_TAG` pin in
`.github/workflows/katago-macos.yml` to the new tag, run the workflow, verify that the resulting
artifacts carry the new tag, and update the macOS Metal entries separately; check the
fields the tool does not change (versioned license links, `externalLibraries`, `cpuFeatures`,
`runtimeRequirement`, and `cuda`, `cudnn`, `tensorrt` with the pinned Windows NVIDIA runtime when
the body reports a changed library version in a file name); handle the kept entries; and record
the result of `cargo test -p lizzie-core --test resources` on the pull request's head, as for the
recommended weight.

`tools/recommended-weight/publish.sh` publishes the change with `DRAFT=true` from the branch
`automation/katago-release`, choosing the pull request the same way: a new pull request is opened
as a draft, and an open one (from an earlier run for the same or an older release) is updated in
place and keeps its draft state. Each run force-pushes that branch, so changes a maintainer wants
to keep go into a pull request of their own.

The tool runs offline on recorded responses: `cargo run -p katago-release -- --catalog <file>
--work-dir <dir> --body <file> --recorded <dir>`, where the directory holds `release.json` (the
latest-release answer), `commit.txt` (the tag's commit) and each package under its own name.
`node tools/cargo-test.mjs -p katago-release` covers the field computation, the matching by
platform, backend
and variant, missing and ambiguous assets, packages the installer refuses, unchanged fields,
escaping and the length limits, on a recorded release and small stand-in packages built from the
catalog's entries; `node tools/cargo-test.mjs -p recommended-weight` covers the draft pull request.
