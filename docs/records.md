# Records

Opening, browsing, saving, exporting and editing game records.

## Opening and browsing

- Open SGF and GIB files with the File menu, the toolbar button, `O`, a dropped file, a command
  line argument, or File > recent records. With the board focused, paste an SGF record with
  `Ctrl+V` (`Cmd+V` or **Edit** (编辑) > **Paste** (粘贴) on macOS). The program asks before
  replacing a record that has content. A file that is no longer there (moved, deleted, or on a
  drive that is not connected) is reported as **File not found** (找不到文件) with its full path;
  Java shows **Failed to open file** (不能打开SGF文件) for every failure, which this client keeps
  for files that are there but cannot be read. The recent list keeps the entry either way, as in
  Java.
- Browse with the Java keys and buttons: `Up`/`Down`, `Ctrl+Up`/`Ctrl+Down` and
  `PageUp`/`PageDown` (10 moves), `Home`/`End`, `Left`/`Right` (sibling branches),
  `Ctrl+Left` (branch point), `Shift+Up` (branch start), `Ctrl+Shift+Up`/`Down` (previous/next
  comment), `B` (back to the main branch), the mouse wheel, the bottom bar navigation buttons and
  move-number field, and clicks in the variation tree. The variation tree scrolls with its own
  scroll bars and mouse wheel; it re-centres on the current node when the position changes.
  **Window** (窗口) > **Panel** (面板) > **Variation pane settings** (分支面板设置) chooses how it fits:
  unticking **Use scroll pane to expand width** (使用滚动面板拓展宽度) lays the tree out inside
  the panel without scroll bars, with the current node in the middle row and the wheel stepping
  through the moves as over the board (the other two items are then disabled).
  **Set max width** (设置最大宽度) (10000 by default) cuts a scrolled tree at that width; a tree
  that reaches it is laid out inside the panel instead, or keeps scrolling with the part beyond
  the width hidden when
  **Keep the scroll bar when too wide (the overflow is not shown)** (超过宽度依然使用滚动条(超过部分将不显示))
  is ticked. That state lasts for the open record until another record opens or the maximum
  width is confirmed again. All three settings are saved and imported from LizzieYzy Next (Java).
- While a candidate's variation shows on the board (a clicked candidate-list row, or the
  candidate under the pointer), the browsing keys and the mouse wheel step the variation instead
  of the record, as in Java: the wheel, `Up`/`Down` and `PageUp`/`PageDown` show one move
  less/more, starting from the whole variation with its first two moves (down) or all but its
  last move (up); `Ctrl+Down` shows 10 more moves and `Ctrl+Shift+Down` as many more as the next
  comment is away; `Ctrl+Up` and `Ctrl+Shift+Up` show one move less. The board menu's
  **Previous move** (回退一手) and the control panel's buttons do the same (`>`/`>>` one/five more
  moves, `<`/`<<` one less). The record stays on its move; without a shown variation these
  entries browse as usual.
  The bottom bar buttons always browse.
  In **Double engine mode** (双引擎模式) `Ctrl+Down`, `Ctrl+Shift+Down` and the panel's `>`/`>>`
  grow the main board's variation only (the right board's when only it shows one), and the wheel
  over the floating main board steps the main board's variation only (without one it browses);
  the other entries step both boards, the right board keeping its whole variation at the first
  step back from it and showing one move less from the next one.
  When only the right board shows one, `PageDown` grows it by 10 moves (from its whole variation
  to its first two moves) and `PageUp` steps it back like the other entries, as Java's redo /
  undo of 10 do.
  A variation that auto-replays is stepped from the length it shows, and the replay goes on from
  the new length. During an `R` variation replay these keys and the wheel step from the length
  the replay shows and end the replay, as in Java.
