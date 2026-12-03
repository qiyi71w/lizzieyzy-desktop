# Interface

Menus, toolbars, dialogs, the main window, settings, appearance and panels.

## Menus, toolbars and dialogs

- The menus work from the keyboard as Swing's do: `F10` opens the first menu with its first item
  selected (and closes the open one); `Up`/`Down`, `Home`/`End` move between items, `Enter` or
  `Space` chooses, `Right` opens a submenu and `Left` closes it, `Left`/`Right` on a menu's
  outer level move to the neighbouring menu, and `Esc` closes one level at a time, the focus
  going back where it was. A toolbar popup opened from the keyboard and the board's context
  menu take the same keys. Items that destroy record content (清空棋盘, 删除一手, 删除分支, 清空全部设置子)
  and 帮助 > 清除所有个人数据 are in red, like the bottom bar's. A menu or toolbar popup taller than the room it opens into scrolls inside, and the
  arrow keys keep the chosen item in view; a submenu that would cross the window's right edge
  opens to the left, and one that would cross the bottom moves up, so every item is reachable
  down to the smallest window (520 × 400). In a window too narrow for every menu, the last ones
  move into 更多菜单 (`…`) at the end of the menus, each as a submenu with its usual name, and the
  window buttons stay on the bar; `Left`/`Right` reach 更多菜单 like any menu.
