# Interface

Menus, toolbars, dialogs, the main window, settings, appearance and panels.

## Menus, toolbars and dialogs

- The menus work from the keyboard as Swing's do: `F10` opens the first menu with its first item
  selected (and closes the open one); `Up`/`Down`, `Home`/`End` move between items, `Enter` or
  `Space` chooses, `Right` opens a submenu and `Left` closes it, `Left`/`Right` on a menu's
  outer level move to the neighbouring menu, and `Esc` closes one level at a time, the focus
  going back where it was. A toolbar popup opened from the keyboard and the board's context
  menu take the same keys. Items that destroy record content (**Clear board** (清空棋盘),
  **Delete move** (删除一手), **Delete branch** (删除分支), **Clear all setup stones** (清空全部设置子))
  and **Help** (帮助) > **Clear all personal data** (清除所有个人数据) are in red, like the bottom
  bar's. A menu or toolbar popup taller than the room it opens into scrolls inside, and the
  arrow keys keep the chosen item in view; a submenu that would cross the window's right edge
  opens to the left, and one that would cross the bottom moves up, so every item is reachable
  down to the smallest window (520 × 400). In a window too narrow for every menu, the last ones
  move into **More menus** (更多菜单) (`…`) at the end of the menus, each as a submenu with its
  usual name, and the window buttons stay on the bar; `Left`/`Right` reach **More menus** like
  any menu.