- Stepping forward plays the Java stone sounds (stone, capture, capture of three or more), or the
  files chosen in their place, at the set volume (see
  [Settings, help and function search](interface.md#settings-help-and-function-search)).
- A failed or cancelled open keeps the current record. Opening a 9x9 record after a 19x19 one (or
  back) replaces the board completely.

## Saving and exporting

- Save with **File** (文件) > **Save** (保存), the toolbar save button or `Ctrl+S`: a record that came
  from (or was saved to) a file overwrites that same file, under its own name, after the Java
  **Replace file?** (覆盖原文件?) prompt (Cancel is the default;
  **Do not show again (turn it back on in the Settings menu)** (不再提示 (可在[菜单-设置]中再次打开))
  turns it off,
  **Settings** (设置) > **Confirm before overwriting a file when saving** (显示覆盖文件提示对话框) and
  **Window** > **Reset window positions** (重置界面位置) turn it back on). A new, pasted or GIB
  record goes to the save chooser instead.
- Save As with **File** > **Save as** (另存为) or `S`: the system save chooser opens in the last
  save folder (at first the home folder, Documents on Windows) with the Java default name
  (`<black>_Vs_<white>` or `Untitled` in the interface language, then a timestamp). `.sgf` is added
  to a chosen name without it; if that file exists the Java
  **The SGF file already exists, do you want to replace it?** (SGF文件已经存在, 需要替换吗?)
  prompt asks first (the system chooser itself asks about a file picked directly). The record
  then belongs to the new file.
- Records are always written as UTF-8 SGF (GIB is read-only, as in Java). Setup stones, the side
  to play, real and placeholder passes, branches, comments, markup, `MN` and the saved analysis
  properties (`LZ`, `LZ2`, `LZOP`, `LZOP2`) and other unknown properties are kept, and LizzieYzy
  Next (Java) reads the files with the same meaning. A Go record's `RU` is written from the
  [record's rules](#record-rules), and a Gomoku record has [no komi](#gomoku-komi). Their
  **Kata Position** (Kata形势) ownership belongs
  to the side to move, as Java writes it. Earlier test builds wrote it from Black's view, so in
  records they saved the positions with White to play show Black and White reversed until those
  positions are analysed again. A file is written to an owner-only temporary file
  next to it and then renamed, so a failed save (**Save failed!** (保存失败)) leaves the old file
  untouched; a replaced file keeps its permissions. Normal window close and application Quit both
  wait for saves still being written and record the window placement. On macOS, `⌘Q` (Quit),
  `⌘H` and `⌥⌘H` (Hide) always belong to the native application menu, in every window, as in Java;
  other Command shortcuts act as Java's Ctrl, and unhandled ones remain available to the menu.
  The saved size is the content area. On Linux it is the WebView content area, excluding GTK
  window decorations; on Windows the window is created with it, excluding the frame and shadow.
  Either way reopening does not enlarge the content area by the title bar or shadow dimensions.
  On Windows, once a position and size have been saved, a window that was maximized at exit
  starts maximized and, when restored, returns to that saved position and size, as in Java. If
  nothing has been saved yet (for example, the first run was closed while maximized), the next
  start uses the default centred size.
  **File** > **Force exit** (强制退出) skips both the pending-save wait and window-placement
  capture; use normal close or Quit when a save must finish. Both exit paths end the whole
  application, including hidden tool windows such as **Online kifu** (在线棋谱), and shut down the
  owned engines.
- **File** > **More save options** (更多保存) has the Java exports, each through the save chooser like
  **Save as** (same folder, default name, `.sgf` completion and replace prompt):
  - **Save raw game record** (保存纯净棋谱) (`Ctrl+Shift+S`): the whole tree without analysis
    (`LZ`, `LZ2`) and without move comments; the root comment and root analysis stay. The record
    then belongs to that file but stays unsaved, as in Java.
  - **Save raw game record with comment** (保存纯净棋谱(带评论)): the same with every comment; an
    analysed move (analysis of this session or saved in the file, whichever has more visits) gets
    Java's win-rate summary in its comment, in the interface language: the side that moved, or
    Black with **Always show Black's winrate/score** (总是显示黑胜率/目数), and the lead as
    **Show score lead** (目数显示) shows it (`Lead:` for the lead after komi, `Board lead:` for the
    board difference). A summary already in the comment is replaced, whichever of the two labels it
    was written with. Unlike Java, the lead's change under **Always show Black's winrate/score** is
    always Black's own change; Java's sign depended on the position shown when exporting.
  - **Save raw branch** (保存纯净分支) (`Ctrl+Alt+S`): one line from the root through the current
    move, then the first continuation, without comments.
  - **Save main board screen shot** (保存主棋盘截图) (`Alt+S`),
    **Save sub board screen shot** (保存小棋盘截图) (`Shift+S`) and
    **Save winrate graph screenshot** (保存胜率图截图) (`Shift+Alt+S`): the picture chooser (PNG,
    JPG, GIF, BMP) opens in the last picture folder; the chosen name's extension decides the
    format and `.png` is added otherwise. Errors show Java's message. In
    **Independent board mode** (浮动棋盘模式) the main board picture is the **Main board**
    (浮动大棋盘) window; while the **Sub board** (浮动小棋盘) window shows, the sub board picture is
    that window.
  Exports never replace the open record's revision or saved state otherwise; a failure leaves
  the old file untouched.
- **File** > **Copy board screenshot** (复制主棋盘到剪贴板) (`Shift+C`),
  **Copy sub board screenshot** (复制小棋盘到剪贴板) (`Alt+C`) and **Copy SGF** (复制棋谱到剪贴板)
  (`Ctrl+C`) put the picture or the SGF text on the system clipboard; the board pictures come
  from the floating windows as for the screenshot entries.
- **File** > **Open auto-saved games** (打开自动保存的棋谱) opens the folder of the games saved
  automatically: games against an engine, engine games, automatic analysis and **Contribute**
  (跑谱贡献) (see [Data folders](settings-and-data.md#data-folders)).
- **File** > **Save and load** (存档与读档) or the toolbar's **Save and load** (存档) button opens Java's
  save-and-load panel: slots with the board picture, name and time; **New record** (新建存档),
  **Save** (asks first), **Rename** (重命名), **Delete** (删除), **Load** (加载) (or a click on the
  picture), **Delete all** (全部删除), and the check boxes **Enlarge thumbnails on hover** (鼠标悬停放大缩略棋盘),
  **Auto Save** (自动存档) and **Auto Resume** (启动时自动恢复). A loaded slot opens as a new
  unsaved record without a file of its own (saving asks for a name) and the title shows the slot.
  With **Auto Save** on (the default) the automatic slot is written every 60 seconds and when the
  window closes; **File > Force exit** writes none. If the application ended without its exit
  save, the next start keeps the newest periodic save as the automatic slot.
  If a periodic save fails, a brief warning appears without interrupting play. Use **Save as**
  to keep your changes. If the exit save fails, **Stay** (留在应用中) keeps the window
  open so you can save the record yourself. Enter on the default button or Esc also keeps it
  open. **Exit anyway** (仍然退出) closes the window and may lose unsaved changes, including
  moves played while the question was open. The choice applies only to that record.
  In **Independent board mode** the slot pictures show the **Main board** window, taken with the
  position that window painted (not the one the main window showed when it asked). A slot keeps
  its picture only when the picture shows the position the record is saved at; a save whose
  picture cannot be taken, or whose position moved on meanwhile (stepping through moves in
  **Independent board mode** while the automatic save runs), still writes the record, without a
  picture.
  With **Auto Resume** on, a start without a record to open resumes the automatic slot at the end
  of its main line. Slots live in this program's data folder (`save/`), never in Java's.
  A slot record in `save/` that the slot list does not name (for example `game1.sgf` left without
  its `save.json`) shows after the listed slots, without a name, so a new slot never replaces it.

## Editing

- Editing, at the Java entries (Edit and Game menus, the top edit and markup buttons, the bottom
  bar, board clicks, the two board context menus and the Java keys):
  - A board click plays the side to play (**Play alternately** (交替落子)) or, with **Add black**
    (添加黑子) / **Add white** (添加白子), that colour (right click the other one). Clicking the
    point of the next main-line move follows it, an equal existing variation is followed,
    otherwise a new last variation is added. Occupied points, single-stone suicide, multi-stone
    suicide unless the foreground engine's rules allow it, and an immediate ko recapture are
    ignored without changing anything. `P` passes; `,` plays the best candidate (or the previewed
    variation); a middle click plays the previewed variation; **Continue ladder** (自动补完征子)
    continues a ladder. A pass in the previewed variation is played too, so the moves after it
    keep the colours the board shows (Java's middle click and `,` skipped the pass and gave the
    next move the wrong colour).
  - **Insert black** (插入黑子) / **Insert white** (插入白子) (Edit menu toggle, or the
    empty-point context menu) put a move after
    the current one; **Exchange** (反色), **Delete** and **Move** (移动) on a stone (stone
    context menu, or dragging with **Enable drag stone** (启用拖动棋子)) change it where it was
    played. What followed is played again and keeps its comments, markup, setup stones and other
    properties; stored analysis of the changed positions is dropped.
  - `Delete`/`Backspace` **Delete move** (删除一手) and `Shift+Delete` **Delete branch** (删除分支)
    ask first when the move being removed has continuations. **Delete branch** removes the
    current line from its first move after the nearest fork, even when you are on that move.
    The cursor returns to the fork. With no earlier fork, deletion starts at the current move.
    The bottom bar's **Delete** skips confirmation. An answer applies only to the record,
    content version and move it was asked for.
    **Undo delete (also in the right-click menu)** (撤销删除(可在右键菜单中操作)) /
    **Redo delete (also in the right-click menu)** (恢复删除(可在右键菜单中操作)) (shown only when
    possible) and the context menu **Undo** (撤销编辑) / **Redo** (恢复编辑) /
    **Clear edit cache** (清除编辑缓存) undo and redo the last delete, insert or stone edit.
    `Shift+Left`/`Shift+Right` move the current branch, `L` and **Set as main trunk** (设为主分支)
    make it the main line, **Add as branch** (添加为分支) adds a previewed variation beside the
    line, its passes included (Java ended the branch at a pass). A move without `PL` whose new
    first continuation is a move plays on in that move's colour, as the record reads after saving
    and reopening (Java kept the old side to play until the record was reopened); the move's
    stored analysis is dropped when its side changes.
  - **Show placement rectangle** (显示落子矩形)
    (**Config > Play & Controls > Mouse interaction and coordinates** (综合设置 > 对局与操作 > 鼠标交互与坐标格式);
    **Yes** (是) / **Only In Game** (仅对局时) (default) / **No** (否)): a small square in the
    colour to play marks the empty point under the pointer on the main board and the floating
    **Main board** window. **Only In Game** means a game against the engine (in Genmove or
    analysis mode) on your turn; **Final score** (终局点目) never shows it, and it goes when the
    pointer leaves the board.
  - **Review** (回看) a stone: with **Enable click stone review** (启用点击棋子回看) (Edit menu or
    **Config > Play & Controls**, off by default), or from the stone context menu's **Review**
    whatever that setting says, the board shows the position before that stone was played (the
    latest such move on the current line) and the stored best variation of that position, one
    more move every **Variation replay interval** (变化图回放间隔). Moving to another point
    (after 300 ms), leaving the board or moving in the record ends it, as in Java; releasing the
    button alone does not. It only changes what is drawn: the current node, the record's saved
    state and the analysis stay as they are.
  - Comments: click the comment pane to edit; the text is saved to the node it was opened on when
    another place is pressed or the position changes. While typing, keys never play or navigate.
  - Markup (**Markup Tools** (标记工具), shown when switched on): letters and numbers count on
    (A, B, … / 1, 2, …), triangle, square, cross, the eraser and **Clear Markups** (清除标记).
  - **Free drawing** (自由涂鸦) (the top toolbar button after **Clear Markups**, shown with the
    markup tools; also found by function search): a layer over the workbench between the
    toolbars to draw on while explaining. Drag with the left button to draw 3 px lines; the
    buttons at its top right choose the blue, green or red pen (the chosen one framed), take back
    the last line, clear every line and close the layer, as `Esc` does. While it is open the board
    and panels take no clicks, right clicks, wheel or keys. The lines are never saved: they do not
    enter the record or mark it unsaved, and they go when the layer closes. Only the pen is kept
    (saved on closing, used the next time, imported from LizzieYzy Next (Java)).
  - **Starting position setup** (起始局面设置) (Edit menu): setup mode is available on a record
    without moves (otherwise it asks to turn the current position into the starting position),
    including while the foreground engine (and the secondary engine in **Double engine mode**) is
    running. Entering setup mode pauses analysis without shutting down the running engines or
    reloading weights; editing setup stones or the side to play discards any earlier in-flight
    analysis output; leaving setup mode syncs the edited position to the running engines and
    restores their previous pause state. Starting or switching an engine, or restarting the
    foreground engine, stays unavailable while setup mode is on, and setup mode stays unavailable
    during a game against the AI, an engine game, an **AI Coach** (AI 陪练) game, or
    **Whole-game deep analysis** (整盘精析). Clicks place black or white setup stones or erase them
    (right click the other colour); **Black to play** (黑先) / **White to play** (白先) set the
    side to play (`PL`). Setup stones take no move number, so the bottom bar's move-number **Go to** (跳转) jump lands
    on the node that shows the number asked for, also past setup snapshots within the record (Java
    counted nodes and landed a move short there). **Set current board as starting position**
    (将当前盘面设为起始局面) converts the current position.
  - **Edit game info** (编辑棋局信息) (`I`: names, komi; a komi that is not a number keeps the
    dialog open with the field marked and **Invalid number!** (无效的数字) under it until the field
    is edited; on a Gomoku record the dialog has only the two names),
    **Set board size** (设置棋盘大小) (`Ctrl+I`; the **Other** (其他) width and height
    fields show, on one line, only while **Other** is chosen; **Other** sizes are remembered),
    the toolbar's **New empty board** (新建空白棋盘), the records of **File** > **New board**
    (新建) and the bottom bar **Clear board** (清空棋盘) (Java's **New Board?**
    (新的棋盘?) prompt with **Do not show again**, Cancel
    by default), **Clear board** `Ctrl+Home` without asking, **Exchange white/black** (交换黑白)
    and the rotations / mirrors (`Ctrl+Shift+Alt+Right`, `Ctrl+Alt+arrows`; rotation needs a
    square board), **Exchange move turn** (交换落子顺序) (changes the side to play when the engine
    analyses either side, else passes) and **Try** (试下) (`V`, bottom bar button hidden by
    default as in Java): the record is kept aside and comes back, with the position, when **Try**
    ends.
  - Every edit of saved content raises the document revision, so edits made while a save runs
    stay unsaved, and analysis is kept for every position an edit did not change.
  - A record is a Go or a Gomoku record. An SGF record with `GM[4]` (from a file, the clipboard,
    a save slot or recovery) opens as a Gomoku record: its moves capture nothing and a point
    without liberties is an ordinary move; only an occupied point is refused. Its Gomoku rule
    comes from `RU`: `Gomoku Freestyle`, `Gomoku Standard`, `Gomoku Renju` or `Caro`, also
    `freestyle`, `standard` or `renju`, in any letter case; without `RU`, or with another value,
    it is Freestyle. Saving writes `GM[4]` and the rule's `RU` back. Every other record (another
    or no `GM`, GIB files, records from Fox, Tencent, OGS, Yike and other links) is a Go record,
    read, played and saved as before (no `GM[1]` is added); a `GM[4]` such a link sends is not
    saved or exported with it, so the file opens again as Go. The game type and rule belong to
    the record, so undo, redo, save slots and recovery keep them, and opening another record
    takes that record's own. Java's **Use no-capture rules for Gomoku** (五子棋无提子规则)
    setting is not part of this client.
  - <a id="gomoku-komi"></a>A Gomoku record (Caro included) has no komi. A new Gomoku record and
    a Gomoku game against the engine or between engines are saved without `KM`. A `KM` (or the
    older `KO`) that another program wrote into a Gomoku record is kept as it was read and
    written back on saving and exporting (`KM[0]` stays `KM[0]`); it is not shown, cannot be
    edited, does not become the game komi and is never sent to an engine, and a record without
    one is saved without one. Opening a Gomoku record therefore leaves the game komi alone: a Go
    record without `KM` opened after a Gomoku record with `KM[5.5]` has the komi it would have had
    anyway, starting or switching to a Gomoku / Caro engine on an empty Gomoku record (or clearing
    or creating one while a Gomoku / Caro engine is in front) does not write that engine's new-game
    komi into the Go session komi, and **Read komi from the SGF** (读取棋谱贴目), which carries the **Go only** (仅围棋)
    tag, applies to Go records only. An empty record turned into the other game type does not
    take a `KM` along. With **Append candidate info to comment** (记录选点信息到评论中) a Gomoku
    record's summary has no komi line; a summary with a numeric komi line that an earlier version
    wrote is replaced by the new form the next time it is written (not added to), while a
    handwritten comment line starting with the komi label immediately below the summary is kept. Go
    records are read, commented and saved as before.
  - A new record is a Go or a Gomoku record from the start: **File > New board** offers a 19 × 19
    Go record and a 15 × 15 Gomoku record of each rule (**Renju** (有禁手), **Freestyle** (无禁手),
    **Standard** (无禁手六不胜), **Caro**), and its **Other board size** (其他棋盘大小) opens **Set
    board size**, where **Game type** (棋类) **Gomoku** (五子棋) takes a rule and 15 to 20 lines (a
    Gomoku record opened from a file keeps whatever size it has). The toolbar's **New empty board**,
    **Clear board** and `Ctrl+Home` keep the open record's game type, rule and size. A Gomoku
    record's rule can change in the **Gomoku rule** (五子棋规则) panel (**Rules** (规则),
    `Shift+D`), except while **Whole-game deep analysis** runs or is paused; its moves
    stay as they are, and the analysis made under the old rule (the secondary engine's included,
    whatever the layout) is dropped. **OK** in the panel changes nothing when another record was
    opened while the panel was up. Undo and redo that bring back a record of another rule or game
    type drop the other one's analysis the same way, and a Go record brought back has its own
    rules (`RU`) again. Its game type stays: another game type means a new record. See
    [Interface](interface.md#menus-toolbars-and-dialogs).
  - <a id="new-board-rules"></a>New Go boards and the engine's rules: with **Apply these rules
    as the KataGo startup default** (KataGo启动时自动应用此规则（启动默认配置）) on (see the
    [rules panel](analysis.md#rules-panel)) and a ready KataGo in front, every new Go board sets
    the engine back to those startup rules and reads them back, the same way they are applied
    when the engine starts: **Clear board**, **New empty board**, **File > New board**, **Set
    board size**, a board cleared by board synchronization, a game against the AI or an
    **AI Coach** game started on a new board, and an empty board that takes the board size or
    game type of a newly chosen engine. A **Tsumego analysis** (死活分析) session is not a new
    board: it keeps the rules of the record it was started from.
    Rules the engine already confirmed are not sent again. When the engine does not confirm
    them, the usual question about rules the engine cannot use appears (see
    [Analysis](analysis.md#rules-panel)). In a new game where the engine moves first, the rules
    are set and read back before its first move. With the switch off, or with another engine
    than KataGo in front, a new board leaves the engine's rules as they are. The boards of
    engine games, of **Contribute** (跑谱贡献), of a continued game replayed for a Genmove game
    and of an opening-library start are not new boards in this sense. The new board's komi
    still comes from the engine entry's new-game komi
    ([ADR 0005](adr/0005-new-game-komi-per-engine-entry.md)). LizzieYzy Next (Java) sends the startup
    rules only when an engine starts, so there a new board keeps the rules of the record that
    was open before.
  - <a id="record-rules"></a>A Go record's rules belong to the record and are saved as its `RU`
    ([ADR 0008](adr/0008-record-rules-written-to-sgf-ru.md)):
    - An opened SGF record has the rules its `RU` names; a record without `RU` has none.
    - Applying rules in the [rules panel](analysis.md#rules-panel) while the record is open
      gives the record those rules, and the record becomes unsaved when they are other rules
      than it had; rules its declaration already denotes leave the declaration as it is (a komi
      changed with them is a change of its own). When the engine cannot use the
      record's rules and the question is answered with **Use engine's rules** (按引擎规则继续),
      the record keeps its own rules; the engine's rules then serve the analysis only.
    - A new board (the list above) has the rules its game starts under: the startup rules once
      KataGo confirmed them, otherwise the rules the foreground KataGo reports. With another
      engine in front, or before any report, it has none. Only two boards made before their
      engine is ready wait for it: the empty board the program starts with, whatever its size
      and also when a move is played on it meanwhile, and the empty board sized for an engine
      entry that is still starting. Each is decided by the first engine that is ready in front
      of it: a KataGo gives it the rules it reports, any other engine none, and a KataGo chosen
      afterwards adds none. Any other board made before a report, for example one cleared by
      hand while the engine starts, has no rules, as the sentence before says.
    - An **AI Coach** game on a new board has the coach rules; one started from the current
      position takes them only when the record had no rules.
    - A continued Go game against AI replayed onto a new board carries the original record's
      declared rules (and has none when the original record had none).
    - A Go engine game declares its match rules as the record's rules only when both engines
      confirmed them; when any side is unverified (started with consent), the record declares no
      rules and is saved without `RU`, while the game's match-rule details stay in its snapshot.
    - Undo, redo and the end of **Try** bring a record back with the rules it had, and the
      engine is given those again.
    - Saving writes rules that are the same as the `RU` the file was read with in that file's
      own words (`RU[Korean]` stays `RU[Korean]` under KataGo's Japanese rules, which are the
      same rules, and again after the rules were changed and changed back). Other rules are
      written by name where they have one: `Chinese`, `Japanese` (Korean rules too), `AGA`
      (KataGo's BGA rules too) and `NZ`, and KataGo's own name for its other named rules
      (`tromp-taylor`, `stone-scoring`, `chinese-ogs`, `goe`, `aga-button`,
      `ancient-territory`). Rules without a name (the 2027 rules in which a draw goes to
      whoever passed first, and custom rules) are written as the KataGo rules JSON that
      `kata-get-rules` prints. Each form is read back as the same rules; an `RU` this program
      cannot read stays as it is until rules are applied in the rules panel. A record without
      rules is saved without `RU`.
    - A Gomoku record's `RU` is its Gomoku rule, as above.
    LizzieYzy Next (Java) writes back only the `RU` it read: rules changed in its rules dialog are not
    saved, and new games, continued games, engine games and **AI Coach** games have no `RU`.
  - The Gomoku rule decides which five in a row wins: Freestyle five or more; Standard exactly
    five; Renju exactly five for Black and five or more for White; Caro five or more, except
    that exactly five with an opposing stone at both ends does not win (the board edge is not a
    block). A full board without a winning five is a draw. Browsing and editing go on after a
    five; the five does not stop further moves.
  - Renju forbidden points: in a Renju record with Black to play, the main board, the
    floating main board, both dual-engine boards and the ReadBoard float board (for the position
    each shows) mark every point where Black would make a double three, a double four (also two
    fours on one line) or an overline with a translucent red square. A move that makes
    a five is never forbidden, even when it also makes one of these. A three counts only when the
    move that turns it into a straight four is itself allowed, judged the same way again for
    every three that move makes, as in the International Rules of Renju (article 9.3). The
    squares are hidden while a candidate's variation or a stone review shows other stones.
    Outside a game, resting the pointer on a marked point shows `A forbidden move for Black here
    (double three)` (or double four, overline) beside it; **Show placement rectangle** still
    shows its square there, and the move can still be played or edited. Changing the rule updates
    the squares at once; White to play, the other rules and Go records have none.