- The menu bar groups Java's items by purpose, a change from Java's order; every item keeps its
  name, check mark, dialog and key. The engine menu (titled with the foreground engine) lists the
  engines, 重启当前引擎 and 关闭引擎, then 引擎规则(KataGo) (`Shift+D`), 引擎参数 (`Alt+D`) and
  Gtp控制台 (`E`), then 引擎设置 (`Alt+X`, Java's 引擎), and last the 跑谱贡献 submenu, shown while
  设置 > 显示跑谱贡献菜单 is ticked. Java's 引擎一键设置 and 远程算力 items are not in it: the toolbar's
  一键设置, the bottom bar's 远程算力 and function search open those pages of the 引擎设置 window,
  and function search shows them under 引擎设置. 窗口, after 显示, holds 面板,
  工具栏, 布局, 浮动棋盘模式, 放大小棋盘, 放大胜率图,
  显示评论/问题手面板顶部控制条, 主棋盘/界面位置, 黑白胜率大字, 总在最前 and 重置界面位置; 显示
  keeps what the board and the graphs show, with 棋盘下方显示黑白名字 and 记录选点信息到评论中.
  显示清空棋盘提示对话框 and 显示覆盖文件提示对话框 are in 设置, 起始局面设置 is in 编辑, and
  编辑棋局信息 and 设置棋盘大小 are in 棋局. While an engine game runs, only the engine list,
  重启当前引擎 and 关闭引擎 are disabled; the rest of the engine menu stays usable (Java disabled
  the whole menu).
- On macOS the menus are in the system menu bar at the top of the screen, a change from Java,
  which keeps them inside the window. They have the same items in the same order, with check
  marks and enabled states kept current, after the application menu (关于, 服务, 隐藏,
  隐藏其他, 全部显示, 退出 `⌘Q`; 退出 saves and ends like the window's close button). 编辑 ends
  with the system's text editing items (撤销, 重做, 剪切, 拷贝, 粘贴, 全选), which text fields use.
  Items macOS adds by itself (dictation and emoji at the end of 编辑, 进入全屏幕 at the end of 显示
  when the system's language gives its View menu that name) are in the language macOS uses for
  the program: the system's, or the one chosen for the program in System Settings.
  The window bar keeps the mark and the title. A system menu has no red items, tooltips or
  controls inside an item: 落子评价标记's 显示最后多手 asks for its count in a dialog, as on
  Windows; 人机对局(分析模式)'s `?` is an item of its own after its item; an engine's state
  (● ready, ◐ loading, ○ otherwise) follows its name. Item names
  keep Java's key hints, such as 保存(Ctrl+S), but the system menu registers no shortcut for
  Java's items: the keys work as everywhere else. Java's items, 关于 and 退出 first close a menu
  or toolbar popup open in the window, and do nothing while a dialog is open; the text editing
  items still work in the dialog's text fields. `F10` opens the menus as a panel under the window
  bar's mark, with the keys above, and function search shows a menu item there. 窗口 is also the
  system's Window menu: after its own items come 最小化, 缩放 and 前置全部窗口, and macOS lists the
  program's windows there.
- The top and bottom toolbars are each one `Tab` stop: `Left`/`Right` and `Home`/`End` move along
  the bar, `Enter` or `Space` presses the focused button (a disabled one, such as 暂停 outside a
  game, does nothing), and the other keys still reach the shortcuts. The bottom bar's step
  buttons are named after what they do (跳到第一手, 后退10手, …). A click on a toolbar button does
  not take the focus, and a click on the board gives the arrow keys back to the moves.
- Dialogs keep their title and button row in place while the content between them scrolls. The
  close box in a dialog's title is reached by mouse or `Esc`, not by `Tab`. A dialog whose changes
  wait for 确定 has 确定 and 取消 (its close box cancels); one that applies changes at once or only
  informs has just 关闭. `Enter` chooses the main button and `Esc` cancels or closes. The
  affirmative button comes first on Windows and last on macOS; on Linux GTK's
  `gtk-alternative-button-order` decides (off, as on GNOME, puts 取消 first; KDE turns it on),
  and message boxes follow the same order and have the close box too. Unlike Java, a message
  that only informs closes with 关闭 (Java 确定), 关于远程引擎 closes with 关闭 (Java
  退出 / 确定), and 远程引擎设置, 精析设置, 局部精析, 设置显示手数 and 跑谱贡献设置 have a 取消 that
  discards the edits. A dialog opens with the focus on its first control, or on the chosen
  option when that control is a group of choices.

## Main window

- The main window's title shows the game in the middle and Black's win rate, score lead and
  visits at its right end: those of the current position, or of the previous position while the
  current one has no analysis yet (the figures then belong to the move before). Then comes the
  foreground engine, with its search speed
  (搜索/秒) while it analyses; hovering those values names each of them. The speed is measured
  once a second against the visits the same engine process added on the shown position since
  it last began searching that position. It goes at once when the analysis is paused, the
  position has no analysis, or another engine process (also a restart of the same engine)
  takes over, and whenever the engine begins searching the position again: its analysis is
  cleared or recomputed (重算当前局面), the komi, the engine rules or a search parameter such
  as 广度 or 激进度 changes, or a paused analysis resumes — even when the new search at once
  reports as many visits as before. It comes back with the new search's first measure, a few
  seconds later; Java kept the previous speed for up to 5 seconds on a position without
  analysis and measured across a cleared analysis, a new search or an engine switch.
  The players read `[黑] X vs [白] Y`, with the result after them as `(结果:B+R)`; a missing
  name leaves its place empty (`[黑] X vs [白]`).
  In the window bar the title is always one line beside the menus, and the bar keeps its height
  however long the title is. The game (players, result, file name) is centred on the window, the
  file name in a quieter color; a file name that only repeats both players besides digits,
  punctuation and "vs" (the "[Black]vs[White]<number>.sgf" names of Fox records) is not shown
  there. When the bar runs out of room it gives it up in this order: the analysis figures, from
  the last; the file name, which ends in "…" and is left out once only a stub of it would show;
  then the two players ("[黑] name", "vs [白] name"), which share the room the result leaves (a
  side needing less than half keeps all of it) and end in "…"; the result, always whole when
  shown, goes once a player would get less than five characters' room; with too little room
  even then (as at the smallest window, 520 wide), the bar shows no game, the menus coming first.
  Whenever the bar leaves part of the title out, hovering it shows the whole title (over the
  figures, with their names on the next line), and the system title shown by the taskbar or
  window list is always complete, its parts one space apart. Pressing the figures moves the
  window like the rest of the title.
- <a id="main-window-wording"></a>Main window wording follows the newer LizzieYzy Next release (next-2026-11-19.1) in five
  places; the reference commit wrote them differently:
  - the lead under the win-rate bar reads `黑领先 7.3 目` / `白领先 7.3 目`, and `均势` when the
    lead rounds to 0.0 (was `黑领先:-7.3`; with 盘面目数差 it keeps `盘面:` and the number);
  - the previous move beside it reads `上一手(#3) -0.3% -1.9目`: its rank among the candidates
    when it was one, the win-rate change, then the score change when the analysis has one. A
    change that rounds to 0.0 reads `0.0` without a sign and is not drawn in the loss colour
    (was named `最后一手`, with `-0.0` for such a change). That release draws the whole previous
    move larger, green or red by its score change (by the win-rate change without one); here
    each figure keeps the panel's size and a figure below zero takes the loss colour;
  - the actual move's win-rate and score cells in both candidate lists read `99.2 ↓0.1`, the
    value first and its change from the best candidate after the arrow, left out when it rounds
    to 0.0 (was `↓-0.1(99.2)`); the row's loss colour is the same as before;
  - the title's players read `[黑] X vs [白] Y (结果:B+R)` (was `[黑]X vs[白]Y(结果:B+R)`);
  - the game panel's 贴目 drops trailing zeros: `7`, `7.5`, `6.25`, `0` (was `7.0`), and is always
    written in plain digits, so a very small komi reads `0.0000001`, as in Java
    `InfoPanelText.komi`. Only the figure shown there changes: the game info dialog, the toolbar
    field, the score result and saved records keep the komi as before.
- The board shows setup stones, moves, passes, captures, comments, SGF markup (TR/SQ/CR/MA/LB),
  next-move rings, player names, the sub board, the variation tree and the empty winrate graph.
- <a id="main-window-status"></a>The status lines name the engine with its state at the right, 自动分析中 while a record's quick
  analysis runs, 分析中 or 已暂停 otherwise, and under them what `Space` does now (空格 暂停 /
  空格 继续; nothing while the quick analysis runs) above the existing hint line. In the 提子 panel
  the engine dot moves to the 贴目 row with the side to move after it (黑走 / 白走), left of the
  komi, when the row has room beside Black's AI总评分; otherwise the panel is as before (the dot
  before the rules caption) and the side to move is left out. The win-rate bar's two
  percentages follow their side's name (黑 34.7% / 白 65.3%; the percentages alone when the
  section is too narrow for the names). Narrower still (the left column of a window about
  800 wide and taller than 700, or near the 520 minimum), the percentages alone stand Black's
  above White's where the section's height allows, or both get smaller (not under 9 px); where
  neither fits they are left out, the bar alone shows the split and the win-rate graph shows
  the current move's readout on its axis strip instead. On the win-rate graph, a row with no
  room for both scale labels keeps the win rate's and drops the score lead's, and has none
  where the win rate's does not fit either.
  A portrait window, where the board leaves the left column no width, shows no panels there.
  Differences from Java: Java draws the engine, its state and the keys (空格 暂停 / 空格 继续,
  then 按住 X 看快捷键 until the user has once held `X` for over two seconds) as one line on a dark
  translucent band at the bottom left of the window (Java `StatusOverlay.draw`); here they stay
  in the status lines above, and the `X` hint is the existing 按住X键不放查看快捷键提示 line, which
  does not go away.
  Java keeps the engine dot between the two stones and writes the side to move after it there
  (Java `InfoPanelText.drawStatusAndTurn`); here the pair moves to the 贴目 row or the side to
  move is left out, as above. Java writes both names on the win-rate bar however narrow the
  section is; here a narrow section fits or leaves them out as above.

## Settings, help and function search

- Settings available now: reading komi from SGF records, stone sounds on/off, the UI language
  (zh-CN, zh-TW, en, ja, ko, th; applied after a restart, like Java, and the restart prompt is
  already in the chosen language, for 系统默认 the one the system locale gives; the Thai texts this client
  adds to Java's are machine translations no Thai speaker has reviewed yet), and the editing toggles
  (启用双击找子, 启用拖动棋子, 启用点击棋子回看, 显示落子矩形, 显示清空棋盘提示对话框, 标记工具,
  五子棋无提子规则). A setting that cannot be saved is reported in the interface language, with
  the system's reason on its own line, and left unchanged.
- Help > 诊断与日志 shows this client's logs, opens the log folder and exports a diagnostics zip.
  诊断记录 and its four modules (引擎, GTP 摘要, 读盘/弈客, 网络/远程) take effect on 应用 without a
  restart and are saved (config `logging`, all on by default); they decide which summary records
  reach `app.log`. A failed network request is always recorded. 完整日志 is a session, not a
  setting: after a confirmation it writes the chosen scopes (引擎/GTP → `logs/engine-trace.log`,
  读盘/弈客 → `logs/readboard-trace.log`, 网络/WebSocket → `logs/network-trace.log`; none chosen
  means all) until it is stopped (here or with Help > 停止完整日志). The scope choice is saved for
  the next session; while one runs its scopes are locked, and a restart never resumes it.
  Like Java, each full log rolls over at 10 MB or on a new day into `logs/archive/`
  (`<name>.<date>.<n>.log.gz`), keeping 7 days and at most 100 MB of archives per log.
  Diagnostics exports include the active files.
- Help > 清除所有个人数据 clears the recent-record list and the 近期搜索 of 野狐棋谱 and OGS棋谱;
  窗口 > 重置界面位置 resets the saved window placement and last folder and turns the overwrite
  prompt back on. Folders a Java settings import brings over afterwards, in one import or
  several, are kept for the next start; the reset placement does not come back.
- 搜索功能 (the top toolbar button, or `Ctrl+K`, `⌘K` on macOS, with no other modifier) opens a
  search bar centred across the window, a fifth of the way down (Java centres it vertically, which
  left the results only the lower half); it is refused while a text field has the focus (the key
  stays with the field and its input method) and while a dialog, menu or context menu is open.
  The bar stays in place and the results unfold below it: typing searches the Java function
  catalog in every interface language, pinyin and aliases included; 浏览功能, `Up` or `Down` with
  an empty query lists the whole catalog, which the category box narrows. A typed query lists
  its best 50 results and counts all of them. Each result shows its title and Java path; the
  selected one adds what it does, its shortcut, a prerequisite note and, when it cannot be used
  now, why. A click selects, a double click or 打开 or `Enter` (acted on when released, never
  while the input method is composing or on the key that commits its text) opens it, and `Esc`
  or 取消 closes the bar and gives the focus back to the control that had it, unless another
  control was chosen meanwhile. Opening a result does what the Java search does: a setting opens
  综合设置 at its section and focuses its row (2.4 s gold outline) without changing it; a
  navigation or setting entry on a menu or toolbar opens its menu path or shows its toolbar and
  focuses that control with the gold outline, without running it (a markup button also shows the
  标记工具 buttons for this session, as Java does, without changing the saved 标记工具 choice;
  `Space` then clicks a focused toolbar control); a 同步 popup item opens the 同步 popup with the
  item selected, also while 同步 is switched off or sits in 更多; a board context entry explains
  where to right-click and returns to the board; an action or window entry runs, as clicking its
  menu item or button does (上一手 takes back a move during a game like the bottom bar's `<`).
  Some settings that live in a dialog or another window are found too, and opening one shows
  its window with the focus and the gold outline on that control, without changing that control:
  开局广度 and 开局激进度 open 引擎对局 at their row (only for an analysis-mode match; not while an
  engine match is playing or paused, nor while a game against the engine or an AI 陪练 session is
  on, since opening 引擎对局 would end it). Opening 引擎对局 this way does what opening it always
  does: when Black and White name the same engine and the list holds at least two engines, White
  moves to the next engine in the list (the previous one when it is the last), as in Java's
  `NewEngineGameDialog`, and that choice is saved. 分阶段 opens 棋力评估 at that page, on its
  first divider, once the game can be estimated; before that 棋力评估 opens at the page that
  says what to do first (play more moves, analyse the game, or prepare the human-style model), and the entry
  does not count as opened; 训练方式 opens the AI 陪练 setup at that choice (not during an AI 陪练
  game, nor while another game or an engine match keeps AI 陪练 from starting); 打开棋谱后此窗口
  opens the 野狐棋谱, 腾讯棋谱 or OGS棋谱 window at that choice, and counts as opened only once
  the window has put the focus on it; when that has not happened within 10 seconds (for example
  because the window never came up), or a newer request for it took its place, function search
  says the entry is no longer available (原始功能入口已不可用。). While the OGS棋谱 window is
  searching or downloading, its 打开棋谱后此窗口 is disabled, so the OGS entry is marked 不可用,
  with that reason, until the search or download ends. 姓名旁胜率 shows or hides the win rates
  beside the player names, as clicking the names does, and can be used only while the names
  show under the board.
  Entries this client does not provide yet, or that the current state refuses (no engine, no
  KataGo, no edit to restore, a whole-game analysis running, switching, restarting or closing
  engines during an engine game, …), are marked 不可用 with their
  reason and cannot be opened. `Ctrl+K` from the 浮动主棋盘 window gives the main window the keyboard for
  the bar; `Esc` or 取消 then gives the keyboard back to the 浮动主棋盘 window. While the bar or
  any other dialog is open, the workbench shortcuts and the floating
  boards' mouse input are inactive. Below a 900 px wide window the toolbar button shows its
  icon only.
- 快速启动 (shown in the menu bar while 综合设置 > 显示快速启动 is on; off by default): one item
  per saved outside program, by name, then 设置. Choosing a program starts its command at once,
  without asking or waiting; the command is split and its relative paths and working directory
  are resolved like an engine command. A program that cannot be started shows 运行失败!. 设置 opens
  快速启动设置: click a row of the 30-row table to edit it (a row past the list adds a program),
  or move to it with `Up`/`Down`, `Home`/`End` in the table (one Tab stop); until a row is chosen
  the form and 保存 are off and the heading says to choose one. Type 名称 and 命令行 or pick a
  file with 自动生成 (on Windows only `.jar`, `.exe`, `.bat`), and 保存; 删除 removes it,
  上移 / 下移 / 置顶 reorder. Every change is saved at once, empty commands
  are dropped, and nothing is started while editing, importing or starting the app.
  自动生成 names the entry after the picked file and writes its path as the command, in quotes
  when the path holds a space or a quote character, so the picked file is the program that
  starts. Unlike Java, which always writes the bare path: there the command is split at the
  space and the picked program does not start (usually 运行失败!) until the quotes are typed by
  hand. Any other path is written bare, as in Java. A path holding both `"` and `'` is written
  as it is and needs its quoting typed by hand. Commands typed by hand or imported are split as
  before.
- 帮助 > 关于 opens 综合设置 at 关于 (also reachable from its navigation and function search):
  the product name, the running version (the same as in the window title), a note that this
  client is migrated from LizzieYzy Next (Java), and 项目主页 / 发布下载 / 问题反馈 buttons that open
  this project's GitHub repository, Releases and Issues pages in the system browser. Java's feature
  cards, QQ group and 查看更新 button are not shown.
- 初始化设置 is the first-use guide: a stepped dialog over the main window in the frame of 引擎设置
  (step list, page, footer). It opens by itself after the main window shows when this client has
  no settings yet, and goes on at the step reached after a restart or a crash until it is finished.
  Steps: 开始 (the language, and whether the settings come from LizzieYzy Next or start fresh),
  导入设置 (the [LizzieYzy Next import](settings-and-data.md#importing-lizzieyzy-next-settings), shown only when importing: what comes over by kind
  with a short summary, 需要留意, then the questions to answer — each engine with a password or
  key, the other remembered credentials, the program folder, replacements, the saved games — with
  the engine table folded under 引擎明细; the report after the import is the Help dialog's), 引擎 (the
  engines there are, the default one being the one marked, else the first, as the engine starts
  it; each tagged as starting correctly, failed to start or not checked, the last for one this
  session never started — remote engines are not started to find out — and the commands shown
  with their credentials masked; or this computer and four ways to get one: download the
  recommended package and weight, an existing KataGo, a downloaded package, or later; while this
  computer is still being detected an existing KataGo is proposed, and the download once its
  recommendation arrives, unless the user chose a way), 规则 (KataGo's startup rules; while they are
  unset and no import brought them, preselected by the interface language: Chinese 中国规则 2002,
  Japanese and Korean 日本规则, others none), 界面主题 and 棋盘与棋子 (applied as they change, with a
  live preview; Black's and White's own pictures each on its own row, 其他图片… showing them while
  chosen, as 设置 > 主题),
  胜率图 (the 胜率图设置 items and the 胜率(目数) perspective, with a sample graph and its legend;
  已导入 marks the rows the import took over — after a restart midway what it took over is no
  longer known, so nothing is marked), 分析习惯 (the rows of Java's quick settings form
  other than the language) and 完成 (what each step left set and where to change it later; a
  stored time limit of 0 reads as 9999 minutes). Each other page saves with its main button,
  which Enter in a field also presses; 上一步 keeps the values entered. 引擎 goes on only once
  确认引擎配置 applied the profile (取消 in either question keeps the page) or with 以后再设置. A
  language change asks, in the new language, to restart now; the restart ends the program as 退出
  does (running saves, the exit automatic save and the window placement are written first) and
  comes back to the step it was made on. The download runs in the background (closing the guide
  does not stop it): the weight, then the package, whose check as it is installed already has the
  weight for the CUDA probe a driver may need (a package not checked with it is checked again with
  the weight); the engine is then added, made the default and started, without 确认引擎配置. A
  failure is shown on 完成 and in 引擎设置 and is not retried; engines added in 引擎设置 after it
  are listed on 引擎 with their state. While the guide is in progress no engine starts by itself:
  not after its import (引擎 shows the imported engines as not checked) nor when the program starts
  midway (a language restart, a quit); only the user's own choices on 引擎 start one (the finished
  download, 确认引擎配置 with 立即切换). Finishing, skipping or closing the guide then starts the
  startup engine once, as a program start does, unless one runs already. 跳过引导, the close box
  and Escape ask first and end the guide; what was saved stays. 规则 applies the rules as the
  规则面板's 确定 when a KataGo is ready and goes on once KataGo reads them back; a refusal, no
  answer within 10 seconds or a replaced engine keeps the page with the reason, and 下一步 tries
  again. Without a ready KataGo it saves them, and the engine takes them as it starts. Tab and
  Shift+Tab stay in the guide; the focus starts on the page's first control.
- 设置 > 初始化设置 opens the guide again from 引擎, every step free and showing the current
  settings, with the language at the top of 界面主题 (a language change there reopens the guide at
  界面主题 once after the restart, leaving it finished); 关闭 ends it at once. 分析习惯 keeps Java's
  form rules: 加载默认设置 changes only that page (an empty 计算量 field keeps the saved visit
  limit); a field that is not a whole number is marked with its reason under it and keeps the page
  (a time or visit field whose switch is off is not checked; an edit clears the mark); a time limit
  of 0 or less entered, even a 0 cleared and typed again, is saved as 9999 minutes as in Java (a
  saved 0 whose field is left untouched stays 0), and negative candidate / variation limits as 0
  (no limit). 胜率图's range field likewise needs a number. While a mode refuses one of the rows
  (for example the analysis limits while 野狐 AI 直连 holds the engine), the page shows that mode's
  notice and saves nothing. Java's 界面样式 row (Swing look and feel) has no counterpart here.

## Board display and panels

- Board display (显示 menu, keys, bottom bar and the top 选点 黑 / 白 boxes, Java defaults; the
  settings are saved and taken over by the LizzieYzy Next import):
  - 坐标 (`C`): a smaller board margin when off; 坐标格式 (综合设置 > 对局与操作): normal, with I,
    野狐 (with I, rows from the top) or numbers from the top / bottom; their size and weight are
    the theme's 棋盘坐标 (主题外观, below). 显示名字 puts the player names under the board; a name
    longer than its half of the board ends in "…" after whole characters.
  - Clicking the player names under the board (on the main board or 浮动主棋盘) shows both sides'
    live win rates beside them, Black's left of the stones and White's right of them, to one
    decimal and adding up to 100 (the statistics bar's reading: the current position's analysis,
    else the one or two positions before it); "--" for both while none of them has been analysed.
    Another click hides them; the click also works during AI 陪练, as in Java. Hidden by default,
    remembered for the next start, and taken over from LizzieYzy Next (`show-name-winrates`).
    In 双引擎模式 the right board's names show the same win rates and follow them as they change.
    While they show, the names give up the room of
    the widest reading ("100.0%") and are cut with "…" sooner, so a changing win rate never moves
    them. A click that falls on an intersection stays a board click, and a right click on the
    names does what it did. Unlike Java, whose names shifted with the width of the win rate,
    each win rate sits next to the stones and the names stay put.
  - 手数: 不显示 / last 1, 5, 10 / 全部 / 自定义, 总是从1开始显示, 分支内从1开始 or continuing
    the total, 分支内总是显示所有手数 (`Ctrl+M`), 分支面板上的手数; `M` and the bottom bar cycle
    全部 → 最近1手 → 不显示. Numbers are worked out by the core: a branch starts at 1 only if it
    was played (or the record was opened) while 分支内从1开始 was on, an SGF `MN` renumbers, captured
    stones lose their number, setup stones take none.
  - 落子评价 (`Alt+M`, toolbar button with its popup): marks of the last move, the last n or all
    moves, judged by score, win rate, both or automatically, from the analysis of the positions
    before and after each move; a move without that analysis gets no mark. They show while move
    numbers are off. 原棋盘不显示评价标记(棋盘同步时) hides them on the 棋盘同步工具 float board only.
  - 推荐点: win rate / visits / score rows and their order (自定义信息顺序, with Java's preview),
    score as difference, order badges, red maxima, white text for White, no refresh under the
    mouse, the variation on hover (`Shift+F`), delayed candidates, replay interval (`R` replays
    the hovered variation step by step); `F` hides the candidates, holding `Z` hides them until
    released.
  - 综合设置 > 引擎与分析: blue ring on the best candidate, colour concentration, White's text
    and badges in white, circles for candidates beyond the limit (otherwise those are left out,
    except one that just dropped out, for 3 s), the low-visit ratio, PV visits on the hovered
    variation (last move or every move, above a threshold; KataGo is asked for `pvVisits`) and
    removing captured stones in variations.
  - 设置自动播放 (`Ctrl+A`, bottom bar 自动播放): main board (one move every n seconds, or the
    best move), sub board (its variation one move every n ms) and branch replay on hover (with
    the whole variation first for n seconds). As in Java, the two best-move switches apply at once
    (取消 does not undo them) and say so under their names; 确定 applies the rest.
  - 下一手 (`J`: 详细 → 简易 → 不显示): 详细 shows the record's next move with its result and a
    good / questionable / bad colour once both positions are analysed (minimum visits setting);
    hovering it shows that move followed by the next position's best variation.
  - 策略网络 (`T`) shows the candidates' priors (no hover variation meanwhile); 纯网络 (`H`) asks
    the engine for its raw network
    (`kata-raw-nn`, or `heatmap` for Leela Zero) instead of analysing: the policy of every empty
    point and the raw win rate line; with KataGo a second `H` adds the ownership (纯网络形势: five
    styles), a third returns to the analysis. A raw result is only shown for the position it was
    asked for.
  - 小棋盘设置: the sub board shows its own candidate's variation (click / right click / wheel,
    paused while the pointer rests on it with 小棋盘不刷新), the first-instinct (prior) or
    after-calculation (visits) heat map, or the stones only.
  - 分支面板上的手数 writes the variation tree's move numbers in a column at the panel's left,
    one per row (every node of a row is the same move), the current node's row in bold; the
    column stays in place when the tree scrolls sideways or the whole-tree layout moves left.
    A change from Java, whose number beside every node ran into the next branch's nodes: the
    numbers count the record's moves, without 分支内从1开始 or an SGF `MN` renumbering (the
    board still follows them).
  - Two changes from Java: a pass inside a branch keeps the branch's count, and setup stones
    right after the root no longer start the count at 2; 纯网络形势 > 小方块 has its own effect
    (Java read the KataGo-estimate setting there); 设置自动播放's 落子最佳选点 shows its own setting
    (Java filled it from the other check box).
- Workbench panels (窗口 > 面板, Java shortcuts): 小棋盘 (`Alt+Z`), 胜率图 (`Alt+W`), 评论/问题手面板
  (`Alt+T`; disabled in 双引擎模式; 思考 and 四方图 show it only in a panel arrangement), 分支面板 (`Shift+G`), 选点列表面板 (`Alt+G`), 信息面板 and 状态面板
  show or hide their panels and are remembered; 放大小棋盘 (`Ctrl+F`) and 放大胜率图 (`Ctrl+W`) use
  Java's enlarged layouts (the large win-rate graph hides the list and, with the variation tree
  shown, the sub board until it is left again), 总在最前 (`Ctrl+Z`) keeps the main window on top.
  On macOS `Command` also works for `Ctrl+W` / `Ctrl+F`; `Ctrl+Z` takes the Control key only, as in
  Java. The panels sit where Java's fixed in-frame layout puts them for
  each combination, until a panel arrangement says otherwise (窗口 > 面板 > 编辑面板布局…, see
  [Panel arrangement](#panel-arrangement)). Dragging the board's left or right edge moves the board, dragging the
  comment's top edge changes its height (at least 68 px) and dragging the line between the
  variation tree and the list shares that column (the list keeps at least 36 px); a drag is
  saved when the button is released and `Esc` cancels it. A drag belongs to the layout it started
  in: switching layouts while the button is held (`Alt+1`–`Alt+9`, for example) ends it unsaved. Without an arrangement, where 编辑面板布局…
  is available, the line between any other two neighbouring panels of a column can be dragged
  too; doing so saves a panel arrangement (see [Panel arrangement](#panel-arrangement)). `[` / `]` (窗口 > 主棋盘/界面位置) move the
  board one eighth of the free width; 面板 > 恢复默认面板尺寸 restores the default sizes. In a small
  window or at a large interface font the list keeps each column wide enough for its header and
  figures and scrolls sideways, and the win-rate graph scales its readout down to fit its width
  instead of cutting it. Holding
  `X` shows Java's key list over the workbench until the key is released; moving over the board,
  the variation tree or the list returns the keyboard to the workbench unless a comment is being
  edited. 工具栏 > 顶部工具栏 is 分开 (the second toolbar row), 合并 or 不显示 (no toolbar row, as in
  the fixed Java build). Its 自定义内容 items show or hide each group of the row, as in Java:
  独立/合并工具栏按钮 (off by default), 基本按钮, 落子工具, 强制计算工具, 对局控制, 激进度, 广度, 选点显示控制,
  规则, 参数, 棋盘 and 存档 (on by default), and 单步分析限制(时间)(秒), 单步分析限制(计算量), 候选点上限,
  选点分析控制 and 选点信息控制 (off by default). Each choice is saved at once and taken over by the
  LizzieYzy Next import. 激进度 and 广度 are the same choices as the 引擎参数 window's 在工具栏中控制,
  need no engine to change and only show their group beside a KataGo engine in front. 对局控制
  still follows the game state while shown, and 死活 has its own item. This product adds items,
  on by default and not part of the import, for the row's controls Java gave no switch: AI 陪练,
  AI 解说, 贴目 (the field alone), and 在线棋谱, 棋力评估 and 一键设置, which also need 基本按钮 on;
  a capsule whose controls are all hidden takes no room. 独立/合并工具栏按钮
  puts a ▲ button first in the row that switches it to 合并 (the same setting as the menu).
  自动换行(仅独立显示时), on by default, lets the row wrap as long as the workbench keeps at least
  half the window's height. When wrapping would leave it less, or with 自动换行 off, the row stays
  one line: the first control that does not fit and every one after it move to a panel opened by
  the 更多 button at the row's end. They are the same controls there, and the panel scrolls when
  it is taller than the room below; `Left`/`Right` go on from the row into the panel and back
  (past either end of the row, or with `End`, they open it),
  `Enter` on 更多 opens it with the focus on its first control, and a button in it, a click
  outside, `Esc`, `Tab` or the focus leaving both 更多 and the panel closes it (a button that
  opens a popup leaves it open under the popup, and closing the popup returns to that button).
  Function search opens the panel for a control it
  holds. 棋盘 opens 设置棋盘大小. The optional groups add the
  限制: 时间 / 计算 / 候选点 fields, 分析: 黑 / 白 and 选点 胜率 / 计算量 / 目数 to the row. The limit
  fields write 综合设置's analysis limits on every edit (digits only; an empty field keeps the
  value); 候选点 is 综合设置's 候选点上限 (0 shows every candidate), so the board shows at most that
  many candidates as soon as it is typed, and each field shows a change made in 综合设置. Quick
  edits in a row build on each other: the last value typed counts, and an edit to one field does
  not undo another field's edit that is still being saved. When the program refuses an edit
  because another feature holds the engine (for example while 野狐 AI 直连 uses it), a message
  says so and the fields show the saved values again; a later edit to another field does not
  save the refused value with it. The 选点
  boxes are 显示 > 推荐点's win rate / visits / score items. Function search shows
  a hidden group for the current run without saving it. 底部工具栏 is 显示 or 不显示; Java's obsolete
  Chinese-only 详细工具栏 is left out (its controls are in the top and bottom toolbars and the
  自动分析, 自动播放, 人机对局 and 引擎对局 dialogs), and a Java profile that used it imports as 显示.
  <a id="bottom-bar"></a>Its 自定义内容 items show or
  hide each bottom-bar button, as in Java: 同步, Kata形势 (with a KataGo engine), 自动分析, 纯网络,
  分析, 设为主分支, 清空棋盘, 删除, 手数, 坐标 and 自动播放 (on by default), 打开, 保存, 终局点目,
  选点列表, 刷新, 试下, 返回主分支 and 落子评价 (off by default), and 超级鹰眼 (off by default only when
  the top toolbar and its second row were both shown at start), and this product's own 远程算力 and
  更新官方权重 (on by default, not part of the import). Each choice is saved at once and
  taken over by the LizzieYzy Next import. The buttons keep Java's places, except that the
  navigation reads |<, <<, <, the move number field, 跳转, >, >>, >| (see
  [the differences from LizzieYzy Next](differences-from-lizzieyzy-next.md#differences-from-lizzieyzy-next)); those that do not fit
  go to 更多, whose popup runs them; the navigation stays whole on the bar, so in a narrow window
  自动播放 and then the left buttons go to 更多 first. 打开 / 保存 act as 文件 > 打开 / 保存 (保存 overwrites the
  record's own file, otherwise asks for a name), 选点列表 as `U`, 落子评价 as `Alt+M`, 终局点目 as
  `Ctrl+Q`, and 刷新 lets the current move's stored result give way and searches the move again
  while analysing. Function search locates a bottom button that is switched off or does not fit in
  the 更多 popup, without changing the saved choice. `Shift+X` and 设置 > 综合设置
  open 综合设置 at 棋盘与显示, whose 启动时加载 rows
  (窗口总在最前, 显示快速启动, 显示状态面板, 显示小棋盘, 窗口标题显示胜率) apply with 保存设置. Panel
  sizes and the bottom toolbar mode are window placement (`persist.json`),
  cleared by 重置界面位置. When 综合设置 is too narrow for its section list beside the page (the
  smallest window, or a large 界面字体大小), the search field moves above the page and the section
  list becomes a column of icons, each named in its tooltip, so the page keeps the room for its
  rows. While 综合设置 is open, however it was opened, no engine analyses; when
  the dialog closes (保存设置 or 取消) analysis goes on as before: a game, an engine match or
  自动分析 continues, and analysis the user paused stays paused.

## Appearance and layout

- Appearance (Java defaults; saved and taken over by the LizzieYzy Next import):
  - 设置 > 主题 opens 综合设置 > 主题外观: the theme (默认 plus the bundled Java 经典, Java 柔和,
    sabaki, yasnaya, Megapack, Custom and Fast, this program's 日式榧木, 胡桃木 and 云子 (below),
    and the user's own), a preview of the edited background, board and
    stones, line widths, the stone shadow (its size a percentage of the stone radius), the three fonts (计算量及其他字体, UI 字体, 胜率目数字体;
    Lizzie默认, 系统默认 or a system font), the board and the stones (below), pure-colour
    background / board / stones and the image files of every theme, 默认 included (Java fixes the
    default theme's images; its relative paths are read from the themes folder, as Java reads them), the background
    blur (as in Java it blurs the panels only when the glass effect is off: `glass-effect-level`
    0 in an imported Java configuration; the default level 1 draws the
    frosted glass, level 2 the liquid glass, both with the theme's imported glass colours and
    blur radii), the graph, comment and best-move colours, the comment font size, the
    last-move marker (圆圈, 三角, 实心, 无), the comment-node colour, the 错误节点 thresholds and
    colours (添加 / 删除 / 重置), 同时考虑胜率与目数 and 棋盘坐标 (below). The edits apply with 保存设置 and are
    dropped by 取消. As in Java, 重置 saves the whole dialog with the default 错误节点 rules and
    reopens it, and 添加 (a new theme) and 删除 take effect at once and reopen the dialog,
    dropping unsaved edits on the other pages; the 当前主题 row and 删除's confirmation say so
    first, and 删除 is in red. A new theme's name must differ, ignoring letter case as Java
    compares, from every listed theme, from 默认 and from every bundled theme (also a deleted one),
    and from the names the list shows for them (Java 经典, Java 柔和, 日式榧木, 胡桃木, 云子) in any
    interface language. Saving a named theme writes the page's values
    over that theme's `theme.txt` and keeps the keys the page does not edit, as Java does, but only
    when a value differs from what the theme holds: Java's 确定 writes it every time, so choosing a
    theme and saving it unedited would give a bundled theme a copy that no longer follows it.
    Bundled themes are read-only: deleting one hides it (its name stays taken), and edits are kept
    as the user's copy, the folder of its name in the themes folder. A folder named like a bundled
    theme in another letter case is that theme's copy on every system, as it is on Windows and
    macOS (`custom` lists, saves and is deleted as `Custom`); user theme folders whose names differ
    only in case, where the file system allows both, stay two themes, as Java lists them.
    The live preview shows the background the workbench would draw (for the default background,
    the wallpaper of the colour mode and 界面主题 chosen on the page) and falls back to the pure
    colour when an image path cannot be read.
  - 棋盘坐标 (线条与字体, last row) sizes the coordinates around the main board 标准, 大 (140%) or
    特大 (200%) and can make them 加粗. Larger labels widen the board's margin by 60% of their
    growth (1.24 times at 大, 1.6 times at 特大), so the board itself gets a little smaller in the
    same panel; 标准 without 加粗 draws exactly as before. The values belong to the theme: a theme
    that has its own (every named theme saved on the page) uses them, any other follows the
    默认 theme's, which are the global ones. They apply to the main board, 浮动主棋盘 and the
    boards of 双引擎模式 and 思考模式. A size other than the three reads as 标准 (Java draws any
    stored percentage from 100 to 200). Taken over from LizzieYzy Next (`coordinate-size`,
    `coordinate-bold` in the global settings and in themes).
  - Java 经典 is a bundled theme holding Java's own default values and images, Java 柔和 one with
    the same values and images that draws the move-rank marks and the region selection in Java's
    Morandi colours (the LizzieYzy Next import chooses it for Java's Morandi palette, below). Like
    every theme they choose the board, the stones, the analysis marks and the background picture,
    and keep the comment and chart colours a theme saved; the interface's other colours, and the
    wallpaper shown for the default background, come from the 界面主题.
  - 界面主题 on 主题外观 (not in Java) chooses the colours of everything but the board, the stones
    and the analysis marks, for light and for dark separately; 外观模式 picks which of the two is
    shown. Each is a tile drawn in its own colours, the one shown now badged 正在使用. Light:
    现代 (the program's own warm wood tones; the default), 银灰 (Java's default looks, its 经典配色:
    light grey bars, white controls and menus, the teal accent, Java's grey metal wallpaper under
    panels as dark as Java's glass, Java's comment background, Java's colours for the win-rate
    graph, the variation tree and the stones' markers, and Java's white candidate list) and 莫兰迪
    (Java with 经典配色 off, its Morandi palette: 银灰's stage and accent under warm grey bars,
    cream dialogs, menus, fields and table, charcoal text and hairlines, and Java's Morandi colours
    for the candidate list's loss levels). Dark:
    暖木夜 (the program's own dark set in walnut tones; the default), 石墨 (Java's Apple-style UI,
    its one dark interface: near-black bars, dark dialogs and menus, Java's light teal accent,
    selection and status colours, over Java's grey metal workbench) and 墨蓝 (a cool dark set in
    ink-stone blue over the program's linen in that colour). They are saved with the page; a
    settings file from before 界面主题 existed starts with 银灰 under Java 经典, 莫兰迪 under Java
    柔和 and 现代 otherwise, so the interface looks as it did. Changing 外观模式 or 界面主题, from
    显示 > 外观主题 or on the page, leaves the theme's file as it is. Every window follows at once
    and opens on the chosen colours' ground. The windows that draw their own title bar (the main
    window, 在线棋谱 and the 弈客 web window) show it in the theme's colours on every platform,
    including Windows 10; the native title bars of the other windows and system dialogs follow
    外观模式 (macOS title bars not yet checked on a Mac).
  - 日式榧木 (`kaya`), 胡桃木 (`walnut`) and 云子 (`yunzi`) are bundled themes of this program,
    not Java's: a pale straight-grained board with matte slate black stones and clam-shell white
    stones; a mid-brown walnut board with matte stones; a bamboo board with yunzi stones (a green
    rim on the black, a warm white). Their boards are Poly Haven veneer textures (CC0) and their
    stones are drawn by `tools/textured_themes.py`, which regenerates the folders. Each stone has
    several pictures (`black0.png` to `black3.png`, `white0.png` to `white7.png`), which 立体棋子
    spreads over the board. Their other values are Java 经典's.
  - 立体棋子 on 主题外观 (not in Java; on by default) applies to every theme and is not stored with
    one. Each stone, a picture or 纯色, is lit from the upper left: a highlight up left, a shade down
    right and a rounded edge. Each point also shows one of sixteen fixed looks: the picture turned
    by up to 25° and the highlight and shade a little stronger or weaker, so stones of one picture
    differ from point to point while a repaint or a move elsewhere changes none of them. With the
    stone shadow on, each stone casts a dark contact shadow and a soft shadow to the lower right
    instead of Java's shadow; all shadows go under all stones, and the shadow size scales both. A
    stone picture named `<name>0.<ext>` with `<name>1.<ext>`, `<name>2.<ext>` ... beside it (in a
    theme folder, or a bundled theme's) has those as other pictures, read up to the first missing
    one and at most 16 in all; each point keeps the same picture as moves are played. Off, stones
    and shadows are drawn as in Java. The preview on the page and the sample in 初始化设置 follow
    the switch; the small board, which draws plain stones as in Java, does not change.
  - 棋盘 and 棋子 on 主题外观 are chosen from thumbnails: every board and stone set the program
    ships (默认, sabaki, yasnaya, Megapack, Custom, Fast, 日式榧木, 胡桃木 and 云子; a picture two bundled themes share
    shows once), 纯色, and 其他图片…, which opens the file chooser; the paths stay editable for
    typing one. A choice belongs to the theme being edited. A shipped picture is saved by its
    address (`/themes/<theme>/<file>`, `/assets/board.png`), or by its file name in its own
    bundled theme, so that theme's `theme.txt` keeps Java's value; Java reads such an address as
    a missing file and falls back as it does for any image it cannot read. A bundled theme whose
    folder holds the user's own picture under a shipped picture's file name shows that picture
    (as Java reads it) as 其他图片…, and choosing the shipped one saves its address.
  - 界面颜色 on 主题外观 (not in Java) sets four colours of the light interface themes per theme:
    条栏底色 (window bar, menu bar, toolbar, bottom bar and the button strips of the other
    windows), 按钮底色 (buttons, fields, menus and the bars' capsules; dialogs and tables take a
    shade between the two), 强调色 (primary buttons, selection, switches, focus ring) and 文字颜色
    (text and icons, with separators, hover shading and the secondary text steps derived from it).
    A colour left unset, or reset with 恢复默认, keeps the light interface theme's own; nothing
    checks contrast, the colours are used as chosen. The dark interface themes show as they are.
    All windows follow at once. The workbench's panels, the board and the stones keep their own
    colours, and the danger red stays. A named theme stores them in its `theme.txt`
    (`ui-chrome-color`, `ui-control-color`, `ui-accent-color`, `ui-text-color`, which Java
    ignores) and does not take the 默认 theme's.
  - A theme's `glass-corner-radius` other than Java's default 12 rounds buttons, fields, lists
    and popup menus as Java does (an arc of at least 8, a corner radius of half of it);
    `glass-panel-shadow-color` is kept with the theme and, as in Java, nothing draws it.
  - 显示 > 外观主题: 棋盘风格 日式 / 中式经典 (corner markers instead of star points, Chinese
    numerals counted from the nearer edge as coordinates) and a custom board image (scaled to
    cover the main board under a light shade; the sub board keeps the theme's board) with its 清除
    entry. 外观模式 (跟随系统 / 浅色 / 深色, default 浅色; also on 主题外观 and in 功能搜索) applies
    at once; 跟随系统 switches with the system's light or dark setting while the program runs. The
    LizzieYzy Next import takes Java's Apple style (`is-apple-style`) on as 深色 with 石墨 and
    莫兰迪 (Java turns its Morandi palette on with Apple style), and off as 浅色. Its Morandi
    palette (`use-morandi-colors` on, 经典配色 off) imports as 莫兰迪; with Java's default theme it
    also chooses the theme Java 柔和, which receives the imported theme values (the 默认 theme
    keeps them too; a Java 柔和 folder of the user's own is replaced with them, after the
    confirmation every replaced theme asks for, even when they are Java's defaults), and with a
    named Java theme that theme stays chosen.
  - 设置 > 界面字体大小 (12, 16, 20 or 自定义 12-20) sets, from the next start, the interface's
    type: captions at that size and body text 1 px larger on macOS and 2 px larger on Windows and
    Linux (13 and 14 px at the default 12), in the menus, toolbars, panels, the main 选点 list and
    dialogs; also the toolbar icon size (16, 20 or 24), the list rows and fonts of 超级鹰眼 and
    the 选点列表 window, and the type of the 野狐棋谱, 腾讯棋谱 and OGS棋谱 windows, whose table
    rows grow with it and whose search field goes under its name when the line is too narrow.
    Outside Chinese a size above 12 first warns that some text may not fit.
  - The fonts follow the UI language: Japanese, Korean, Thai and Traditional Chinese text fall
    back to that language's fonts. 超级鹰眼's charts and lists use the theme's fonts.
  - The variation tree colours nodes by the 错误节点 rules and rings commented nodes in the
    comment-node colour; the win-rate graph uses the theme's line, miss-line, score-line and
    blunder-bar colours and widths. A change from the earlier versions of this client: the
    graph's unanalysed stretches and blunder bars now use the theme colours Java shows (dark blue
    and pink by default) instead of light grey and graded bar colours, and the comment panel
    background is Java's (0,0,0,200) instead of a slightly darker black.
- Layouts (布局): the workbench is always in exactly one layout, and what it shows is that
  layout's definition: its format (版式), which panels show and how (放大小棋盘, 放大胜率图, 浮动小棋盘),
  the panel arrangement and the panel sizes with the board position. There are seven built-in
  layouts, one per format: 默认 (`Alt+1`), 经典 (`Alt+2`), 精简 (`Alt+3`), 思考 (`Alt+4`), 四方图
  (`Alt+5`), 双引擎 (`Alt+6`) and 浮动双棋盘 (`Alt+7`), applied from those keys and 窗口 > 布局;
  and the user's custom layouts, whose first two are `Alt+8` / `Alt+9` (nothing happens when there
  is no such layout).
  - Every change made on the workbench goes into the current layout's definition, and only there:
    showing or hiding a panel, 放大小棋盘 / 放大胜率图, the board position (`[` / `]`), a divider
    drag, 完成 in the panel layout edit mode, 恢复默认面板尺寸 and 浮动小棋盘 (`Alt+A`). Applying
    another layout and coming back shows the layout as it was left. The settings that are not part
    of a layout stay the same in every layout: the toolbars and the menu bar, 总在最前, the win rate
    in the title, the other separate windows (浮动主棋盘(保留原棋盘), 超级鹰眼, 独立选点列表, the large
    win rate) and the comment panel's control bar. A change that cannot be written keeps the
    previous layout and says so.
  - A built-in layout remembers its changes. Until it is changed it shows Java's entry values for
    that mode (经典 hides the status lines; 思考 and 四方图 start without the comment, which can be
    shown there like in any other layout); 双引擎 shows no comment and its comment item is
    unavailable.
  - 精简 keeps a panel shown there instead of leaving for 默认 as Java does.
  - The layouts are stored in `config.json`; `persist.json` keeps no panel sizes or arrangement any
    more. Applying a layout of another format starts or stops the second engine as entering
    双引擎 always has.
  Choosing 默认, 经典, 思考, 四方图 or 双引擎
  keeps the window's size: these layouts fill any window. 精简 and 浮动双棋盘 still size an
  unmaximized window: 精简 makes the workbench (between the window bar and toolbars and the
  bottom bar) square so its board fills it, 浮动双棋盘 makes it 0.65 times as wide as it is high
  but no narrower than the window's 520 px minimum width allows (a 900 px high window gives a
  520×613 workbench); maximized windows keep their size.
  Outside 默认 and 精简 the panels keep the size 默认 gives them (the same text size) and the
  boards take the rest, every board and card lined up with the workbench's edges and with each
  other. The width set aside for the panel column is 0.4 of the workbench's height (280 to
  380 px) and, with 选点列表 shown, no narrower than the list's columns need in the interface
  language and font size, so the list does not scroll sideways unless that exceeds 380 px. When
  the workbench's height limits the boards, the width they leave goes to the panel column, so no
  background strip is left over: a 1920×749 workbench gives 经典 a 546 px column and 思考 or
  四方图 a 670 px one.
  经典 (also 放大小棋盘 in 默认) puts one column of panels (提子, 胜率, 选点列表 and whichever
  others are shown) at the far left, the win-rate graph above the enlarged sub board next to it,
  and the main board at full height on the right. In a narrow workbench the middle gives way
  first: the main board is never narrower than the graph and sub board beside it, and the panel
  column keeps its width. 思考 shows the plain position (stones, move numbers and marks, no
  candidates or variation) in a square left of the main board, the same size and level with it;
  四方图 shows four sub boards in that square with the 1st-4th candidates' variations, the
  fourth switching to the heat maps or 仅棋盘棋子 when that sub-board mode is set. In both the
  win-rate graph runs under the two squares and a full-height column on the right holds 提子,
  胜率, the variation tree and 选点列表 (or the comment).
  Each of the four takes its own clicks (next / previous candidate) and wheel (variation
  length). The floating boards paint with the current theme and pass presses, hover and the
  wheel to the workbench; a board popup opened from the floating main board appears in the
  main window.
  浮动主棋盘 (`Alt+Q`) and 浮动小棋盘 (`Alt+A`) are independent board windows with remembered
  bounds. Their close, 置顶 and 锁定 buttons at the top left show on hover or when one of them
  has the keyboard focus (`Tab`), are named in the interface language, and are pressed with
  `Enter` or `Space`. Closing the floating main board in 浮动双棋盘 applies 默认; closing the floating
  sub board brings back the in-frame sub board. 浮动棋盘模式's items act as in Java on the layouts:
  浮动主棋盘 applies 浮动双棋盘 with the sub board in the frame and the floating sub board closed;
  浮动小棋盘 applies 默认, turns its in-frame sub board over, opens the floating sub board and
  closes the floating main board (earlier versions of this client stayed in the current mode);
  额外浮动棋盘 applies 默认, opens the floating sub board and opens 浮动主棋盘(保留原棋盘). What they
  change goes into the layout they apply. 面板 > 浮动主棋盘 in 浮动双棋盘 applies 默认 and toggles the
  floating main board there; when 默认 cannot be applied now (during AI 陪练) nothing changes and
  the floating main board stays.
  窗口 > 布局 lists the seven built-in layouts with Java's item texts (默认模式(Alt+1) to
  浮动双棋盘(Alt+7)), then the custom layouts in their order, the first two marked `(Alt+8)` /
  `(Alt+9)` (a long name is cut short with an ellipsis, its tooltip has it whole), with a check
  mark at the current layout; the list follows every change of the layouts, in the macOS system
  menu bar too. After them come:
  - 恢复<layout>的初始设置 (for example 恢复默认模式的初始设置): puts the current built-in layout
    back to its initial definition, saved at once, and a notice says so. It is available only
    while the current layout is a built-in one that was changed; otherwise its tooltip says why.
  - 另存为新布局…: asks for a name (filled with "<current layout> 副本"; an empty name cannot be
    saved), saves the current layout's definition as a new custom layout at the end of the list,
    with 应用时恢复窗口位置 off and no recorded windows, and applies it; a notice names it.
  - 编辑面板布局…, the same item as 面板 > 编辑面板布局… (see
    [Editing the panel layout](#editing-the-panel-layout)).
  - 布局设置…: opens [布局设置](#layout-settings) with the current layout selected.
  `Alt+8` / `Alt+9` apply the first and second custom layouts of the list (they follow its order;
  nothing happens when there is no such layout). Function search finds each custom layout by its
  name and opens 窗口 > 布局 at its row without applying it. A custom layout
  can record the bounds of the main window and of its own floating boards (the floating sub board,
  and in a 浮动双棋盘 layout the floating main board that is its board); with 应用时恢复窗口位置 on
  it puts those windows back there when applied, and moving a window does not change the record.
  The window-wide 浮动主棋盘(保留原棋盘) beside another format's board is not part of a layout:
  it is neither recorded nor restored (see
  [Layout settings](#layout-settings)). 面板 > 可视化面板设置 also opens 布局设置 with the current
  layout selected. Java configuration import: Java's mode and classic
  flag choose the current built-in layout, Java's panel flags and panel sizes go into it (panel
  sizes clear its arrangement, as Java has none), and Java's two saved layouts become the first two
  custom layouts, named 自定义布局 1 / 2 and restoring their windows (existing ones are overwritten
  after confirmation).
- 独立棋局控制面板 (窗口 > 面板, a check item; the top toolbar's control button; also found by
  function search): a separate, ordinary window (title bar, resizable, not always on top) with
  eight large buttons: `|<` / `>|` go to the first / last move, `<<` / `>>` back / forward five
  moves, `<` / `>` one move, 返回 goes back to the main line and 涂鸦 opens 自由涂鸦 on the
  workbench. While a candidate's variation shows, `<<`, `<`, `>` and `>>` step it instead (see
  [browsing](records.md#opening-and-browsing)). As in Java, `<<`, `<`, `>` and `>>` do nothing during a game against the engine,
  and no button does anything while a modal dialog (综合设置, 初始化设置, a message) is open. The
  menu item and the toolbar button show it or hide it; its close box hides it. It is owned by the
  main window: on macOS it moves with it and goes to the Dock and back with it, also after it was
  hidden and shown again. It first opens 510 x 470 centred on the main window, then keeps the
  place and size it was given; open when the application closes, it opens again at the next
  start. 重置界面位置 forgets its place. Its place and open state are this product's own and are
  not imported from LizzieYzy Next. Each button's
  tooltip and accessible name say what it does (跳到第一手, 后退 5 手, …). As in Java, each
  button's icon, and 返回's and 涂鸦's name beside or under it, scale with the button whenever the
  window is resized: their size is the smaller of 0.9 x the button's inner width divided by the
  length of the Java button text (2 for `|<`, `>|`, `<<`, `>>`; 1 for `<`, `>`; the length of the
  返回 / 涂鸦 text in the UI language, for example 2 in Chinese and 4 for English Back / Draw)
  and half its inner height, about 51 px at the default size in Chinese. The arrows are drawn to
  fill that size, as Java's characters fill their font size.
- 黑白胜率大字 (窗口 > 黑白胜率大字; also found by function
  search; no default shortcut): a separate window (title bar, resizable) owned by the main
  window, showing Black's and White's win rates as large whole percents that add up to 100,
  Black's on the left. It shows the
  win rate the statistics bar shows: the current position's analysis, else the previous
  position's, else the one before; those earlier figures are dimmed, and with none of the three
  analysed both read `--`, also dimmed. It follows the main board as the analysis arrives, at most
  four times a second, and draws nothing new while nothing it shows changes. Its right-click menu
  (also `Shift+F10` or the menu key) chooses 简洁 (a black and a white card, the default) or
  数码管 (seven-segment digits on a dark face), and 窗口置顶 (off by default); both are kept at
  once. When the window is too small to hold that menu, the same three items open as the
  system's menu instead, which may reach past the window's edges as Java's `JPopupMenu` does
  (tried on Linux only; its look on Windows and macOS has not been checked).
  It first opens 520 x 260 centred on the main window, then where it was last closed; bounds
  that are no longer on any screen bring it to the primary screen's top-left corner. In a native
  Wayland session on Linux, 窗口置顶 has no effect, because the compositor offers no way to keep
  a window above the others, and the compositor places the window each time it opens, the first
  time included, so it is neither centred on the main window nor put back where it was last
  closed; an X11 session is not affected. Choosing the
  menu item again or its close box closes it, and nothing of it keeps running or receives the
  main window's updates any more. While it is open, a change to the theme's 胜率目数字体 or UI 字体
  (主题外观) shows in it at once, without waiting for the next analysis update. Its style, 窗口置顶
  and bounds are configuration values, so 重置界面位置 leaves them; Java configuration import
  reads the same three settings from LizzieYzy Next.

## Panel arrangement

### Editing the panel layout

- 窗口 > 面板 > 编辑面板布局… and 窗口 > 布局 > 编辑面板布局… (the same item; also found by function
  search; no default shortcut; on macOS in the system menu bar too) start the panel layout edit
  mode. A row above the workbench says what to do and holds 恢复初始排列, 另存为新布局…, 取消 and 完成;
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
  screen reader hears why. `Enter` on a grip is 完成 and `Esc` (outside a pointer drag) is 取消;
  the row's buttons keep their own `Enter` and `Space`. On macOS `Alt` is `Option`. Heights are
  changed with the pointer only. Outside edit mode `Alt` + arrows browse the record as before.
- Each hidden panel has a tag in the row; choosing it is the same as ticking the panel in 窗口 >
  面板 (it is shown and remembered at once, and 取消 does not hide it again); the panel appears
  at its place in the arrangement (a tag chosen by keyboard hands the focus to that panel's grip).
- Changes to the arrangement are not saved while editing; showing a hidden panel from its tag is
  the one exception and is saved at once, as above. 完成 saves the arrangement (nothing when it did
  not change; 完成 right after entering, without an arrangement, leaves the format's own layout), 取消
  drops every change to the arrangement, and 恢复初始排列 shows the format's own layout at once and,
  with 完成, removes the arrangement. 另存为新布局… asks for a name and saves the current layout's
  definition with the arrangement being edited (as it is, even unchanged) as a new custom layout;
  the workbench stays in the current layout and editing goes on, the draft unchanged.
- Without an arrangement, editing starts from the format's own placement: each panel's column,
  order and height as the format draws it at that size, a hidden panel where it would go when
  shown. In 思考 and 四方图, which show the comment only in an arrangement, editing starts from an
  arrangement of that placement, so the comment's tag shows it below the list and 完成 keeps it.
- The formats and what they arrange:
  - 默认, 精简: two columns, left and right of the board, with every panel but the status panel.
  - 经典: one column left of the middle column (the middle column, the board, the win-rate graph
    and the status panel stay fixed): 信息面板, 胜率条 (the win-rate strip, placed apart from the graph), 选点列表面板,
    分支面板 and 评论/问题手面板. The arrangement applies only with 放大小棋盘 on.
  - 思考, 四方图: one column at the right, above the graph strip (the two boards or the four sub
    boards and the graph stay fixed): 信息面板, 胜率条, 分支面板, 选点列表面板 and 评论/问题手面板. The 胜率条
    shows with 信息面板 (as in Java, where both come with the information panel).
  - 浮动棋盘: two columns side by side in the main window, the board being in its own window; the
    status strip stays at the bottom where the format puts it (under the left column, or across
    the window when the format shows nothing on one side, the right column then ending above it),
    also when the left column is empty. `[` / `]` (主棋盘/界面位置偏移) set where the columns meet, an
    eighth of the width per step.
  - 双引擎模式 has no panels and no arrangement.
  The 胜率条 is at least 36 px high: below that its percentages shrink under 12 px.
- Edit mode is available only where an arrangement can apply and fits the workbench left below
  the row: a format with panels (not 双引擎模式), a landscape window (浮动棋盘 in any shape), 经典
  with 放大小棋盘, 思考 and 四方图 without 放大胜率图, the other formats with neither enlarged view,
  and every shown panel at least its minimum height. Otherwise the item is disabled; in the window's
  menus its tooltip, and in function search its result, says which it is and what to
  do (the macOS system menu only greys it). Applying another layout (the notice says so), turning
  on an enlarged view (or turning 放大小棋盘 off in 经典), opening a dialog (function search included), or making the window too
  small for the draft ends edit mode without saving, with a notice saying so for a few seconds; a
  resize that still fits lays the draft out again and keeps editing. The arrangement edited is the
  current layout's, and 完成 saves it there.
- Where an arrangement applies: as for edit mode above. 经典 without 放大小棋盘, the enlarged views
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
  the arrangement would no longer fit with the edit row shown, so a drag never makes 编辑面板布局…
  unavailable (an arrangement that already did not fit, as after shrinking the window, is held to
  the minimum heights only); double-clicking it in edit mode shares the heights as evenly as these
  limits allow. A drag also ends unsaved when the window loses the focus or the divider loses the
  pointer capture, when its divider is no longer placed (another mode, one of its panels hidden)
  and, for the Java layout's extra dividers below, when they no longer apply. No divider is placed
  beside the variation tree, the list or the comment while `X` hides them, nor in a column too
  narrow for its drag strip.
- Without an arrangement, where edit mode could start, the format's own layout has a divider
  between every two neighbouring panels of a column that Java's zones leave fixed, for example
  信息面板 / 胜率图, 胜率图 / 小棋盘 with the comment hidden, and the variation tree or the list /
  小棋盘 with it shown; in 精简 and the other formats, which have no Java zones, between every two
  neighbouring panels. Java's
  four zones stay and work as before. Pressing or moving sideways changes nothing; once a drag
  really changes a height the workbench switches to the arrangement the format's layout gives (with
  the room Java leaves around a hidden panel given to the others, so other panels may move), and
  releasing saves it, with a notice for 8 seconds on how to return. `Esc`, the window losing the
  focus, a lost pointer capture or a release with no change saves nothing. To return to the format's own layout:
  窗口 > 面板 > 编辑面板布局…, 恢复初始排列, then 完成.
- Differences from LizzieYzy Next: the 编辑面板布局… item and the edit mode are new; with an
  arrangement the panels' columns and order follow it, each column has a divider between every
  two neighbouring panels instead of Java's comment-top and tree/list zones, and the comment no
  longer trades places with the sub board; 经典, 思考 and 四方图 place the 胜率条 apart from the graph,
  and 思考 and 四方图 can show the comment together with the list; without one, the format's other
  neighbouring panels have dividers too, and dragging one saves an arrangement; the window's menus
  explain a disabled 编辑面板布局… in its tooltip (Java's menus have no such reasons).
- Known limitation: an older LizzieYzy Tauri without layouts does not read them (see
  [Layouts, default sizes, reset and Java import](#layouts-default-sizes-reset-and-java-import)).

### Layouts, default sizes, reset and Java import

The arrangement (which side column each panel is in, the order and the height shares; without
one, the Java layout) is part of each layout's definition, with the panel sizes, in `config.json`.

- Each layout has its own arrangement: one edited in a custom layout does not show in 默认, and is
  there again when the custom layout is applied; the same holds for the board position and the
  divider shares.
- 面板 > 恢复默认面板尺寸 restores the current layout's default panel sizes and gives every panel of
  its arrangement its default weight, keeping the columns and the order. The default weights are
  the panels' heights in the Java layout of a 1500×900 window with the default sizes: 信息 93,
  胜率 323, 评论 256, 小棋盘 365, 分支 191 and 选点列表 191; each column shares its height among its
  shown panels by these weights.
- 重置界面位置 deletes the window state as before, and puts the seven built-in layouts' panel sizes
  and arrangements back to their initial ones (no arrangement); their panels and the custom
  layouts stay as they are.
- A LizzieYzy Next settings import that brings Java panel sizes (the board position or the dragged
  shares) clears the arrangement of the built-in layout it imports into, so the imported Java
  layout shows; like other chosen settings, it is replaced only after confirmation.
- Upgrading from an earlier version of this client: the first start reads the old settings into
  layouts and the next settings write stores them in the new form. The state shown before (the
  mode, the classic flag, the panels and the window state's panel sizes) becomes the definition of
  that mode's built-in layout, which is the current one; the one arrangement goes to 默认 and 精简;
  the two layout slots become the first two custom layouts, 自定义布局 1 and 2, with their
  arrangements (one this version cannot use reads as none) and 应用时恢复窗口位置 on. If that first
  write fails, the old files stay as they were and the next start reads them again.
- Known differences after the upgrade: a workbench left in 经典 with 放大小棋盘 off showed the
  arrangement there; 经典 is now a format of its own and shows its Java layout, the arrangement
  going to 默认 and 精简 only. Downgrading to an earlier version loses the layouts: it does not read
  them, so the custom layouts and every layout's definition are gone and the Java layout returns.
- Differences from Java: custom layouts are layouts the workbench stays in (it remembers the one it
  is in and every change goes into it), there can be any number of them and they have names;
  `Alt+8` / `Alt+9` apply the first two of the list. Built-in layouts remember their changes:
  `Alt+1` and the other mode keys no longer put Java's panel flags back each time; a built-in
  layout that was never changed behaves as in Java. Without an arrangement, 思考 and 四方图 still
  limit the comment as Java does (思考 hides it while the candidate list shows, 四方图 always);
  turned on in the layout, the comment shows beside the candidate list once the layout has an
  arrangement that places both (布局设置 > 排列). 浮动棋盘模式 >
  浮动小棋盘 now applies 默认 first, as in Java. Arrangements are an addition of this client.
  The menu: 布局模式 is renamed 布局 and also holds 浮动双棋盘 (from 浮动棋盘模式) and the custom
  layouts; 自定义布局 1 / 2 and their 设置 buttons are gone, and 可视化面板设置 opens 布局设置.
  Every panel change goes into the current layout, so showing a panel in 精简 keeps the workbench
  in 精简 (Java left 精简), and showing the status lines in 经典 keeps it in 经典 (Java left 经典).

### Layout settings

布局设置 is where layouts are created, copied, renamed, deleted, ordered and edited in full. It
opens from 窗口 > 布局 > 布局设置… and from 面板 > 可视化面板设置, both with the current layout
selected. It is
built like 综合设置: a modal dialog with the list on the left, the selected layout on the right
and 恢复初始设置, 保存设置 and 取消 at the foot (保存设置 and 取消 in the platform's order).

- The list has two groups, 内置布局 (the seven built-in layouts with `Alt+1`–`Alt+7`) and 自定义布局
  (the custom layouts in their order, the first two marked `Alt+8` / `Alt+9`). A check mark shows
  the layout the workbench is in, and a built-in layout whose definition is not its initial one
  is marked 已修改. Under the list, 新建布局, 复制所选布局 and 删除所选布局 form one group and 上移 /
  下移 another; built-in layouts cannot be deleted or moved, and the buttons' tooltips say so.
- The right side shows, for a custom layout, its 名称 and 版式 (changing the format resets the
  arrangement to the format's initial one, none); then a diagram of the layout at the workbench's
  size, drawn by the same geometry as the workbench: clicking a panel there hides it, and the
  hidden panels are listed under the diagram to be added back (双引擎 has no panels). Then
  浮动小棋盘; 棋盘 with 放大小棋盘, 放大胜率图 and 主棋盘/界面位置偏移 (in 浮动双棋盘 the offset sets
  the width of the two columns); 排列 with a summary of the arrangement, 恢复初始排列 and 在工作台上编辑;
  and, for a custom layout, 窗口 (below).
- Everything changed in the dialog is a draft, list changes and 恢复初始设置 included. While it is
  open the workbench previews the selected layout's draft, and nothing is saved: the saved layouts
  and the current layout stay as they were. 取消, `Esc` and the close box drop every change and the
  workbench shows what it showed before, so deleting does not ask first. After deleting a layout
  the selection moves to the built-in 默认.
- 保存设置 saves the whole list and every definition at once and then applies the selected
  layout. When the custom layout the workbench was in was deleted, a notice says which layout the
  workbench switched to (默认 unless another one was selected). If saving fails, the dialog stays
  open with its draft, nothing is applied and a message gives the reason.
- 在工作台上编辑 saves the dialog's changes first (a failed save stays in the dialog), applies the
  selected layout, closes the dialog and starts the panel layout edit mode on it; 完成 or 取消 opens
  布局设置 again on the same layout. It is unavailable, with the edit mode's reason, where the edit
  mode cannot start.
- Window positions (custom layouts): 使用当前窗口位置 records the main window's bounds (or that it
  is maximized) and those of the layout's own floating boards that are open: the floating sub
  board, and in a 浮动双棋盘 layout the floating main board that is its board. The window-wide
  浮动主棋盘(保留原棋盘) beside another format's board is not part of a layout and is not recorded.
  记录的位置 shows them, or 还没有记录. With 应用时恢复窗口位置 on, applying the layout puts the main
  window and the layout's floating boards it shows back there; with it off the windows stay where
  they are. Moving a window never changes the record; only 使用当前窗口位置 does, and only once saved.
  Both are part of the draft.
- Known limitation: in a native Wayland session on Linux the compositor decides where windows go.
  Applying a layout there gives the main window and the floating sub board their recorded sizes
  back, but not their positions, and reports no error.
- Difference from Java: 布局设置 replaces Java's 自定义布局 设置 dialog and 可视化面板设置 dialog.