- The menu bar groups Java's items by purpose, a change from Java's order; every item keeps its
  name, check mark, dialog and key. The engine menu (titled with the foreground engine) lists the
  engines, **Restart current engine** (重启当前引擎) and **Shut down engine** (关闭引擎), then
  **Set engine rules (KataGo)** (引擎规则(KataGo)) (`Shift+D`) and **Set engine parameters** (引擎参数)
  (`Alt+D`), then **Engine settings** (引擎设置) (`Alt+X`,
  Java's **Engine** (引擎)), and last the **Contribute** (跑谱贡献) submenu, shown while
  **Settings** (设置) > **Show contribute menu** (显示跑谱贡献菜单) is ticked. Java's **KataGo auto
  setup** (引擎一键设置) and **Remote Compute** (远程算力) items are not in it: the toolbar's
  **Engine settings**, the bottom bar's **Remote Compute** and function search open those pages
  of the **Engine settings** window, and function search shows them under **Engine
  settings**. **Window** (窗口), after **View** (显示), holds **Panel** (面板), **Toolbar** (工具栏),
  **Layouts** (布局), **Independent board mode** (浮动棋盘模式), **Large sub board** (放大小棋盘),
  **Large winrate graph** (放大胜率图), **Show comment/blunder panel toolbar**
  (显示评论/问题手面板顶部控制条), **Main board/frame position** (主棋盘/界面位置), **Large win
  rates** (黑白胜率大字), **Always on top** (总在最前) and **Reset window positions** (重置界面位置);
  **View** keeps what the board and the graphs show, with **Show name in board**
  (棋盘下方显示黑白名字) and **Append candidate info to comment** (记录选点信息到评论中). **Show
  confirm dialog in creating new board** (显示清空棋盘提示对话框) and **Confirm before overwriting
  a file when saving** (显示覆盖文件提示对话框) are in **Settings**, together with this
  product's **Notice when an analysis limit is reached** (达到分析限制时提示), which turns the
  analysis limit notice back on (Java had no switch for it); **Starting position setup**
  (起始局面设置) is in **Edit** (编辑); and **Edit game info** (编辑棋局信息) and **Set board size**
  (设置棋盘大小) are in **Game** (棋局). While an engine game runs, only the engine list,
  **Restart current engine** and **Shut down engine** are disabled; the rest of the engine menu
  stays usable (Java disabled the whole menu).
- **File** (文件) > **New board** (新建) is a submenu of new records, a change from Java's single
  item: **Go game record** (围棋棋谱, 19 × 19), then a Gomoku record of each rule, 15 × 15:
  **Gomoku · Renju** (五子棋 · 有禁手), **Gomoku · Freestyle** (五子棋 · 无禁手), **Gomoku ·
  Standard** (五子棋 · 无禁手六不胜) and **Gomoku · Caro** (五子棋 · Caro), then **Other board
  size** (其他棋盘大小), which opens **Set board size**. The top toolbar's **New empty board**
  (新建空白棋盘) icon has an arrow beside it with the same list; the icon itself, the bottom bar's
  **Clear board** and `Ctrl+Home` still make an empty record of the open record's game
  type, Gomoku rule and size. Each new record asks first, as **New empty board** does, while the
  record has moves and **Show confirm dialog in creating new board** is on. Function search's
  **New board** entry locates the submenu.
- **Set board size** (`Ctrl+I`, the toolbar's **Goban** (棋盘), **Other board size**) starts with
  **Game type** (棋类): **Go** (围棋) or **Gomoku** (五子棋), the open record's chosen. **Go** keeps
  the sizes as before. **Gomoku** shows the four **Gomoku rule** (五子棋规则) choices, each with a
  line saying what wins or is forbidden, and the size, 15 to 20 lines (the open record's when it is
  one of those, else 15); another size keeps the dialog open with the field marked and `A Gomoku
  board has 15 to 20 lines.` under it. **Confirm** (确定) makes a new empty record of that game type,
  rule and size without asking, as **Set board size** always did; a Go size on a Go record changes
  the board size as before.
- On a Gomoku record the toolbar's **Rules** (规则), `Shift+D` and the engine menu's **Set engine
  rules (KataGo)** open the **Gomoku rule** panel instead of the KataGo rules panel; on a Go record
  they open the KataGo rules panel as before. The panel needs no engine. It lists the four rules,
  each with its line (**Freestyle** (无禁手): six or more in a row also wins; **Standard**
  (无禁手六不胜): only exactly five wins; **Renju** (有禁手): Black may not make a double three,
  double four or overline; **Caro**: a
  five blocked at both ends by the opponent does not win), the record's chosen; then **Draw bias**
  (和棋归属), the same value as the toolbar's; and a note that the game type and board size are
  chosen when the record is created. **OK** (确定) gives the record the chosen rule (saved with it as
  `RU`) and sets the draw bias; **Cancel** (取消) and the close box change nothing. There is no
  per-rule editing and no startup rule: the rule belongs to the record.
- The main window opens where it was when the program last closed, at that size, maximized if it
  was. As in Java, bounds that reach past the work area of the screen they overlap most (a window
  left partly off the screen, a screen taken away, a lower resolution or a larger scale) are moved
  onto it and cut to it where larger, so the window and its dialogs show whole; the first start's
  default size is fitted the same way. The floating boards, **Hawk Eye** (超级鹰眼) and the Yike web
  window, which also draw their own title bar, open fitted the same way, as do the windows a layout
  places. A window
  drawing its own title bar (the main window, **Online kifu** (在线棋谱), **AI Commentary** (AI 解说)
  and the Yike web window)
  that reaches past its screen's work area when a dialog opens over it is moved back onto it, as
  the dialog leaves that bar unusable until it closes (in Java the dialogs were windows of their
  own); maximized and full-screen windows stay as they are.
- On macOS the menus are in the system menu bar at the top of the screen, a change from Java,
  which keeps them inside the window. They have the same items in the same order, with check
  marks and enabled states kept current, after the application menu (**About LizzieYzy Next**
  (关于 LizzieYzy Next), **Services** (服务), **Hide LizzieYzy Next** (隐藏 LizzieYzy Next),
  **Hide Others** (隐藏其他), **Show All** (全部显示), **Quit LizzieYzy Next** (退出 LizzieYzy
  Next) `⌘Q`; **Quit LizzieYzy Next** saves and ends like the window's close button). **Edit**
  ends with the system's text editing items (**Undo** (撤销), **Redo** (重做), **Cut** (剪切),
  **Copy** (拷贝), **Paste** (粘贴), **Select All** (全选)), which text fields use.
  **Paste** (`Cmd+V`) follows focus. A text or number field in the main window or the separate
  tsumego panel receives text. On the board the same action pastes an SGF record; while editing
  a problem it first looks for a [problem picture](play-and-training.md). A modal dialog keeps
  the action within the dialog.
  Items macOS adds by itself (dictation and emoji at the end of **Edit**, Enter Full Screen at the
  end of **View** when the system's language gives its View menu that name) are in the language
  macOS uses for the program: the system's, or the one chosen for the program in System Settings.
  The window bar keeps the mark and the title. A system menu has no red items, tooltips or
  controls inside an item: **Move rank mark** (落子评价标记)'s **Set custom last moves**
  (显示最后多手) asks for its count in a dialog, as on Windows; **New game (Analyze mode)**
  (人机对局(分析模式))'s `?` is an item of its own after its item; an engine's state
  (● ready, ◐ loading, ○ otherwise) follows its name. Item names
  keep Java's key hints, such as **Save (Ctrl+S)** (保存(Ctrl+S)), but the system menu registers
  no shortcut for Java's items: the keys work as everywhere else. Java's items, **About
  LizzieYzy Next** and **Quit LizzieYzy Next** first close a menu or toolbar popup open in the
  window, and do nothing while a dialog is open; the text editing items still work in the
  dialog's text fields. `F10` opens the menus as a panel under the window bar's mark, with the
  keys above, and function search shows a menu item there. **Window** is also the system's Window
  menu: after its own items come **Minimize** (最小化), **Zoom** (缩放) and **Bring All to Front**
  (前置全部窗口), and macOS lists the program's windows there.
- The top and bottom toolbars are each one `Tab` stop: `Left`/`Right` and `Home`/`End` move along
  the bar, `Enter` or `Space` presses the focused button (a disabled one, such as **Pause** (暂停)
  outside a game, does nothing), and the other keys still reach the shortcuts. The bottom bar's
  step buttons are named after what they do (**Go to first move** (跳到第一手), **Previous ten
  moves** (向前十手), …). A click on a toolbar button does not take the focus, and a click on the
  board gives the arrow keys back to the moves.
- The **Tsumego analysis** (死活分析) panel is different: each of its controls is
  its own `Tab` stop, and `Enter` or `Space` presses the focused one; that holds for the **Local
  study** (局部研究) controls too, where greyed controls stay reachable and do nothing, except
  **Balance komi** (平衡贴目), which says why. Elsewhere `Space` starts and stops the analysis, and
  `Enter` finishes **Edit problem** (改题). In an open menu of its bottom row the arrow keys move
  and `Esc` closes it. See
  [Tsumego frame](play-and-training.md#tsumego-frame) and
  [Local study](play-and-training.md#local-study).
  The verification's button starts, stops, deepens or continues the search; its result, with the
  proved move to play when the side to play has one, stands on both pages, above the engine's
  suggestions on the first. **Review proof** (回看证明) opens the verified replies and terminal
  reasons. The ko threats and the search limit appear once a group is selected. While groups are
  being chosen on the board, `Esc` ends the choosing and keeps the selection.
- Dialogs keep their title and button row in place while the content between them scrolls. The
  close box in a dialog's title is reached by mouse or `Esc`, not by `Tab`. A dialog whose changes
  wait for **OK** has **OK** and **Cancel** (its close box cancels); one that applies
  changes at once or only informs has just **Close** (关闭). `Enter` chooses the main button and
  `Esc` cancels or closes. The affirmative button comes first on Windows and last on macOS; on
  Linux GTK's `gtk-alternative-button-order` decides (off, as on GNOME, puts **Cancel** first;
  KDE turns it on), and message boxes follow the same order and have the close box too. Unlike
  Java, a message that only informs closes with **Close** (Java **OK**), **Use remote engine**
  (关于远程引擎) closes with **Close** (Java **Exit** (退出) / **OK**), and **Remote engine
  settings** (远程引擎设置), **Deep analysis settings** (精析设置), **Deep analyze move range**
  (局部精析), **Move number** (设置显示手数) and **KataGo Distributed Training Settings**
  (KataGo分布式跑谱设置) have a **Cancel** that discards the edits. A dialog opens with the focus on
  its first control, or on the chosen option when that control is a group of choices.
- A dialog acts on the record it was opened on. When another record is opened while a dialog is
  still up, confirming the dialog changes nothing in the new record and the dialog closes
  without a message: **Edit game info**, **Set board size**, the KataGo rules panel and the
  **Gomoku rule** panel, the dialogs that start a game, an
  engine game, a coach game or an analysis, a comment being edited, a board context menu and
  the toolbar's komi and draw bias fields all behave this way. The same holds for what was
  asked on one record and carried out later: a save slot's new or overwriting save behind its
  confirmation, a whole-game analysis start, a reanalysis from the analysis settings (the
  settings themselves are still saved), an AI commentary or strength estimate start, and the
  rules step of the first-use guide, which then only saves its rules as the startup rules. A
  click, key or toolbar button used in the moment a newly opened record is not yet on screen is
  not applied to that record either; input that follows this window's own **Clear board** or
  new record goes to the new board. Without a change of record everything works as before.
  The dialogs of LizzieYzy Next (Java) are modal and share one thread with the record, so the case does not
  arise there.

## Main window

- The main window's title shows the game in the middle and Black's win rate, score lead and
  visits at its right end: those of the current position, or of the previous position while the
  current one has no analysis yet (the figures then belong to the move before). Then comes the
  foreground engine, with its search speed
  (`visits/s`) while it analyses; hovering those values names each of them. The speed
  is measured once a second against the visits the same engine process added on the shown
  position since it last began searching that position. It goes at once when the analysis is
  paused, the position has no analysis, or another engine process (also a restart of the same
  engine) takes over, and whenever the engine begins searching the position again: its analysis
  is cleared or recomputed (**Refresh** (刷新)), the komi, the engine rules or a search parameter
  such as **Breadth** (广度) or **PDA** (激进度) changes, or a paused analysis resumes — even when
  the new search at once reports as many visits as before. It comes back with the new search's
  first measure, a few seconds later; Java kept the previous speed for up to 5 seconds on a
  position without analysis and measured across a cleared analysis, a new search or an engine
  switch.
  The players read `[B] X vs [W] Y`, with the result after them as `(Result:B+R)`; a missing
  name leaves its place empty (`[B] X vs [W]`).
  In the window bar the title is always one line beside the menus, and the bar keeps its height
  however long the title is. The game (players, result, file name) is centred on the window, the
  file name in a quieter color; a file name that only repeats both players besides digits,
  punctuation and "vs" (the `[Black]vs[White]<number>.sgf` names of Fox records) is not shown
  there. When the bar runs out of room it gives it up in this order: the analysis figures, from
  the last; the file name, which ends in "…" and is left out once only a stub of it would show;
  then the two players (`[B] name`, `vs [W] name`), which share the room the result leaves (a
  side needing less than half keeps all of it) and end in "…"; the result, always whole when
  shown, goes once a player would get less than five characters' room; with too little room
  even then (as at the smallest window, 520 wide), the bar shows no game, the menus coming first.
  Whenever the bar leaves part of the title out, hovering it shows the whole title (over the
  figures, with their names on the next line), and the system title shown by the taskbar or
  window list is always complete (but for a name over the limit described below), its parts
  one space apart. Pressing the figures moves the window like the rest of the title.
- <a id="main-window-wording"></a>Main window wording follows the newer LizzieYzy Next (Java) release (next-2026-11-19.1) in five
  places; the reference commit wrote them differently:
  - the lead under the win-rate bar reads `Black leads by 7.3` / `White leads by 7.3`, and `Even`
    when the lead rounds to 0.0 (was `Lead:-7.3`; with **Excluding komi** (盘面目数差) it reads
    `Board lead:` and the number);
  - the previous move beside it reads `Previous move(#3) -0.3% -1.9pts`: its rank among the
    candidates when it was one, the win-rate change, then the score change when the analysis has
    one. A change that rounds to 0.0 reads `0.0` without a sign and is not drawn in the loss
    colour (was named after the last move rather than the previous move, with `-0.0` for such a
    change). That release draws the whole previous
    move larger, green or red by its score change (by the win-rate change without one); here
    each figure keeps the panel's size and a figure below zero takes the loss colour;
  - the actual move's win-rate and score cells in both candidate lists read `99.2 ↓0.1`, the
    value first and its change from the best candidate after the arrow, left out when it rounds
    to 0.0 (was `↓-0.1(99.2)`); the row's loss colour is the same as before;
  - the title's players read `[B] X vs [W] Y (Result:B+R)` (was `[B]X vs[W]Y(Result:B+R)`);
  - the game panel's **Komi** (贴目) drops trailing zeros: `7`, `7.5`, `6.25`, `0` (was `7.0`), and
    is always written in plain digits, so a very small komi reads `0.0000001`, as in Java
    `InfoPanelText.komi`. Only the figure shown there changes: the game info dialog, the toolbar
    field, the score result and saved records keep the komi as before.
- The board shows setup stones, moves, passes, captures, comments, SGF markup (TR/SQ/CR/MA/LB),
  next-move rings, player names, the sub board, the variation tree and the empty winrate graph.
- <a id="main-window-status"></a>The status lines name the engine on a line of its own. Under it
  stand its search speed (`visits/s`) while it analyses and, at the right, its state:
  `Auto-analyzing` while a record's quick analysis runs, `Analyzing` or `Paused` otherwise. The
  last line tells what `Space` does now (`Space: pause` / `Space: resume`; nothing while the quick
  analysis runs) and has the existing hint, on two lines where they do not fit side by side. Their
  area is one line higher than in Java, more at a larger interface font size. In a
  low window the lines move closer together, then get smaller (not under 9 px), and a hint line
  that still has no room is left out; the name, the speed and the state always have their two
  lines. In a narrow column the speed and the state get smaller, then the state leaves only its
  dot, then the speed loses its unit. In the captures panel the engine dot moves to the
  **Komi** row with the side to move after it (`Black to play` / `White to play`); the dot, the
  side to move and the komi are centred together, moved aside only as far as needed to clear
  either side's **Accuracy** (吻合度) score, and the rules caption above them is centred on its
  own. Where the row has no room for them between the two
  scores, the panel is as before (the dot before the rules caption) and the side to move is left
  out. The win-rate
  bar's two percentages follow
  their side's name (`B 34.7%` / `W 65.3%`; the percentages alone when the section is too
  narrow for the names). Narrower still (the left column of a window about
  800 wide and taller than 700, or near the 520 minimum), the percentages alone stand Black's
  above White's where the section's height allows, or both get smaller (not under 9 px); where
  neither fits they are left out, the bar alone shows the split and the win-rate graph shows
  the current move's readout on its axis strip instead. On the win-rate graph, a row with no
  room for both scale labels keeps the win rate's and drops the score lead's, and has none
  where the win rate's does not fit either.
  A portrait window, where the board leaves the left column no width, shows no panels there.
  Differences from Java: Java draws the engine, its state and the keys (`Space: pause` /
  `Space: resume`, then a hint to hold `X` for the keys until the user has once held `X` for over
  two seconds) as one line on a dark translucent band at the bottom left of the window (Java
  `StatusOverlay.draw`); here they stay in the status lines above, and the `X` hint is the
  existing `Hold X to view shortcuts` line, which does not go away.
  Java keeps the engine dot between the two stones and writes the side to move after it there
  (Java `InfoPanelText.drawStatusAndTurn`); here the pair moves to the **Komi** row or the side
  to move is left out, as above. Java writes both names on the win-rate bar however narrow the
  section is; here a narrow section fits or leaves them out as above.
- On a Gomoku record (Caro included) the game panel leaves out what Gomoku does not have. The
  two stones have no capture counts beside them; a side's **Accuracy** score still stands under
  its stone once it has one; and the **Komi** place holds the **Draw bias**, written as the
  toolbar's mark writes it: `Even` at 0, otherwise the favoured side's stone and its share of a
  draw (the white stone and `65%` at +3). It follows the toolbar's value at once, and a `KM`
  the file carries is not shown. A new, an opened and a played Gomoku record all show it this
  way; where the panel has no room for its second row (as at the smallest window) the draw bias
  is left out with it, as the komi is on a Go record. Go records are unchanged. LizzieYzy Next (Java)
  has no Gomoku records and always draws captures and komi.
- The players' names in the title are limited to 1000 UTF-16 units each: a longer name is cut
  at a character boundary within the limit (a letter keeps its marks, an emoji stays whole)
  and ends in `…`, the rule the names under the board already follow. Only a first character
  that alone exceeds the limit, such as a letter carrying hundreds of thousands of combining
  marks, is cut inside itself at the limit, between code points and never inside a surrogate
  pair. The window bar, its hover text and the system title show the same shortened name, so
  a record with such a name opens without the window stalling
  for seconds. The record itself and **Edit game info** keep the whole name. LizzieYzy Next (Java) puts
  the whole name in the title.

## Settings, help and function search

- Settings available now: reading komi from SGF records, stone sounds on/off, the UI language
  (zh-CN, zh-TW, en, ja, ko, th; applied after a restart, like Java, and the restart prompt is
  already in the chosen language, for **Follow system** (跟随系统) the one the system locale
  gives; the Thai texts this client adds to Java's are machine translations no Thai speaker has
  reviewed yet), and the editing toggles (**Enable double click finding move** (启用双击找子),
  **Enable drag stone** (启用拖动棋子), **Enable click stone review** (启用点击棋子回看), **Show
  placement rectangle** (显示落子矩形), **Show confirm dialog in creating new board** and **Markup
  Tools** (标记工具)). A setting that cannot
  be saved is reported in the interface language, with the system's reason on its own line, and
  left unchanged.
- **Config** (综合设置) > **Play & Controls** (对局与操作) includes **Stone sounds** (落子声), a group
  this client adds: **Play sound** (播放落子声) is the same setting as the **Settings** menu item;
  **Volume** (音量) applies to all three stone sounds (100% by default: the files as Java plays
  them); **Move** (普通落子), **Capture** (提子) and **Capture of 3 or more stones** (提三子及以上)
  each show `Default sound` or the name of the file that plays instead, with **Preview** (试听),
  **Choose file** (选择文件) and **Reset** (恢复默认). A chosen file is used only if it is a WAV or
  MP3 file of at most 4 MB that the system's web view can play and that lasts at most 3 seconds;
  otherwise the row says why it was not used and the sound stays as it was. Whether a file plays
  is checked on the system it is chosen on, and again with **Apply** (确定): a file that changed in
  between and no longer qualifies keeps the dialog open with the reason in its row. Like the rest
  of **Config**, the changes apply with **Apply**; **Preview** plays the unsaved choice
  at the unsaved volume. An imported file
  that later cannot be played shows `<name>: can't be played, using the default sound`, and the
  program's own sound plays instead. Java has no such setting: it plays its three files at full
  volume.
- Immediately below **Stone sounds**, **Byoyomi sounds** (读秒声) configures the countdown sounds
  played during the last 10 seconds (`9` down to `0`) of byoyomi against an engine, independent of
  **Stone sounds**: **Play byoyomi sounds** (播放读秒声) turns them on or off (on by default,
  separate from **Play sound** in the **Settings** menu), **Volume** (0–100%, 100% by default) sets
  their loudness, and **Replacement mode** (替换方式) switches between **Single sound for all 10
  seconds** (统一读秒声) and **Per-second sounds** (逐秒自定义). Both modes keep their chosen files
  when switching; only the active mode plays. In single-sound mode, one **Byoyomi sound** (读秒声) slot
  replaces all 10 seconds, and **Preview** on the default state plays the last three descending
  built-in tones (`2`, `1`, `0`). In per-second mode, **Import by second** (按秒替换) offers
  **Choose files** (批量选择文件) — matching each file name's sole or trailing digit `0`–`9` to the
  corresponding slot, skipping unmatched, invalid or conflicting names with a summary — and **Reset
  all** (全部恢复默认), followed by ten rows from **9 s left** (剩余 9 秒) down to **0 s left**
  (剩余 0 秒), each falling back directly to its built-in tone when unset or unplayable. Custom
  files follow the same WAV/MP3, 4 MB and 3-second checks as **Stone sounds**; playback uses its own
  single channel independent of stone sounds so each new second interrupts any previous countdown
  sound still playing, and turning the switch off stops playback immediately.
- **Help** > **Diagnostics and Logs** (诊断与日志) shows this client's logs, opens the log
  folder and exports a diagnostics zip. **Diagnostic recording** (诊断记录) and its four modules
  (**Engine**, **GTP Summary** (GTP 摘要), **ReadBoard/Yike** (读盘/弈客), **Network/Remote**
  (网络/远程)) take effect on **Apply** (应用) without a restart and are saved (config `logging`,
  all on by default). Daily summaries go to `logs/journal-v1/daily.*.jsonl`. Network entries
  give the operation, result and elapsed time. With network recording off, a failed request
  still leaves its error category.
  **Full Logs** (完整日志) is a session, not a setting: after a confirmation
  it writes the chosen scopes (**Engine/GTP** (引擎/GTP), **ReadBoard/Yike** or
  **Network/WebSocket** (网络/WebSocket); none chosen means all) to `engine.*.jsonl`,
  `board.*.jsonl` or `network.*.jsonl` in the same folder until you stop it here or with **Help** >
  **Stop Full Logs** (停止完整日志). The scope choice is saved for
  the next session; while one runs its scopes are locked, and a restart never resumes it.
  Daily and full logs roll over at 10 MiB or on a new day. Each keeps up to seven days and
  100 MiB of compressed archives (`.jsonl.gz`) separately. A `gap` indicates lost records;
  the last segment of an interrupted run may be incomplete.

  On Windows, **ReadBoard** shows the settings and storage status the tool last confirmed.
  A switch shows what you requested. If the tool hasn’t replied, its status is unknown.
  The tool starts with the **ReadBoard/Yike** daily setting and follows changes to it.
  Its own **Full Logs** switch is independent and starts off each time. On macOS and Linux, the
  simplified tool provides no internal logs or screenshots. The desktop app can still
  record when it receives a board and what it does with it.

  On Windows, a compatible ReadBoard asks once whether to save images of the selected
  area on this device. Closing the question leaves saving off. Sync works either way.
  Under **Board screenshots** (棋盘截图), you can grant or revoke permission independently
  of logging. Pop-ups, account details and chats covering the board may be visible.
  ReadBoard saves key images around changes, failures and automatic moves, plus an
  occasional check while the position is unchanged. You can save every changed image
  for the current sync. Changing limits keeps that choice for the same sync.
  Stopping sync or restarting ReadBoard ends that extra sampling.

  The initial limits are 2048 MiB (2 GiB) and seven days. Saving new limits can remove
  older images immediately. ReadBoard removes the oldest groups first when either limit
  is reached. Check the actual time range, gaps and storage status before relying on
  history. Low disk space pauses saving. Revoking permission discards pending images
  without waiting for a log export or cleanup to finish. It cancels earlier requests
  to enable saving that are still queued. You can revoke permission as soon as
  you request it, even while the app is saving the choice. Wait for the other
  controls to become available before changing limits or clearing screenshots.
  Existing images still age out.
  If the app cannot save your decision, revoke permission
  again before restarting. Otherwise saving may resume. **Clear screenshots** (清空截图) deletes managed images
  and pauses saving. Permission stays unchanged, so if allowed, saving can resume
  manually or next time ReadBoard starts. If ReadBoard stops replying, close it to
  ensure saving stops.

  Under **Export period (local time)** (导出时段（本地时间）), check the first and last
  available times for daily and full logs. A span can have gaps. Enter the time of the
  incident as `YYYY-MM-DD HH:mm:ss`. The start is included and the end is excluded;
  you can span midnight and app restarts. If the clock goes back and an hour repeats,
  include the UTC offset shown after the time. For example, in New York on the day
  daylight saving time ends, `01:10:00-04:00` comes before `01:10:00-05:00`. A time
  skipped when the clock goes forward is invalid.

  The list describes all files. Below the time fields, check the matching count and
  warnings for your selection before choosing **Export package** (导出诊断包).
  Some damaged or unreadable files may overlap the period even if no matching line
  could be read. If the app cannot tell which clock a run used, both the preview
  and the ZIP flag a possible gap even if the filename dates it after the period.
  If writes are still pending, refresh to check again. Older records
  and ReadBoard logs use the time at startup plus elapsed time. They cannot recover
  past clock changes. When a detected clock change makes a helper event's inclusion
  uncertain, the ZIP reports an omission instead of including that event.

  Share the ZIP rather than the log folder. By default it contains daily and crash summaries
  in `events.jsonl` and, when available, linked ReadBoard summaries in `helper.jsonl`.
  **Include protocol details this time** (仅本次附加协议细节) adds events and counts from
  Full Logs for one save attempt. It resets even if you cancel. The ZIP leaves out raw
  messages, original log files, game records and settings files. Follow sequence
  numbers within each program’s run. In `manifest.json`, `runOrder` lists desktop runs
  by journal registration, so restarting after a clock change preserves their order.
  `clockOrderedRuns` identifies exceptions: runs without registration evidence (such as
  older logs) appear first, and simultaneous registrations can tie. Their recorded clocks
  break ties but cannot prove startup order. Each group in `helperRuns` represents one
  ReadBoard run, sorted only by its recorded startup clock. A clock change can reverse
  that order. Find the pair of desktop run number and connection
  number in a group to identify the helper clock, even across reconnects. These lists
  do not show how overlapping runs interleave. Elapsed times start separately in each
  program; do not subtract them across clocks. The manifest notes gaps and identifies
  the app and platform that exported the ZIP (including the Windows build and update
  level on Windows).

  On Windows, saving screenshots locally does not add them to the ZIP. Choose
  **Preview screenshots** (预览截图) to review the selected period, including earlier runs.
  Check for private details such as chat messages. Turn **Include this screenshot**
  (附加这张截图) on or off for each image. Only checked images go into this export,
  independently of protocol details. Changing either time clears the image selection.
  In a long review, **First** (第一张) and **Last** (最后一张) jump to the ends of the
  period. You can review all available images and attach up to 65,536 per ZIP.
  Export larger selections in batches. Missing or damaged images may leave gaps;
  when ReadBoard discovers damage later, the original time may be unknown.
  Cancelling or attempting a save resets both options. If a selected screenshot changes
  or becomes unavailable, the export stops. Preview again and check the save location.

  `screenshots` in the manifest lists each attached PNG, its frame and elapsed time,
  a source number local to this ZIP and, when known, the desktop run and connection
  in `host`. A screenshot records what the helper saw, not whether the desktop applied it.
  **Clear previous text logs** (清除以往文字记录) permanently removes daily, crash and full
  logs from earlier runs in the managed journals, including ReadBoard’s. It keeps this run’s
  records, images and older files. ReadBoard also writes compatibility logs (`app.log`,
  `trace.log`, `crash.log` and their archives). Those stay on disk too.
  Close other instances and ReadBoard first. The app skips logs that
  may still be in use or whose runs it did not find at startup. If logs were skipped,
  restart after closing those programs and try again.
- **Help > Clear all personal data** clears the recent-record list and the **Recent searches** (近期搜索)
  of **Fox kifu** (野狐棋谱) and **OGS game records** (OGS棋谱); **Window > Reset window positions**
  resets the saved window placement and last folder and turns the overwrite
  prompt back on. Folders a Java settings import brings over afterwards, in one import or
  several, are kept for the next start; the reset placement does not come back.
- **Search features** (搜索功能) (the top toolbar button, or `Ctrl+K`, `⌘K` on macOS, with no
  other modifier) opens a search bar centred across the window, a fifth of the way down (Java
  centres it vertically, which left the results only the lower half); it is refused while a
  text field has the focus (the key stays with the field and its input method) and while a
  dialog, menu or context menu is open.
  The bar stays in place and the results unfold below it: typing searches the Java function
  catalog in every interface language, pinyin and aliases included; **Browse features**
  (浏览功能), `Up` or `Down` with an empty query lists the whole catalog, which the category box
  narrows. A typed query lists its best 50 results and counts all of them. Each result shows its
  title and Java path; the selected one adds what it does, its shortcut, a prerequisite note
  and, when it cannot be used now, why. A click selects, a double click or **Open** (打开) or
  `Enter` (acted on when released, never while the input method is composing or on the key that
  commits its text) opens it, and `Esc` or **Cancel** closes the bar and gives the focus back to
  the control that had it, unless another control was chosen meanwhile. Opening a result does
  what the Java search does: a setting opens **Config** at its section and focuses its
  row (2.4 s gold outline) without changing it; a navigation or setting entry on a menu or
  toolbar opens its menu path or shows its toolbar and focuses that control with the gold
  outline, without running it (a markup button also shows the **Markup Tools** buttons for this
  session, as Java does, without changing the saved **Markup Tools** choice; `Space` then clicks
  a focused toolbar control); a **Sync** (同步) popup item opens the **Sync** popup with the item
  selected, also while **Sync** is switched off or sits in **More** (更多); a board context entry
  explains where to right-click and returns to the board; an action or window entry runs, as
  clicking its menu item or button does (**Previous move** (上一手) takes back a move during a
  game like the bottom bar's `<`). Of the two board synchronization tools, the **Sync** menu and
  popup and the search show only this platform's: **Board synchronization tool** (棋盘同步工具) on
  Windows, **Board synchronization tool(Simplified)** (棋盘同步工具(简易版)) on macOS and Linux;
  `Alt+O` opens that one in the main window and in **Independent main board** (浮动主棋盘). See
  [board synchronization](online-and-sync.md#board-synchronization).
  Some settings that live in a dialog or another window are found too, and opening one shows
  its window with the focus and the gold outline on that control, without changing that control:
  **Opening breadth** (开局广度) and **Opening aggressiveness** (开局激进度) open **Engine game**
  (引擎对局) at their row (only for an analysis-mode match; not while an engine match is playing
  or paused, nor while a game against the engine or an **AI Coach** (AI 陪练) session is on, since
  opening **Engine game** would end it). Opening **Engine game** this way does what opening it
  always does: one engine chosen for both Black and White is kept, but when the two boxes would
  show the same engine without such a choice (none was made yet, a chosen engine was removed or
  cannot play this record) and another engine can play, White moves to the next one in the list
  (the last other one when Black's is the last), and that choice is saved. **Phases** (分阶段) opens
  **Strength estimate** (棋力评估) at that page, on its first divider, once the game can be estimated;
  before that **Strength estimate** opens at the page that says what to do first (play more
  moves, analyse the game, or prepare the human-style model), and the entry does not count as
  opened; **Training mode** (训练方式) opens the **AI Coach** setup at that choice (not during an
  **AI Coach** game, nor while another game or an engine match keeps **AI Coach** from starting);
  **After opening a game, this window** (打开棋谱后此窗口) opens the **Fox kifu**, **Tencent kifu**
  (腾讯棋谱) or **OGS game records** window at that choice, and counts as opened only once
  the window has put the focus on it; when that has not happened within 10 seconds (for example
  because the window never came up), or a newer request for it took its place, function search
  says the entry is no longer available (`The original feature entry is no longer available.`).
  While the **OGS game records** window is searching or downloading, its
  **After opening a game, this window** is disabled, so the OGS entry is marked **Unavailable** (不可用),
  with that reason, until the search or download ends. **Win rates beside names** (姓名旁胜率)
  shows or hides the win rates beside the player names, as clicking the names does, and can be
  used only while the names show under the board.
  Entries this client does not provide yet, or that the current state refuses (no engine, no
  KataGo, no edit to restore, a whole-game analysis running, switching, restarting or closing
  engines during an engine game, …), are marked **Unavailable** with their
  reason and cannot be opened. `Ctrl+K` from the **Independent main board** window
  gives the main window the keyboard for the bar; `Esc` or **Cancel** then gives the keyboard
  back to the **Independent main board** window. While the bar or
  any other dialog is open, the workbench shortcuts and the floating
  boards' mouse input are inactive. Below a 900 px wide window the toolbar button shows its
  icon only.
- **Quick links** (快速启动) (shown in the menu bar while **Config** > **Show quick links**
  (显示快速启动) is on; off by default): one item per saved outside program, by name,
  then **Settings**. Choosing a program starts its command at once, without asking or
  waiting; the command is split and its relative paths and working directory are resolved like
  an engine command. A program that cannot be started shows `Failed to run!`.
  **Settings** opens **Quick links settings** (快速启动设置): click a row of the 30-row table to edit
  it (a row past the list adds a program), or move to it with `Up`/`Down`, `Home`/`End` in the
  table (one Tab stop); until a row is chosen the form and **Save** (保存) are off and the heading
  says to choose one. Type **Name** (名称) and **Command** (命令行) or pick a file with
  **Generate** (自动生成) (on Windows only `.jar`, `.exe`, `.bat`), and **Save**; **Delete** (删除)
  removes it, **Up** (上移) / **Down** (下移) / **First** (置顶) reorder. Every change is saved at
  once, empty commands are dropped, and nothing is started while editing, importing or starting
  the app.
  **Generate** names the entry after the picked file and writes its path as the command, in quotes
  when the path holds a space or a quote character, so the picked file is the program that
  starts. Unlike Java, which always writes the bare path: there the command is split at the
  space and the picked program does not start (usually `Failed to run!`) until the quotes are
  typed by hand. Any other path is written bare, as in Java. A path holding both `"` and `'` is
  written as it is and needs its quoting typed by hand. Commands typed by hand or imported are
  split as before.
- **Help** > **About** (关于) opens **Config** at **About** (also reachable from its navigation
  and function search): the product name, the running version (the same as in the window
  title), a note that this client is migrated from LizzieYzy Next (Java), and **Project home**
  (项目主页) / **Downloads** (发布下载) / **Report an issue** (问题反馈) buttons that open this
  project's GitHub repository, Releases and Issues pages in the system browser. Java's feature
  cards, QQ group and update-check button are not shown.
- **Initialization settings** (初始化设置) is the first-use guide: a stepped dialog over the main
  window in the frame of **Engine settings** (step list, page, footer). It opens by itself after
  the main window shows when this client has no settings yet, and goes on at the step reached
  after a restart or a crash until it is finished.
  Steps: **Start** (开始) (the language, and whether the settings come from LizzieYzy Next (Java) or
  start fresh), **Import settings** (导入设置) (the [LizzieYzy Next (Java) import](settings-and-data.md#importing-lizzieyzy-next-java-settings), shown only when importing: what comes over by kind
  with a short summary, **Needs attention** (需要留意), then the questions to answer — each engine
  with a password or key, the other remembered credentials, the program folder, replacements,
  the saved games — with the engine table folded under **Engine details** (引擎明细); the report
  after the import is the Help dialog's; the page also shows the [engines and games folder](settings-and-data.md#location-of-the-engines-and-games-folder)
  the engine files are copied to, after the import only with a link to **Location** (存放位置)), **Engine** (the
  engines there are, the default one being the one **Load at startup** (程序启动时自动加载) >
  **Default engine** (默认引擎) loads; each tagged as starting correctly, failed to start or not
  checked, the last for one this
  session never started — remote engines are not started to find out — and the commands shown
  with their credentials masked; when the engines and games folder has a package none of them
  runs and a weight for it, also **Use an engine package already in the folder**
  (使用文件夹里已有的引擎包), which adds an engine beside them, while **Keep using the current
  engines** (继续使用现有的引擎) is chosen at first; or this computer and the ways to get one: download the
  recommended package and weight, an engine package already in the engines and games folder (shown
  when there is one: **Next** (下一步) asks for a weight, checks that the engine starts and then asks as
  **Use this setup** (使用此配置) does, without a download), an existing KataGo, a downloaded package, or
  later; while this
  computer is still being detected an existing KataGo is proposed, and the download once its
  recommendation arrives, unless the user chose a way), **Rules** (KataGo's startup rules;
  while they are unset and no import brought them, preselected by the interface language:
  Chinese **Chinese 2002** (中国规则 2002), Japanese and Korean **Japanese** (日本规则), others
  none), **Interface theme** (界面主题) and **Board and stones** (棋盘与棋子) (applied as they
  change, with a live preview; Black's and White's own pictures each on its own row, **Other
  image** (其他图片) showing them while chosen, as **Settings > Theme**),
  **Winrate graph** (胜率图) (the **Winrate graph settings** (胜率图设置) items and the **Winrate
  (score) perspective** (胜率(目数)视角), with a sample graph and its legend; **Imported** (已导入) marks the
  rows the import took over — after a restart midway what it took over is no longer known, so
  nothing is marked), **Analysis habits** (分析习惯) (the rows of Java's quick settings form
  other than the language) and **Finish** (完成) (what each step left set and where to change it
  later; a stored time limit of 0 reads as 9999 minutes). Each other page saves with its main
  button, which Enter in a field also presses; **Back** (上一步) keeps the values entered.
  **Engine** goes on only once **Confirm engine setup** (确认引擎配置) applied the engine entry
  (**Cancel** in either question keeps the page) or with **Set up later** (以后再设置). A
  language change asks, in the new language, to restart now; the restart ends the program as
  **Exit** does (running saves, the exit automatic save and the window placement are written
  first) and comes back to the step it was made on. The download runs in the background (closing
  the guide does not stop it): the weight, then the package, whose check as it is installed
  already has the weight for the CUDA probe a driver may need (a package not checked with it is
  checked again with the weight); the engine is then added and started without **Confirm engine
  setup**. It becomes the default only if there was no usable entry. The guide's footer shows the download's source, its recent
  speed and the time left as on **Engine settings** (see [Engines](engines.md)). A failure is
  shown on **Finish** and in **Engine settings** and is not retried; when no address delivered a
  file that comes from GitHub, **Engine** offers **Change download source** (修改下载源) beside **Download the recommended
  engine and weight** (下载推荐的引擎和权重), which opens **Config > Advanced** at **Download
  source** (下载源) above the guide. **Import settings** and **Engine** show where the engines and
  games folder is and the free space of its disk. While the folder is empty, **Change location**
  (更换位置) and **Use existing folder** (选用已有文件夹) work there as in **Engine settings** >
  **Location**; the import preview, the packages and the free space follow at once. The new preview
  keeps what was chosen for the same LizzieYzy Next (Java) folder, except the confirmation to
  replace something; another folder starts with the default choices.
  A folder with content is only shown, with a link to **Location**; the portable program's is
  always only shown. While the location changes the guide stays on its page; while it changes or the folder
  cannot be used, nothing is imported or downloaded and the page says why. Engines added in
  **Engine settings** after the download are listed on **Engine**
  with their state. While the guide is in progress no engine starts by itself: not after its
  import (**Engine** shows the imported engines as not checked) nor when the program starts
  midway (a language restart, a quit); only the user's own choices on **Engine** start one (the
  finished download, **Confirm engine setup** with **Switch to this engine now** (立即切换引擎)).
  Finishing, skipping or closing the guide then starts the startup engine once, as a program
  start does, unless one runs already. **Skip setup** (跳过引导), the close box and Escape ask
  first and end the guide; what was saved stays. **Rules** applies the rules as the rules
  panel's **Apply** when a KataGo is ready and goes on once KataGo reads them back; a
  refusal, no answer within 10 seconds or a replaced engine keeps the page with the reason, and
  **Next** tries again. Without a ready KataGo it saves them, and the engine takes them
  as it starts. Tab and Shift+Tab stay in the guide; the focus starts on the page's first
  control.
- **Settings > Initialization settings** opens the guide again from **Engine**, every step free
  and showing the current settings, with the language at the top of **Interface theme** (a
  language change there reopens the guide at **Interface theme** once after the restart, leaving
  it finished); **Close** ends it at once. **Analysis habits** keeps Java's form rules: **Load
  defaults** (加载默认设置) changes only that page (an empty **Visits** (计算量) field keeps the
  saved visit limit); a field that is not a whole number is marked with its reason under it and
  keeps the page (a time or visit field whose switch is off is not checked; an edit clears the
  mark); a time limit of 0 or less entered, even a 0 cleared and typed again, is saved as 9999
  minutes as in Java (a saved 0 whose field is left untouched stays 0), and negative candidate /
  variation limits as 0 (no limit). **Winrate graph**'s range field likewise needs a number.
  While a mode refuses one of the rows (for example the analysis limits while **Fox AI direct
  connection** (野狐 AI 直连) holds the engine), the page shows that mode's notice and saves
  nothing. Java's interface style row (Swing look and feel) has no counterpart here.

## Board display and panels

- Board display (**View** menu, keys, bottom bar and the top **Candidate** (选点) **B** / **W**
  (黑 / 白) boxes, Java defaults; the settings are saved and taken over by the LizzieYzy Next (Java)
  import):
  - **Coordinates** (坐标) (`C`): a smaller board margin when off; **Coordinate format** (坐标格式)
    (**Config > Play & Controls**): normal, with I, **Fox Style** (野狐风格)
    (with I, rows from the top) or numbers from the top / bottom; their size and weight are the
    theme's **Board coordinates** (棋盘坐标) (**Theme** (主题外观), below). **Show name in board**
    puts the player names under the board; a name longer than its half of the board ends in "…"
    after whole characters.
  - Clicking the player names under the board (on the main board or **Independent main board**)
    shows both sides' live win rates beside them, Black's left of the stones and White's right of
    them, to one decimal and adding up to 100 (the statistics bar's reading: the current
    position's analysis, else the one or two positions before it); "--" for both while none of
    them has been analysed. Another click hides them; the click also works during **AI Coach**,
    as in Java. Hidden by default, remembered for the next start, and taken over from LizzieYzy
    Next (Java) (`show-name-winrates`). In **Double engine mode** (双引擎模式) the right board's names show
    the same win rates and follow them as they change.
    While they show, the names give up the room of
    the widest reading ("100.0%") and are cut with "…" sooner, so a changing win rate never moves
    them. A click that falls on an intersection stays a board click, and a right click on the
    names does what it did. Unlike Java, whose names shifted with the width of the win rate,
    each win rate sits next to the stones and the names stay put.
  - **Move number** (手数): **None** (不显示) / last 1, 5, 10 / **All** (全部) / **Custom** (自定义),
    **Always start from 1** (总是从1开始显示), **From 1 in branch** (分支内从1开始显示) or continuing
    the total, **Show all move numbers in branch** (分支内总是显示所有手数) (`Ctrl+M`), **Show move
    number on variation pane** (显示分支面板上的手数); `M` and the bottom bar cycle **All** → **Last
    one** (最后1手) → **None**. Numbers are worked out by the core: a branch starts at 1 only if it
    was played (or the record was opened) while **From 1 in branch** was on, an SGF `MN`
    renumbers, captured stones lose their number, setup stones take none.
  - **Move rank mark** (`Alt+M`, toolbar button with its popup): marks of the last move, the last
    n or all moves, judged by score, win rate, both or automatically, from the analysis of the
    positions before and after each move; a move without that analysis gets no mark. They show
    while move numbers are off. **Not show rank mark on origin board(Board synchronization
    tool)** (原棋盘不显示评价标记(棋盘同步时)) hides them on the **Board synchronization tool**
    float board only.
  - **Candidates info** (选点信息): win rate / visits / score rows and their order (**Custom display
    order** (自定义顺序), with Java's preview), score as difference, order badges, red maxima,
    white text for White, no refresh under the mouse, the variation on hover (`Shift+F`), delayed
    candidates, replay interval (`R` replays the hovered variation step by step); `F` hides the
    candidates, holding `Z` hides them until released.
  - **Config** > **Engine & Analysis** (引擎与分析): blue ring on the best candidate, colour
    concentration, White's text and badges in white, circles for candidates beyond the limit
    (otherwise those are left out, except one that just dropped out, for 3 s), the low-visit
    ratio, PV visits on the hovered variation (last move or every move, above a threshold; KataGo
    is asked for `pvVisits`) and removing captured stones in variations.
  - **Set Auto Play** (设置自动播放) (`Ctrl+A`, bottom bar **Auto play** (自动播放)): main board (one
    move every n seconds, or the best move), sub board (its variation one move every n ms) and
    branch replay on hover (with the whole variation first for n seconds). As in Java, the two
    best-move switches apply at once (**Cancel** does not undo them) and say so under their names;
    **Confirm** applies the rest.
  - **Next move hint** (下一手提示) (`J`: **Circle with winrate/score difference (not a candidate, or a
    candidate with few visits)** (圈+胜率/目数(此手非选点或选点计算量低时)) → **Simple circle** (仅显示圈) →
    **None**): the circle shows the
    record's next move with its result and a good / questionable / bad colour once both
    positions are analysed (minimum visits setting); hovering it shows that move followed by the
    next position's best variation.
  - **Show policy** (策略网络) (`T`) shows the candidates' priors (no hover variation meanwhile);
    **Show raw net** (纯网络) (`H`) asks the engine for its raw network
    (`kata-raw-nn`, or `heatmap` for Leela Zero) instead of analysing: the policy of every empty
    point and the raw win rate line; with KataGo a second `H` adds the ownership (**Display in raw
    net** (在纯网络中显示): five styles), a third returns to the analysis. A raw result is only
    shown for the position it was asked for.
  - **Sub board settings** (小棋盘设置): the sub board shows its own candidate's variation (click /
    right click / wheel, paused while the pointer rests on it with **Do not refresh the sub-board
    on hover** (小棋盘不跟随刷新)), the first-instinct (prior) or after-calculation (visits) heat
    map, or the stones only.
  - **Show move number on variation pane** writes the variation tree's move numbers in a column
    at the panel's left, one per row (every node of a row is the same move), the current node's
    row in bold; the column stays in place when the tree scrolls sideways or the whole-tree
    layout moves left. A change from Java, whose number beside every node ran into the next
    branch's nodes: the numbers count the record's moves, without **From 1 in branch** or an SGF
    `MN` renumbering (the board still follows them).
  - Two changes from Java: a pass inside a branch keeps the branch's count, and setup stones
    right after the root no longer start the count at 2; **Display in raw net** > **Display occupancy
    by transparent(small)** (以方块透明度表示占有率(小型)) has its own effect (Java
    read the KataGo-estimate setting there); **Set Auto Play**'s **Play best candidate**
    (落子最佳选点) shows its own setting (Java filled it from the other check box).
- Workbench panels (**Window > Panel**, Java shortcuts): **Sub board** (小棋盘) (`Alt+Z`),
  **Winrate graph** (`Alt+W`), **Comment/blunder panel** (评论/问题手面板) (`Alt+T`;
  disabled in **Double engine mode**; **Thinking mode** (思考模式) and **MultiView mode** (四方图模式)
  show it only in a panel arrangement), **Variation panel** (分支面板) (`Shift+G`), **Candidates list
  panel** (选点列表面板) (`Alt+G`), **Information panel** (信息面板) and **Status panel** (状态面板)
  show or hide their panels and are remembered; **Large sub board** (`Ctrl+F`) and **Large winrate
  graph** (`Ctrl+W`) use Java's enlarged layouts (the large win-rate graph hides the list and,
  with the variation tree shown, the sub board until it is left again), **Always on top**
  (`Ctrl+Z`) keeps the main window on top.
  On macOS `Command` also works for `Ctrl+W` / `Ctrl+F`; `Ctrl+Z` takes the Control key only, as in
  Java. The panels sit where Java's fixed in-frame layout puts them for
  each combination, until a panel arrangement says otherwise (**Window** > **Panel** > **Edit panel
  layout** (编辑面板布局), see
  [Panel arrangement](#panel-arrangement)). Dragging the board's left or right edge moves the board, dragging the
  comment's top edge changes its height (at least 68 px) and dragging the line between the
  variation tree and the list shares that column (the list keeps at least 36 px); a drag is
  saved when the button is released and `Esc` cancels it. A drag belongs to the layout it started
  in: switching layouts while the button is held (`Alt+1`–`Alt+9`, for example) ends it unsaved.
  Without an arrangement, where **Edit panel layout**
  is available, the line between any other two neighbouring panels of a column can be dragged
  too; doing so saves a panel arrangement (see [Panel arrangement](#panel-arrangement)). `[` / `]`
  (**Window > Main board/frame position**) move the board one eighth of the free width; **Panel** >
  **Restore default panel sizes** (恢复默认面板尺寸) restores the default sizes. In a small
  window or at a large interface font the list keeps each column wide enough for its header and
  figures and scrolls sideways, and the win-rate graph scales its readout down to fit its width
  instead of cutting it. Holding
  `X` shows Java's key list over the workbench until the key is released; moving over the board,
  the variation tree or the list returns the keyboard to the workbench unless a comment is being
  edited. **Toolbar** > **Top toolbar** (顶部工具栏) is **Separated** (独立显示) (the second
  toolbar row), **Combined in menu** (合并在菜单栏上) or **Invisible** (不显示) (no toolbar row, as
  in the fixed Java build). Its **Custom items** (自定义内容) items show or hide each group of the
  row, as in Java: **Combine/separate toolbar buttons** (独立/合并工具栏按钮) (off by default),
  **Basic buttons(Separated only)** (基本按钮(仅独立显示时)), **Play move tools** (落子工具),
  **Allow/avoid region tools** (强制计算工具), **Game controller** (对局控制), **PDA**, **Breadth**,
  **Candidate display controller** (选点显示控制), **Rule** (规则), **Parameter** (参数), **Goban**
  and **Save and load** (存档) (on by default), and **Max analyze per move(Time)(Seconds)**
  (单步分析限制(时间)(秒)), **Max analyze per move(Playout)** (单步分析限制(计算量)), **Max
  candidates** (候选点上限), **Candidate analysis controller** (选点分析控制) and **Candidate info
  controller** (选点信息控制) (off by default). Each choice is saved at once and taken over by the
  LizzieYzy Next (Java) import. **PDA** and **Breadth** are the same choices as the **Set engine
  parameters** window's **Set In Toolbar** (在工具栏中控制), need no engine to change and only
  show their group beside a KataGo engine in front. **Game controller** still follows the game
  state while shown, and **Tsumego** (死活) has its own item. This product adds items, on by
  default and not part of the import, for the row's controls Java gave no switch: **AI Coach**,
  **AI Commentary**, **Komi** (the field alone), and **Online kifu**,
  **Strength** (棋力评估) and **Engine settings**, which also need **Basic buttons(Separated only)** on;
  a capsule whose controls are all hidden takes no room. **Combine/separate toolbar buttons**
  puts a ▲ button first in the row that switches it to **Combined in menu** (the same setting as
  the menu). **Auto wrap (Separated only)** (自动换行(仅独立显示时)), on by default, lets the row
  wrap as long as the workbench keeps at least half the window's height. When wrapping would
  leave it less, or with **Auto wrap (Separated only)** off, the row stays
  one line: the first control that does not fit and every one after it move to a panel opened by
  the **More** button at the row's end. They are the same controls there, and the panel scrolls
  when it is taller than the room below; `Left`/`Right` go on from the row into the panel and
  back (past either end of the row, or with `End`, they open it),
  `Enter` on **More** opens it with the focus on its first control, and a button in it, a click
  outside, `Esc`, `Tab` or the focus leaving both **More** and the panel closes it (a button that
  opens a popup leaves it open under the popup, and closing the popup returns to that button).
  Function search opens the panel for a control it
  holds. **Goban** opens **Set board size**. On a Gomoku record **Komi**'s place holds **Draw
  bias** (shown and hidden by the same **Komi** item): a stepper from −10 to +10 (default 0;
  arrows, `Up`/`Down` or a typed whole number, held to the range) followed by a mark of whom a
  draw counts for while the engine searches: `Even` at 0, otherwise the favoured side's stone
  and its share of a draw, 50 + 5n % for White above 0 and 50 − 5n % for Black below it (+4 shows
  the white stone and `70%`, −4 the black stone and `70%`). Its tooltip says what it means, that
  it only changes the engine's move choice, not the win rates shown, that
  it is not saved in the game record and that it is 0 again after a restart. It is a setting of the
  session, kept when another record opens. The optional groups add the **Limit** (限制):
  **Time** (时间) / **V** (计算) / **Candidates** (候选点) fields, **Analyze** (分析): **B** / **W**
  and **Candidate** **Winrate** (胜率) / **Visits** / **Score** (目数) to the row. The limit
  fields write **Config**'s analysis limits on every edit (digits only; an empty field keeps the
  value); **Candidates** is **Config**'s **Max candidates** (0 shows every candidate), so the
  board shows at most that many candidates as soon as it is typed, and each field shows a change
  made in **Config**. Quick
  edits in a row build on each other: the last value typed counts, and an edit to one field does
  not undo another field's edit that is still being saved. When the program refuses an edit
  because another feature holds the engine (for example while **Fox AI direct connection** uses
  it), a message says so and the fields show the saved values again; a later edit to another
  field does not save the refused value with it. The **Candidate**
  boxes are **View > Candidates info**'s win rate / visits / score items. Function search shows
  a hidden group for the current run without saving it. **Bottom toolbar** (底部工具栏) is
  **Visible** (显示) or **Invisible**; Java's obsolete Chinese-only detailed toolbar is left out
  (its controls are in the top and bottom toolbars and the auto analysis, auto play, new game and
  **Engine game** dialogs), and a Java profile that used it imports as **Visible**.
  <a id="bottom-bar"></a>Its **Custom items** items show or
  hide each bottom-bar button, as in Java: **Sync**, **Kata Position** (Kata形势) (with a KataGo
  engine), **Auto analysis** (自动分析), **Policy** (纯网络), **Analyze** (继续分析), **Set as main**
  (设为主分支), **Clear board**, **Delete**, **Move numbers** (手数), **Coords** (坐标) and **Auto
  play** (on by default), **Open**, **Save**, **Final score** (终局点目), **Candidates** (选点列表),
  **Refresh**, **Try** (试下), **Back to main** (返回主分支) and **Move rating** (落子评价) (off by
  default), and **Hawk Eye** (off by default only when the top toolbar and its second
  row were both shown at start), and this product's own **Remote Compute** and **Update weights**
  (更新官方权重) (on by default, not part of the import). Each choice is saved at once and
  taken over by the LizzieYzy Next (Java) import. The buttons keep Java's places, except that the
  navigation reads |<, <<, <, the move number field, **Go to** (跳转), >, >>, >| (see
  [the differences from LizzieYzy Next (Java)](differences-from-lizzieyzy-next.md#differences-from-lizzieyzy-next-java)); those that do not fit
  go to **More**, whose popup runs them; the navigation stays whole on the bar, so in a narrow
  window **Auto play** and then the left buttons go to **More** first. **Open** / **Save** act as
  **File** > **Open** / **File** > **Save** (**Save** overwrites the
  record's own file, otherwise asks for a name), **Candidates** as `U`, **Move rating** as
  `Alt+M`, **Final score** as `Ctrl+Q`, and **Refresh** lets the current move's stored result
  give way and searches the move again while analysing. Function search locates a bottom button
  that is switched off or does not fit in the **More** popup, without changing the saved choice.
  `Shift+X` and **Settings > Config**
  open **Config** at **Board & Display** (棋盘与显示), whose **Startup display** (启动时加载) rows
  (**Keep window on top** (窗口总在最前), **Show quick links**, **Show status panel**
  (显示状态面板), **Show sub-board** (显示小棋盘), **Show winrate in the window title**
  (窗口标题显示胜率)) apply with **Apply**. Panel
  sizes and the bottom toolbar mode are window placement (`persist.json`),
  cleared by **Reset window positions**. When **Config** is too narrow for its section list beside
  the page (the smallest window, or a large **Interface font size** (界面字体大小)), the search field
  moves above the page and the section list becomes a column of icons, each named in its
  tooltip, so the page keeps the room for its rows. While **Config** is open, however it was
  opened, no engine analyses; when the dialog closes (**Apply** or **Cancel**) analysis goes on
  as before: a game, an engine match or automatic analysis continues, and analysis the user
  paused stays paused.

## Appearance and layout

- Appearance (Java defaults; saved and taken over by the LizzieYzy Next (Java) import):
  - **Settings > Theme** opens **Config > Theme**: the theme (**Default** (默认) plus the bundled
    **Java Classic** (Java 经典), **Java Soft** (Java 柔和), sabaki, yasnaya, Megapack, Custom and
    Fast, this program's **Kaya** (日式榧木), **Walnut** (胡桃木) and **Yunzi** (云子) (below),
    and the user's own), a preview of the edited background, board and
    stones, line widths, the stone shadow (its size a percentage of the stone radius), the three
    fonts (**Analysis information font** (计算量及其他字体), **UI font** (UI 字体), **Winrate and
    score font** (胜率目数字体); **Lizzie Default** (Lizzie默认), **System Default** (系统默认) or a
    system font), the board and the stones (below), pure-colour
    background / board / stones and the image files of every theme, **Default** included (Java
    fixes the default theme's images; its relative paths are read from the themes folder, as Java
    reads them), the background
    blur (as in Java it blurs the panels only when the glass effect is off: `glass-effect-level`
    0 in an imported Java configuration; the default level 1 draws the
    frosted glass, level 2 the liquid glass, both with the theme's imported glass colours and
    blur radii), the graph, comment and best-move colours, the comment font size, the
    last-move marker (**Circle** (圆圈), **Triangle** (三角), **Solid** (实心), **None**), the comment-node
    colour, the **Blunder nodes** (错误节点) thresholds and colours (**Add** (增加) / **Remove**
    (删除) / **Reset** (重置)), **Consider both winrate and score** (同时考虑胜率与目数) and **Board
    coordinates** (below). The edits apply with **Apply** and are dropped by **Cancel**. As in
    Java, **Reset** saves the whole dialog with the default **Blunder nodes** rules and reopens
    it, and **New** (新增) (a new theme) and **Delete** take effect at once and reopen the dialog,
    dropping unsaved edits on the other pages; the **Current theme** (当前主题) row and
    **Delete**'s confirmation say so first, and **Delete** is in red. A new theme's name must
    differ, ignoring letter case as Java compares, from every listed theme, from **Default** and
    from every bundled theme (also a deleted one), and from the names the list shows for them
    (**Java Classic**, **Java Soft**, **Kaya**, **Walnut**, **Yunzi**) in any
    interface language. Saving a named theme writes the page's values
    over that theme's `theme.txt` and keeps the keys the page does not edit, as Java does, but only
    when a value differs from what the theme holds: Java's **OK** writes it every time, so choosing
    a theme and saving it unedited would give a bundled theme a copy that no longer follows it.
    Bundled themes are read-only: deleting one hides it (its name stays taken), and edits are kept
    as the user's copy, the folder of its name in the themes folder. A folder named like a bundled
    theme in another letter case is that theme's copy on every system, as it is on Windows and
    macOS (`custom` lists, saves and is deleted as `Custom`); user theme folders whose names differ
    only in case, where the file system allows both, stay two themes, as Java lists them.
    The live preview shows the background the workbench would draw (for the default background,
    the wallpaper of the colour mode and **Interface theme** chosen on the page) and falls back to
    the pure colour when an image path cannot be read.
  - **Board coordinates** (**Lines & fonts** (线条与字体), last row) sizes the coordinates around
    the main board **Standard** (标准), **Large** (大) (140%) or **Extra large** (特大) (200%) and
    can make them **Bold** (加粗). Larger labels widen the board's margin by 60% of their growth
    (1.24 times at **Large**, 1.6 times at **Extra large**), so the board itself gets a little
    smaller in the same panel; **Standard** without **Bold** draws exactly as before. The values
    belong to the theme: a theme that has its own (every named theme saved on the page) uses
    them, any other follows the **Default** theme's, which are the global ones. They apply to the
    main board, **Independent main board** and the boards of **Double engine mode** and **Thinking
    mode**. A size other than the three reads as **Standard** (Java draws any
    stored percentage from 100 to 200). Taken over from LizzieYzy Next (Java) (`coordinate-size`,
    `coordinate-bold` in the global settings and in themes).
  - **Java Classic** is a bundled theme holding Java's own default values and images, **Java
    Soft** one with the same values and images that draws the move-rank marks and the region
    selection in Java's Morandi colours (the LizzieYzy Next (Java) import chooses it for Java's Morandi
    palette, below). Like every theme they choose the board, the stones, the analysis marks and
    the background picture, and keep the comment and chart colours a theme saved; the interface's
    other colours, and the wallpaper shown for the default background, come from the **Interface
    theme**.
  - **Interface theme** on **Theme** (not in Java) chooses the colours of everything but the
    board, the stones and the analysis marks, for light and for dark separately; **Appearance**
    (外观模式) picks which of the two is shown. Each is a tile drawn in its own colours, the one
    shown now badged **In use** (正在使用). Light: **Modern** (现代) (the program's own warm wood
    tones; the default), **Silver** (银灰) (Java's default looks, its Classic colors:
    light grey bars, white controls and menus, the teal accent, Java's grey metal wallpaper under
    panels as dark as Java's glass, Java's comment background, Java's colours for the win-rate
    graph, the variation tree and the stones' markers, and Java's white candidate list) and
    **Morandi** (莫兰迪) (Java with Classic colors off, its Morandi palette: **Silver**'s stage and
    accent under warm grey bars,
    cream dialogs, menus, fields and table, charcoal text and hairlines, and Java's Morandi colours
    for the candidate list's loss levels). Dark:
    **Night Wood** (暖木夜) (the program's own dark set in walnut tones; the default), **Graphite**
    (石墨) (Java's Apple-style UI, its one dark interface: near-black bars, dark dialogs and menus,
    Java's light teal accent, selection and status colours, over Java's grey metal workbench) and
    **Ink Blue** (墨蓝) (a cool dark set in ink-stone blue over the program's linen in that
    colour). They are saved with the page; a settings file from before **Interface theme** existed
    starts with **Silver** under **Java Classic**, **Morandi** under **Java Soft** and **Modern**
    otherwise, so the interface looks as it did. Changing **Appearance** or **Interface theme**,
    from **View** > **Appearance theme** (外观主题) or on the page, leaves the theme's file as it
    is. Every window follows at once and opens on the chosen colours' ground. The product's
    title bar shows the theme's colours on every platform, including Windows 10. This includes
    the main window, **Online kifu**, **AI Commentary**, the Yike web window, **Hawk Eye**,
    **GTP console** (GTP 控制台), both windows of **Independent candidates list** (独立选点列表),
    **Independent game control panel** (独立棋局控制面板) and **Large win rates** (黑白胜率大字).
    Native title bars and system dialogs follow **Appearance**.
  - **Kaya** (`kaya`), **Walnut** (`walnut`) and **Yunzi** (`yunzi`) are bundled themes of this
    program, not Java's: a pale straight-grained board with matte slate black stones and
    clam-shell white stones; a mid-brown walnut board with matte stones; a bamboo board with yunzi
    stones (a green rim on the black, a warm white). Their boards are Poly Haven veneer textures
    (CC0) and their stones are drawn by `tools/textured_themes.py`, which regenerates the folders.
    Each stone has several pictures (`black0.png` to `black3.png`, `white0.png` to `white7.png`),
    which **3D stones** (立体棋子) spreads over the board. Their other values are **Java
    Classic**'s.
  - **3D stones** on **Theme** (not in Java; on by default) applies to every theme and is not
    stored with one. With the stone shadow on, each stone casts a dark contact shadow and a soft
    shadow to the lower right instead of Java's shadow; all shadows go under all stones, and the
    shadow size scales both. A stone picture named `<name>0.<ext>` with `<name>1.<ext>`,
    `<name>2.<ext>` ... beside it (in a theme folder, or a bundled theme's) has those as other
    pictures, read up to the first missing one and at most 16 in all; each point keeps the same
    picture as moves are played. A theme with one picture per stone only changes its shadow. Off,
    stones and shadows are drawn as in Java. The preview on the page and the sample in
    **Initialization settings** follow the switch; the small board, which draws plain stones as in
    Java, does not change.
  - **Stone highlight** (棋子高光), **Board lighting** (棋盘光照) and **Hover glow** (悬停光晕) on
    **Theme** are Java's `show-stone-highlight`, `show-board-light-gradient` and `show-hover-glow`,
    which Java keeps in its config file only; all three are on by default, apply to every theme, are
    not stored with one, and come over from a Java configuration in the import. The highlight is a
    white light at a picture stone's upper left with a faint rim, never on **Plain** (纯色) stones nor
    on the variation stones of the **Board synchronization tool**'s float board. The lighting is a
    faint gradient from the upper left to the lower right over a board image, with shadows inside
    its four edges, never on a plain board nor on the float board. The glow is a faint light of
    twice the stone's radius around the candidate's first move while the board shows its variation,
    also when a later move of the variation captures that stone. They show with **3D stones** on or
    off; the preview on the page and the sample in **Initialization settings** follow the highlight
    and lighting; the small board does not change.
  - **Board image** (棋盘图片) and **Stones** (棋子) on **Theme** are chosen from thumbnails: every
    board and stone set the program ships (**Default**, sabaki, yasnaya, Megapack, Custom, Fast,
    **Kaya**, **Walnut** and **Yunzi**; a picture two bundled themes share
    shows once), **Plain**, and **Other image**, which opens the file chooser; the paths stay
    editable for typing one. A choice belongs to the theme being edited. A shipped picture is
    saved by its address (`/themes/<theme>/<file>`, `/assets/board.png`), or by its file name in
    its own bundled theme, so that theme's `theme.txt` keeps Java's value; Java reads such an
    address as a missing file and falls back as it does for any image it cannot read. A bundled
    theme whose folder holds the user's own picture under a shipped picture's file name shows
    that picture (as Java reads it) as **Other image**, and choosing the shipped one saves its
    address.
  - **Interface colors** (界面颜色) on **Theme** (not in Java) sets four colours of the light
    interface themes per theme: **Bar background** (条栏底色) (window bar, menu bar, toolbar,
    bottom bar and the button strips of the other windows), **Button background** (按钮底色)
    (buttons, fields, menus and the bars' capsules; dialogs and tables take a shade between the
    two), **Accent** (强调色) (primary buttons, selection, switches, focus ring) and **Text color**
    (文字颜色) (text and icons, with separators, hover shading and the secondary text steps derived
    from it). A colour left unset, or reset with **Reset**, keeps the light interface
    theme's own; nothing
    checks contrast, the colours are used as chosen. The dark interface themes show as they are.
    All windows follow at once. The workbench's panels, the board and the stones keep their own
    colours, and the danger red stays. A named theme stores them in its `theme.txt`
    (`ui-chrome-color`, `ui-control-color`, `ui-accent-color`, `ui-text-color`, which Java
    ignores) and does not take the **Default** theme's.
  - A theme's `glass-corner-radius` other than Java's default 12 rounds buttons, fields, lists
    and popup menus as Java does (an arc of at least 8, a corner radius of half of it);
    `glass-panel-shadow-color` is kept with the theme and, as in Java, nothing draws it.
  - **View > Appearance theme**: **Board style** (棋盘样式) **Japanese nine star points** (日式九星)
    / **Chinese classic markers and coordinates** (中式古棋盘（角标/中文坐标）) (corner markers
    instead of star points, Chinese numerals counted from the nearer edge as coordinates) and a
    custom board image (scaled to cover the main board under a light shade; the sub board keeps
    the theme's board) with its **Restore default board background** (恢复默认棋盘背景) entry. The
    star points follow the board size: 9, 13 and 19 lines as before, 15 lines the four 4-4 points
    and the centre (the Renju board, as Java draws 15 lines), 20 lines the four 4-4 points; other
    sizes have none.
    **Appearance** (**Match System** (跟随系统) / **Light** (浅色) / **Dark** (深色), default
    **Light**; also on **Theme** and in function search) applies at once; **Match System**
    switches with the system's light or dark setting while the program runs. The
    LizzieYzy Next (Java) import takes Java's Apple style (`is-apple-style`) on as **Dark** with
    **Graphite** and **Morandi** (Java turns its Morandi palette on with Apple style), and off as
    **Light**. Its Morandi palette (`use-morandi-colors` on, Classic colors off) imports as
    **Morandi**; with Java's default theme it also chooses the theme **Java Soft**, which receives
    the imported theme values (the **Default** theme keeps them too; a **Java Soft** folder of the
    user's own is replaced with them, after the confirmation every replaced theme asks for, even
    when they are Java's defaults), and with a named Java theme that theme stays chosen.
  - **Settings > Interface font size** (12, 16, 20 or **Other** (其他) 12-20) sets, from the next
    start, the interface's type: captions at that size and body text 1 px larger on macOS and
    2 px larger on Windows and Linux (13 and 14 px at the default 12), in the menus, toolbars,
    panels, the main candidate list and dialogs; also the toolbar icon size (16, 20 or 24), the
    list rows and fonts of **Hawk Eye** and the **Independent candidates list** (独立选点列表)
    window, and the type of the **Fox kifu**, **Tencent kifu** and **OGS game records** windows,
    whose table rows grow with it and whose search field goes under its name when the line is
    too narrow.
    Outside Chinese a size above 12 first warns that some text may not fit.
  - The fonts follow the UI language: Japanese, Korean, Thai and Traditional Chinese text fall
    back to that language's fonts. **Hawk Eye**'s charts and lists use the theme's fonts.
  - The variation tree colours nodes by the **Blunder nodes** rules and rings commented nodes in
    the comment-node colour; the win-rate graph uses the theme's line, miss-line, score-line and
    blunder-bar colours and widths. A change from the earlier versions of this client: the
    graph's unanalysed stretches and blunder bars now use the theme colours Java shows (dark blue
    and pink by default) instead of light grey and graded bar colours, and the comment panel
    background is Java's (0,0,0,200) instead of a slightly darker black.
- Layouts: the workbench is always in exactly one layout, and what it shows is that
  layout's definition: its format, which panels show and how (**Large sub board**, **Large
  winrate graph**, **Independent sub board** (浮动小棋盘)),
  the panel arrangement and the panel sizes with the board position. There are seven built-in
  layouts, one per format: **Default mode** (默认模式) (`Alt+1`), **Classic mode** (经典模式)
  (`Alt+2`), **Simple mode** (精简模式) (`Alt+3`), **Thinking mode** (`Alt+4`), **MultiView mode**
  (`Alt+5`), **Double engine mode** (`Alt+6`) and **Independent both board** (浮动双棋盘)
  (`Alt+7`), applied from those keys and **Window > Layouts**;
  and the user's custom layouts, whose first two are `Alt+8` / `Alt+9` (nothing happens when there
  is no such layout).
  - Every change made on the workbench goes into the current layout's definition, and only there:
    showing or hiding a panel, **Large sub board** / **Large winrate graph**, the board position
    (`[` / `]`), a divider drag, **Done** (完成) in the panel layout edit mode, **Restore default
    panel sizes** and **Independent sub board** (`Alt+A`). Applying
    another layout and coming back shows the layout as it was left. The settings that are not part
    of a layout stay the same in every layout: the toolbars and the menu bar, **Always on top**,
    the win rate in the title, the other separate windows (**Independent main board (with origin
    board)** (浮动主棋盘(保留原棋盘)), **Hawk Eye**, **Independent candidates list**, the large
    win rate) and the comment panel's control bar. A change that cannot be written keeps the
    previous layout and says so.
  - A built-in layout remembers its changes. Until it is changed it shows Java's entry values for
    that mode (**Classic mode** hides the status lines; **Thinking mode** and **MultiView mode**
    start without the comment, which can be shown there like in any other layout); **Double
    engine mode** shows no comment and its comment item is unavailable.
  - **Simple mode** keeps a panel shown there instead of leaving for **Default mode** as Java
    does.
  - The layouts are stored in `config.json`; `persist.json` keeps no panel sizes or arrangement any
    more. Applying a layout of another format starts or stops the second engine as entering
    **Double engine mode** always has.
  Choosing **Default mode**, **Classic mode**, **Thinking mode**, **MultiView mode** or
  **Double engine mode** keeps the window's size: these layouts fill any window. **Simple mode**
  and **Independent both board** still size an unmaximized window: **Simple mode** makes the
  workbench (between the window bar and toolbars and the bottom bar) square so its board fills
  it, **Independent both board** makes it 0.65 times as wide as it is high
  but no narrower than the window's 520 px minimum width allows (a 900 px high window gives a
  520×613 workbench); maximized windows keep their size.
  Outside **Default mode** and **Simple mode** the panels keep the size **Default mode** gives
  them (the same text size) and the
  boards take the rest, every board and card lined up with the workbench's edges and with each
  other. The width set aside for the panel column is 0.4 of the workbench's height (280 to
  380 px) and, with the candidate list shown, no narrower than the list's columns need in the
  interface language and font size, so the list does not scroll sideways unless that exceeds
  380 px. When the workbench's height limits the boards, the width they leave goes to the panel
  column, so no background strip is left over: a 1920×749 workbench gives **Classic mode** a
  546 px column and **Thinking mode** or **MultiView mode** a 670 px one.
  **Classic mode** (also **Large sub board** in **Default mode**) puts one column of panels (the
  captures, the win-rate bar, the candidate list and whichever
  others are shown) at the far left, the win-rate graph above the enlarged sub board next to it,
  and the main board at full height on the right. In a narrow workbench the middle gives way
  first: the main board is never narrower than the graph and sub board beside it, and the panel
  column keeps its width. **Thinking mode** shows the plain position (stones, move numbers and
  marks, no candidates or variation) in a square left of the main board, the same size and level
  with it; **MultiView mode** shows four sub boards in that square with the 1st-4th candidates'
  variations, the fourth switching to the heat maps or **Only board and stone** (仅棋盘棋子) when
  that sub-board mode is set. In both the win-rate graph runs under the two squares and a
  full-height column on the right holds the captures, the win-rate bar, the variation tree and
  the candidate list (or the comment).
  Each of the four takes its own clicks (next / previous candidate) and wheel (variation
  length). The floating boards paint with the current theme and pass presses, hover and the
  wheel to the workbench; a board popup opened from the floating main board appears in the
  main window.
  **Independent main board** (`Alt+Q`) and **Independent sub board** (`Alt+A`) are independent
  board windows with remembered bounds. Their close, **Always on top** (置顶) and **Lock window**
  (锁定窗口) buttons at the top left show on hover or when one of them
  has the keyboard focus (`Tab`), are named in the interface language, and are pressed with
  `Enter` or `Space`. Closing the floating main board in **Independent both board** applies
  **Default mode**; closing the floating sub board brings back the in-frame sub board.
  **Independent board mode**'s items act as in Java on the layouts: **Independent main board**
  applies **Independent both board** with the sub board in the frame and the floating sub board
  closed; **Independent sub board** applies **Default mode**, turns its in-frame sub board over,
  opens the floating sub board and closes the floating main board (earlier versions of this
  client stayed in the current mode); **Independent extra board** (额外浮动棋盘) applies **Default
  mode**, opens the floating sub board and opens **Independent main board (with origin board)**.
  What they change goes into the layout they apply. **Panel > Independent main board** in
  **Independent both board** applies **Default mode** and toggles the floating main board there;
  when **Default mode** cannot be applied now (during **AI Coach**) nothing changes and the
  floating main board stays.
  **Window > Layouts** lists the seven built-in layouts with Java's item texts (**Default mode
  (Alt+1)** to **Independent both board (Alt+7)**), then the custom layouts in their order, the
  first two marked `(Alt+8)` /
  `(Alt+9)` (a long name is cut short with an ellipsis, its tooltip has it whole), with a check
  mark at the current layout; the list follows every change of the layouts, in the macOS system
  menu bar too. After them come:
  - **Restore initial settings of `<layout>`** (恢复`<layout>`的初始设置) (for example **Restore
    initial settings of Default mode**): puts the current built-in layout
    back to its initial definition, saved at once, and a notice says so. It is available only
    while the current layout is a built-in one that was changed; otherwise its tooltip says why.
  - **Save as new layout** (另存为新布局): asks for a name (filled with `<current layout> copy`; an
    empty name cannot be saved), saves the current layout's definition as a new custom layout at
    the end of the list, with **Restore window positions when applied** (应用时恢复窗口位置) off
    and no recorded windows, and applies it; a notice names it.
  - **Edit panel layout**, the same item as **Panel > Edit panel layout** (see
    [Editing the panel layout](#editing-the-panel-layout)).
  - **Layout settings** (布局设置): opens [Layout settings](#layout-settings) with the current
    layout selected.
  `Alt+8` / `Alt+9` apply the first and second custom layouts of the list (they follow its order;
  nothing happens when there is no such layout). Function search finds each custom layout by its
  name and opens **Window > Layouts** at its row without applying it. A custom layout
  can record the bounds of the main window and of its own floating boards (the floating sub board,
  and in an **Independent both board** layout the floating main board that is its board); with
  **Restore window positions when applied** on
  it puts those windows back there when applied, and moving a window does not change the record.
  The window-wide **Independent main board (with origin board)** beside another format's board is
  not part of a layout: it is neither recorded nor restored (see
  [Layout settings](#layout-settings)). **Panel** > **Visualized panel settings** (可视化面板设置) also opens **Layout settings** with the current
  layout selected. Java configuration import: Java's mode and classic
  flag choose the current built-in layout, Java's panel flags and panel sizes go into it (panel
  sizes clear its arrangement, as Java has none), and Java's two saved layouts become the first two
  custom layouts, named **Custom layout 1 / 2** (自定义布局 1 / 2) and restoring their windows
  (existing ones are overwritten after confirmation).
- **Independent game control panel** (独立棋局控制面板) (**Window > Panel**, a check item; the top
  toolbar's control button; also found by
  function search): a separate, ordinary window (title bar, resizable, not always on top) with
  eight large buttons: `|<` / `>|` go to the first / last move, `<<` / `>>` back / forward five
  moves, `<` / `>` one move, **Back** (返回) goes back to the main line and **Draw** (涂鸦) opens
  **Free drawing** (自由涂鸦) on the
  workbench. While a candidate's variation shows, `<<`, `<`, `>` and `>>` step it instead (see
  [browsing](records.md#opening-and-browsing)). As in Java, `<<`, `<`, `>` and `>>` do nothing during a game against the engine,
  and no button does anything while a modal dialog (**Config**, **Initialization settings**, a
  message) is open. The
  menu item and the toolbar button show it or hide it; its close box hides it. It is owned by the
  main window: on macOS it moves with it and goes to the Dock and back with it, also after it was
  hidden and shown again. It first opens 510 x 470 centred on the main window, then keeps the
  place and size it was given; open when the application closes, it opens again at the next
  start. **Reset window positions** forgets its place. Its place and open state are this product's
  own and are not imported from LizzieYzy Next (Java). Each button's
  tooltip and accessible name say what it does (**Go to first move**, **Back 5 moves** (后退 5 手),
  …). As in Java, each button's icon, and **Back**'s and **Draw**'s name beside or under it,
  scale with the button whenever the
  window is resized: their size is the smaller of 0.9 x the button's inner width divided by the
  length of the Java button text (2 for `|<`, `>|`, `<<`, `>>`; 1 for `<`, `>`; the length of the
  **Back** / **Draw** text in the UI language, for example 2 in Chinese and 4 for English Back /
  Draw)
  and half its inner height, about 47 px at the default size in Chinese. The arrows are drawn to
  fill that size, as Java's characters fill their font size.
- **Large win rates** (**Window > Large win rates**; also found by function
  search; no default shortcut): a separate window (title bar, resizable) owned by the main
  window, showing Black's and White's win rates as large whole percents that add up to 100,
  Black's on the left. Each card's label is that player's name from the record's game
  information, or `Black win rate` / `White win rate` where the record names no player for that
  side. On **LED digits** (数码管) a small black or white stone before a name tells the sides
  apart. A name takes the size its side's win-rate label would have and ends in `…` where it does
  not fit; hovering the window then shows both whole names. It shows the
  win rate the statistics bar shows: the current position's analysis, else the previous
  position's, else the one before; those earlier figures are dimmed, and with none of the three
  analysed both read `--`, also dimmed. It follows the main board as the analysis arrives, at most
  four times a second, and draws nothing new while nothing it shows changes. Its right-click menu
  (also `Shift+F10` or the menu key) chooses **Plain** (简洁) (a black and a white card, the
  default) or **LED digits** (seven-segment digits on a dark face), and **Keep on top**
  (窗口置顶) (off by default); both are kept at
  once. When the window is too small to hold that menu, the same three items open as the
  system's menu instead, which may reach past the window's edges as Java's `JPopupMenu` does
  (tried on Linux only; its look on Windows and macOS has not been checked).
  It first opens 520 x 260 centred on the main window, then where it was last closed; bounds
  that are no longer on any screen bring it to the primary screen's top-left corner. In a native
  Wayland session on Linux, **Keep on top** has no effect, because the compositor offers no way to
  keep a window above the others, and the compositor places the window each time it opens, the
  first time included, so it is neither centred on the main window nor put back where it was last
  closed; an X11 session is not affected. Choosing the
  menu item again or its close box closes it, and nothing of it keeps running or receives the
  main window's updates any more. While it is open, a change to the theme's **Winrate and score
  font** or **UI font** (**Theme**) shows in it at once, without waiting for the next analysis
  update. Its style, **Keep on top** and bounds are configuration values, so **Reset window
  positions** leaves them; Java configuration import reads the same three settings from
  LizzieYzy Next (Java).

## Panel arrangement

### Editing the panel layout

- **Window > Panel > Edit panel layout** and **Window > Layouts > Edit panel layout** (the same
  item; also found by function search; no default shortcut; on macOS in the system menu bar too)
  start the panel layout edit mode. A row above the workbench says what to do and holds **Restore
  initial arrangement** (恢复初始排列), **Save as new layout**, **Cancel** and **Done**;
  the workbench gives it the room, so nothing is covered.
  Every shown panel gets an outline and a grip with its name, and the board and the panels take no
  pointer input meanwhile (no move is played, the tree does not scroll, no list row or comment
  text is picked); keyboard shortcuts work as usual.
- Dragging a grip moves its panel to the top, the bottom or between two panels of a panel column
  (see the formats below); an accent line shows where it goes, and an empty column shows a dashed
  drop zone. A place where the panels would not fit at the current window size shows no line, and
  dropping there leaves the panel where it was. `Esc` during a drag cancels that drag only.
  Dragging the line between two panels of a column changes their heights (down to each panel's
  minimum); double-clicking it shares their heights evenly.
- By keyboard: entering edit mode puts the focus on the first grip (the top panel of the left
  column). `Tab` / `Shift+Tab` go round the grips (the left column top to bottom, then the right
  one) and the row's tags and buttons. On a grip, `Alt+↑` / `Alt+↓` move its panel one place up or
  down in its column, and `Alt+←` / `Alt+→` move it into the left or right column at the same
  place where there is one (else at its end); in a format with one panel column they move
  nothing, and a screen reader hears why. The focus stays on the grip and a screen reader
  hears the panel's new column and place. A move that would not fit the window is not made, and a
  screen reader hears why. `Enter` on a grip is **Done** and `Esc` (outside a pointer drag) is **Cancel**;
  the row's buttons keep their own `Enter` and `Space`. On macOS `Alt` is `Option`. Heights are
  changed with the pointer only. Outside edit mode `Alt` + arrows browse the record as before.
- Each hidden panel has a tag in the row; choosing it is the same as ticking the panel in
  **Window > Panel** (it is shown and remembered at once, and **Cancel** does not hide it again);
  the panel appears
  at its place in the arrangement (a tag chosen by keyboard hands the focus to that panel's grip).
- Changes to the arrangement are not saved while editing; showing a hidden panel from its tag is
  the one exception and is saved at once, as above. **Done** saves the arrangement (nothing when
  it did not change; **Done** right after entering, without an arrangement, leaves the format's
  own layout), **Cancel** drops every change to the arrangement, and **Restore initial
  arrangement** shows the format's own layout at once and, with **Done**, removes the
  arrangement. **Save as new layout** asks for a name and saves the current layout's
  definition with the arrangement being edited (as it is, even unchanged) as a new custom layout;
  the workbench stays in the current layout and editing goes on, the draft unchanged.
- Without an arrangement, editing starts from the format's own placement: each panel's column,
  order and height as the format draws it at that size, a hidden panel where it would go when
  shown. In **Thinking mode** and **MultiView mode**, which show the comment only in an
  arrangement, editing starts from an arrangement of that placement, so the comment's tag shows
  it below the list and **Done** keeps it.
- The formats and what they arrange:
  - **Default mode**, **Simple mode**: two columns, left and right of the board, with every panel
    but the status panel.
  - **Classic mode**: one column left of the middle column (the middle column, the board, the
    win-rate graph and the status panel stay fixed): **Information panel**, **Winrate bar**
    (胜率条) (the win-rate strip, placed apart from the graph), **Candidates list panel**,
    **Variation panel** and **Comment/blunder panel**. The arrangement applies only with **Large
    sub board** on.
  - **Thinking mode**, **MultiView mode**: one column at the right, above the graph strip (the two
    boards or the four sub boards and the graph stay fixed): **Information panel**, **Winrate
    bar**, **Variation panel**, **Candidates list panel** and **Comment/blunder panel**. The **Winrate
    bar** shows with **Information panel** (as in Java, where both come with the information
    panel).
  - **Independent both board**: two columns side by side in the main window, the board being in
    its own window; the status strip stays at the bottom where the format puts it (under the left
    column, or across the window when the format shows nothing on one side, the right column then
    ending above it), also when the left column is empty. `[` / `]` (**Board/Frame Position
    Proportion** (主棋盘/界面位置偏移)) set where the columns meet, an eighth of the width per step.
  - **Double engine mode** has no panels and no arrangement.
  The **Winrate bar** is at least 36 px high: below that its percentages shrink under 12 px.
- Edit mode is available only where an arrangement can apply and fits the workbench left below
  the row: a format with panels (not **Double engine mode**), a landscape window (**Independent
  both board** in any shape), **Classic mode** with **Large sub board**, **Thinking mode** and
  **MultiView mode** without **Large winrate graph**, the other formats with neither enlarged view,
  and every shown panel at least its minimum height. Otherwise the item is disabled; in the window's
  menus its tooltip, and in function search its result, says which it is and what to
  do (the macOS system menu only greys it). Applying another layout (the notice says so), turning
  on an enlarged view (or turning **Large sub board** off in **Classic mode**), opening a dialog
  (function search included), or making the window too
  small for the draft ends edit mode without saving, with a notice saying so for a few seconds; a
  resize that still fits lays the draft out again and keeps editing. The arrangement edited is the
  current layout's, and **Done** saves it there.
- Where an arrangement applies: as for edit mode above. **Classic mode** without **Large sub
  board**, the enlarged views
  that the format does not take, double engine and a portrait window show the format's own layout
  and keep the arrangement for later; so does a window too small for
  it (a shown panel would get less than its minimum height), until the window is large enough again,
  and a board moved so far to one side (`[` / `]` or its edge zone) that a column holding a shown
  panel has no width left, until the board moves back.
- While an arrangement applies, the line between two neighbouring panels of a column can also be
  dragged outside edit mode; releasing it saves the two heights (the next press waits until that
  is saved), `Esc` cancels. A divider stops where any panel of its column would get less than its
  minimum height, the others included when a sub board at the column's width hands them its spare
  height, where the sub board would grow past the column's width, and outside edit mode also where
  the arrangement would no longer fit with the edit row shown, so a drag never makes **Edit panel
  layout**
  unavailable (an arrangement that already did not fit, as after shrinking the window, is held to
  the minimum heights only); double-clicking it in edit mode shares the heights as evenly as these
  limits allow. A drag also ends unsaved when the window loses the focus or the divider loses the
  pointer capture, when its divider is no longer placed (another mode, one of its panels hidden)
  and, for the Java layout's extra dividers below, when they no longer apply. No divider is placed
  beside the variation tree, the list or the comment while `X` hides them, nor in a column too
  narrow for its drag strip.
- Without an arrangement, where edit mode could start, the format's own layout has a divider
  between every two neighbouring panels of a column that Java's zones leave fixed, for example
  **Information panel** / **Winrate graph**, **Winrate graph** / **Sub board** with the comment
  hidden, and the variation tree or the list / **Sub board** with it shown; in **Simple mode** and
  the other formats, which have no Java zones, between every two
  neighbouring panels. Java's
  four zones stay and work as before. Pressing or moving sideways changes nothing; once a drag
  really changes a height the workbench switches to the arrangement the format's layout gives (with
  the room Java leaves around a hidden panel given to the others, so other panels may move), and
  releasing saves it, with a notice for 8 seconds on how to return. `Esc`, the window losing the
  focus, a lost pointer capture or a release with no change saves nothing. To return to the format's own layout:
  **Window > Panel > Edit panel layout**, **Restore initial arrangement**, then **Done**.
- Differences from LizzieYzy Next (Java): the **Edit panel layout** item and the edit mode are new; with
  an
  arrangement the panels' columns and order follow it, each column has a divider between every
  two neighbouring panels instead of Java's comment-top and tree/list zones, and the comment no
  longer trades places with the sub board; **Classic mode**, **Thinking mode** and **MultiView
  mode** place the **Winrate bar** apart from the graph, and **Thinking mode** and **MultiView
  mode** can show the comment together with the list; without one, the format's other
  neighbouring panels have dividers too, and dragging one saves an arrangement; the window's menus
  explain a disabled **Edit panel layout** in its tooltip (Java's menus have no such reasons).
- Known limitation: an earlier version of this client without layouts does not read them (see
  [Layouts, default sizes, reset and Java import](#layouts-default-sizes-reset-and-java-import)).

### Layouts, default sizes, reset and Java import

The arrangement (which side column each panel is in, the order and the height shares; without
one, the Java layout) is part of each layout's definition, with the panel sizes, in `config.json`.

- Each layout has its own arrangement: one edited in a custom layout does not show in **Default
  mode**, and is
  there again when the custom layout is applied; the same holds for the board position and the
  divider shares.
- **Panel > Restore default panel sizes** restores the current layout's default panel sizes and
  gives every panel of its arrangement its default weight, keeping the columns and the order. The
  default weights are the panels' heights in the Java layout of a 1500×900 window with the
  default sizes: information 93, win rate 323, comment 256, sub board 365, variation tree 191 and
  candidate list 191; each column shares its height among its
  shown panels by these weights.
- **Reset window positions** deletes the window state as before, and puts the seven built-in
  layouts' panel sizes
  and arrangements back to their initial ones (no arrangement); their panels and the custom
  layouts stay as they are.
- A LizzieYzy Next (Java) settings import that brings Java panel sizes (the board position or the dragged
  shares) clears the arrangement of the built-in layout it imports into, so the imported Java
  layout shows; like other chosen settings, it is replaced only after confirmation.
- Upgrading from an earlier version of this client with the same application identifier (settings
  in its own settings folder; see [Settings, data and LizzieYzy Next (Java) import](settings-and-data.md#data-folders)):
  the first start reads the old settings into
  layouts and the next settings write stores them in the new form. The state shown before (the
  mode, the classic flag, the panels and the window state's panel sizes) becomes the definition of
  that mode's built-in layout, which is the current one; the one arrangement goes to **Default
  mode** and **Simple mode**; the two layout slots become the first two custom layouts, **Custom
  layout 1** and **2**, with their arrangements (one this version cannot use reads as none) and
  **Restore window positions when applied** on. If that first
  write fails, the old files stay as they were and the next start reads them again.
- Known differences after the upgrade: a workbench left in **Classic mode** with **Large sub
  board** off showed the arrangement there; **Classic mode** is now a format of its own and shows
  its Java layout, the arrangement going to **Default mode** and **Simple mode** only.
  Downgrading to an earlier version loses the layouts: it does not read
  them, so the custom layouts and every layout's definition are gone and the Java layout returns.
- Differences from Java: custom layouts are layouts the workbench stays in (it remembers the one it
  is in and every change goes into it), there can be any number of them and they have names;
  `Alt+8` / `Alt+9` apply the first two of the list. Built-in layouts remember their changes:
  `Alt+1` and the other mode keys no longer put Java's panel flags back each time; a built-in
  layout that was never changed behaves as in Java. Without an arrangement, **Thinking mode** and
  **MultiView mode** still limit the comment as Java does (**Thinking mode** hides it while the
  candidate list shows, **MultiView mode** always); turned on in the layout, the comment shows
  beside the candidate list once the layout has an arrangement that places both (**Layout
  settings** > **Arrangement** (排列)). **Independent board mode > Independent sub board**
  now applies **Default mode** first, as in Java. Arrangements are an addition of this client.
  The menu: **Layout mode** (布局模式) is renamed **Layouts** and also holds **Independent both
  board** (from **Independent board mode**) and the custom layouts; **Custom layout 1 / 2** and
  their settings buttons are gone, and **Visualized panel settings** opens **Layout settings**.
  Every panel change goes into the current layout, so showing a panel in **Simple mode** keeps
  the workbench in **Simple mode** (Java left **Simple mode**), and showing the status lines in
  **Classic mode** keeps it in **Classic mode** (Java left **Classic mode**).

### Layout settings

**Layout settings** is where layouts are created, copied, renamed, deleted, ordered and edited in
full. It opens from **Window > Layouts > Layout settings** and from **Panel > Visualized panel
settings**, both with the current layout selected. It is
built like **Config**: a modal dialog with the list on the left, the selected layout on the right
and **Restore initial settings** (恢复初始设置), **Save settings** (保存设置) and **Cancel** at the
foot (**Save settings** and **Cancel** in the platform's order).

- The list has two groups, **Built-in layouts** (内置布局) (the seven built-in layouts with
  `Alt+1`–`Alt+7`) and **Custom layouts** (自定义布局)
  (the custom layouts in their order, the first two marked `Alt+8` / `Alt+9`). A check mark shows
  the layout the workbench is in, and a built-in layout whose definition is not its initial one
  is marked **Modified** (已修改). Under the list, **New layout** (新建布局), **Duplicate the selected
  layout** (复制所选布局) and **Delete the selected layout** (删除所选布局) form one group and **Move
  up** (上移) / **Move down** (下移) another; built-in layouts cannot be deleted or moved, and the
  buttons' tooltips say so.
- The right side shows, for a custom layout, its **Name** and **Format** (版式) (changing the
  format resets the
  arrangement to the format's initial one, none); then a diagram of the layout at the workbench's
  size, drawn by the same geometry as the workbench: clicking a panel there hides it, and the
  hidden panels are listed under the diagram to be added back (**Double engine mode** has no
  panels). Then **Independent sub board**; **Board** (棋盘) with **Show large sub
  board** (放大小棋盘), **Show large winrate** (放大胜率图) and **Board/Frame Position Proportion**
  (in **Independent both board** the offset sets the width of the two columns); **Arrangement**
  with a summary of the arrangement, **Restore initial arrangement** and **Edit on the workbench**
  (在工作台上编辑); and, for a custom layout, **Window** (below). Resizing, maximizing or restoring
  the main window while the dialog is open redraws the diagram at the new size and updates whether
  **Edit on the workbench** is available; the draft and the focused control stay.
- Everything changed in the dialog is a draft, list changes and **Restore initial settings**
  included. While it is
  open the workbench previews the selected layout's draft, and nothing is saved: the saved layouts
  and the current layout stay as they were. **Cancel**, `Esc` and the close box drop every change and the
  workbench shows what it showed before, so deleting does not ask first. After deleting a layout
  the selection moves to the built-in **Default mode**.
- Closing a floating board window while the dialog is open (with its own close button or the
  system's) changes the draft the way closing it otherwise changes the current layout: closing
  the floating sub board turns the selected layout's **Independent sub board** off (in
  **Independent both board** the sub board then shows in the frame), and closing the floating
  main board of **Independent both board** selects **Default mode**. A floating main board closed
  this way stays closed after **Save settings**, as part of the same save, unless the layout that
  applies is **Independent both board**. No layout change is saved before **Save settings**;
  **Cancel** shows the floating boards as they were saved. While a save is on its way, closing a
  floating board does nothing.
- **Save settings** saves the whole list and every definition at once and then applies the selected
  layout. When the custom layout the workbench was in was deleted, a notice says which layout the
  workbench switched to (**Default mode** unless another one was selected). If saving fails, the
  dialog stays
  open with its draft, nothing is applied and a message gives the reason.
- **Edit on the workbench** saves the dialog's changes first (a failed save stays in the dialog),
  applies the selected layout, closes the dialog and starts the panel layout edit mode on it;
  **Done** or **Cancel** opens **Layout settings** again on the same layout. It is unavailable,
  with the edit mode's reason, where the edit
  mode cannot start.
- Window positions (custom layouts): **Use current window positions** (使用当前窗口位置) records the
  main window's bounds (or that it is maximized) and those of the layout's own floating boards
  that are open: the floating sub board, and in an **Independent both board** layout the floating
  main board that is its board. The window-wide **Independent main board (with origin board)**
  beside another format's board is not part of a layout and is not recorded.
  **Recorded positions** (记录的位置) shows them, or **Nothing recorded yet** (还没有记录). With
  **Restore window positions when applied** on, applying the layout puts the main window and the
  layout's floating boards it shows back there; with it off the windows stay where they are.
  Moving a window never changes the record; only **Use current window positions** does, and only
  once saved.
  Both are part of the draft.
- Known limitation: in a native Wayland session on Linux the compositor decides where windows go.
  Applying a layout there gives the main window and the floating sub board their recorded sizes
  back, but not their positions, and reports no error.
- Difference from Java: **Layout settings** replaces Java's custom layout settings dialog and
  **Visualized panel settings** dialog.
