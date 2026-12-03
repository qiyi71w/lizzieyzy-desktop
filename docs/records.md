# Records

Opening, browsing, saving, exporting and editing game records.

## Opening and browsing

- Open SGF and GIB files with the File menu, the toolbar button, `O`, a dropped file, a command
  line argument, or File > recent records. Paste an SGF record with `Ctrl+V` (it asks before
  replacing a record that has content). A file that is no longer there (moved, deleted, or on a
  drive that is not connected) is reported as 找不到文件 with its full path; Java shows
  不能打开SGF文件 for every failure, which this client keeps for files that are there but cannot be
  read. The recent list keeps the entry either way, as in Java.
- Browse with the Java keys and buttons: `Up`/`Down`, `Ctrl+Up`/`Ctrl+Down` and
  `PageUp`/`PageDown` (10 moves), `Home`/`End`, `Left`/`Right` (sibling branches),
  `Ctrl+Left` (branch point), `Shift+Up` (branch start), `Ctrl+Shift+Up`/`Down` (previous/next
  comment), `B` (back to the main branch), the mouse wheel, the bottom bar navigation buttons and
  move-number field, and clicks in the variation tree. The variation tree scrolls with its own
  scroll bars and mouse wheel; it re-centres on the current node when the position changes.
  窗口 > 面板 > 分支面板设置 chooses how it fits: unticking 使用滚动面板拓展宽度 lays the tree out
  inside the panel without scroll bars, with the current node in the middle row and the wheel
  stepping through the moves as over the board (the other two items are then disabled).
  设置最大宽度 (10000 by default) cuts a scrolled tree at that width; a tree that reaches it is
  laid out inside the panel instead, or keeps scrolling with the part beyond the width hidden when
  超过宽度依然使用滚动条(超过部分将不显示) is ticked. That state lasts for the open record until
  another record opens or the maximum width is confirmed again. All three settings are saved and
  imported from LizzieYzy Next.
- While a candidate's variation shows on the board (a clicked candidate-list row, or the
  candidate under the pointer), the browsing keys and the mouse wheel step the variation instead
  of the record, as in Java: the wheel, `Up`/`Down` and `PageUp`/`PageDown` show one move
  less/more, starting from the whole variation with its first two moves (down) or all but its
  last move (up); `Ctrl+Down` shows 10 more moves and `Ctrl+Shift+Down` as many more as the next
  comment is away; `Ctrl+Up` and `Ctrl+Shift+Up` show one move less. The board menu's 回退一手
  and the control panel's buttons do the same (`>`/`>>` one/five more moves, `<`/`<<` one
  less). The record stays on its move; without a shown variation these entries browse as usual.
  The bottom bar buttons always browse.
  In 双引擎模式 `Ctrl+Down`, `Ctrl+Shift+Down` and the panel's `>`/`>>` grow the main board's
  variation only (the right board's when only it shows one), and the wheel over the floating
  main board steps the main board's variation only (without one it browses); the other entries
  step both boards, the right board keeping its whole variation at the first step back from it
  and showing one move less from the next one.
  When only the right board shows one, `PageDown` grows it by 10 moves (from its whole variation
  to its first two moves) and `PageUp` steps it back like the other entries, as Java's redo /
  undo of 10 do.
  A variation that auto-replays (自动回放变化图) is stepped from the length it shows, and the
  replay goes on from the new length. During an `R` replay (回放变化图) these keys and the wheel
  step from the length the replay shows and end the replay, as in Java.
- Stepping forward plays the Java stone sounds (stone, capture, capture of three or more).
- A failed or cancelled open keeps the current record. Opening a 9x9 record after a 19x19 one (or
  back) replaces the board completely.

## Saving and exporting

- Save with File > 保存, the toolbar save button or `Ctrl+S`: a record that came from (or was
  saved to) a file overwrites that same file, under its own name, after the Java "覆盖原文件?"
  prompt (Cancel is the default; "不再提示" turns it off, 设置 >
  显示覆盖文件提示对话框 and 窗口 > 重置界面位置 turn it back on). A new, pasted or GIB record
  goes to the save chooser instead.
- Save As with File > 另存为 or `S`: the system save chooser opens in the last save folder (at
  first the home folder, Documents on Windows) with the Java default name (`<black>_Vs_<white>`
  or 未命名, then a timestamp). `.sgf` is added to a chosen name without it; if that file exists
  the Java "SGF文件已经存在" prompt asks first (the system chooser itself asks about a file
  picked directly). The record then belongs to the new file.
- Records are always written as UTF-8 SGF (GIB is read-only, as in Java). Setup stones, the side
  to play, real and placeholder passes, branches, comments, markup, `MN` and the saved analysis
  properties (`LZ`, `LZ2`, `LZOP`, `LZOP2`) and other unknown properties are kept, and LizzieYzy
  Next reads the files with the same meaning. A file is written to an owner-only temporary file
  next to it and then renamed, so a failed save ("保存失败") leaves the old file untouched; a
  replaced file keeps its permissions. Normal window close and application Quit both wait for
  saves still being written and record the window placement. On macOS, `⌘Q` (Quit), `⌘H` and
  `⌥⌘H` (Hide) always belong to the native application menu, in every window, as in Java;
  other Command shortcuts act as Java's Ctrl, and unhandled ones remain available to the menu.
  The saved size is the content area. On Linux it is the WebView content area, excluding GTK
  window decorations; on Windows the window is created with it, excluding the frame and shadow.
  Either way reopening does not enlarge the content area by the title bar or shadow dimensions.
  On Windows, once a position and size have been saved, a window that was maximized at exit
  starts maximized and, when restored, returns to that saved position and size, as in Java. If
  nothing has been saved yet (for example, the first run was closed while maximized), the next
  start uses the default centred size.
  File > 强制退出 skips both the pending-save wait and window-placement capture; use normal
  close or Quit when a save must finish. Both exit paths end the whole application, including
  hidden tool windows such as 在线棋谱, and shut down the owned engines.
- File > 更多保存 has the Java exports, each through the save chooser like 另存为 (same folder,
  default name, `.sgf` completion and replace prompt):
  - 保存纯净棋谱 (`Ctrl+Shift+S`): the whole tree without analysis (`LZ`, `LZ2`) and without move
    comments; the root comment and root analysis stay. The record then belongs to that file but
    stays unsaved, as in Java.
  - 保存纯净棋谱(带评论): the same with every comment; an analysed move (analysis of this session
    or saved in the file, whichever has more visits) gets Java's win-rate summary in its comment,
    in the interface language: the side that moved, or Black with 总是显示黑胜率/目数, and the lead
    as 目数显示 shows it (领先 / 盘面). Unlike Java, the lead's change under 总是显示黑胜率/目数 is
    always Black's own change; Java's sign depended on the position shown when exporting.
  - 保存纯净分支 (`Ctrl+Alt+S`): one line from the root through the current move, then the first
    continuation, without comments.
  - 保存主棋盘截图 (`Alt+S`), 保存小棋盘截图 (`Shift+S`) and 保存胜率图 (`Shift+Alt+S`): the
    picture chooser (PNG, JPG, GIF, BMP) opens in the last picture folder; the chosen name's
    extension decides the format and `.png` is added otherwise. Errors show Java's message. In
    浮动棋盘模式 the main board picture is the 浮动主棋盘 window; while 浮动小棋盘 shows, the sub
    board picture is that window.
  Exports never replace the open record's revision or saved state otherwise; a failure leaves
  the old file untouched.
- File > 复制主棋盘到剪贴板 (`Shift+C`), 复制小棋盘到剪贴板 (`Alt+C`) and 复制棋谱到剪贴板
  (`Ctrl+C`) put the picture or the SGF text on the system clipboard; the board pictures come
  from the floating windows as for the 截图 entries.
- File > 存档与读档 or the toolbar's 存档 button opens Java's save-and-load panel: slots with the
  board picture, name and time; 新建存档, 保存 (asks first), 改名, 删除, 读取 (or a click on the
  picture), 全部删除, and the check boxes 鼠标悬停放大缩略棋盘, 自动存档 and 启动时自动恢复. A loaded
  slot opens as a new unsaved record without a file of its own (saving asks for a name) and the
  title shows the slot. With 自动存档 on (the default) the automatic slot is written every
  60 seconds and when the window closes; File > 强制退出 writes none. If the application ended
  without its exit save, the next start keeps the newest periodic save as the automatic slot.
  In 浮动棋盘模式 the slot pictures show 浮动主棋盘, taken with the position that window painted
  (not the one the main window showed when it asked). A slot keeps its picture only when the
  picture shows the position the record is saved at; a save whose picture cannot be taken, or
  whose position moved on meanwhile (stepping through moves in 浮动棋盘模式 while the automatic
  save runs), still writes the record, without a picture.
  With 启动时自动恢复 on, a start without a record to open resumes the automatic slot at the end
  of its main line. Slots live in this program's data folder (`save/`), never in Java's.

## Editing

- Editing, at the Java entries (Edit and Game menus, the top edit and markup buttons, the bottom
  bar, board clicks, the two board context menus and the Java keys):
  - A board click plays the side to play (交替落子) or, with 添加黑子 / 添加白子, that colour
    (right click the other one). Clicking the point of the next main-line move follows it, an
    equal existing variation is followed, otherwise a new last variation is added. Occupied
    points, single-stone suicide, multi-stone suicide unless the foreground engine's rules allow
    it, and an immediate ko recapture are ignored without changing anything. `P` passes; `,` plays
    the best candidate (or the previewed variation); a middle click plays the previewed variation;
    自动补完征子 continues a ladder. A pass in the previewed variation is played too, so the moves
    after it keep the colours the board shows (Java's middle click and `,` skipped the pass and
    gave the next move the wrong colour).
  - 插入黑子 / 插入白子 (Edit menu toggle or the empty-point context menu) put a move after the
    current one; 反色, 删除 and 移动 on a stone (stone context menu, or dragging with 启用拖动棋子)
    change it where it was played. What followed is played again and keeps its comments, markup,
    setup stones and other properties; stored analysis of the changed positions is dropped.
  - `Delete`/`Backspace` 删除一手 and `Shift+Delete` 删除分支 ask first (Java's "删除" dialog)
    when moves follow; the bottom bar 删除 does not ask. An answer applies only to the record,
    content version and move it was asked for. 撤销删除 / 恢复删除 (shown only when
    possible) and the context menu 撤销编辑 / 恢复编辑 / 清除编辑缓存 undo and redo the last
    delete, insert or stone edit. `Shift+Left`/`Shift+Right` move the current branch, `L` and
    设为主分支 make it the main line, 添加为分支 adds a previewed variation beside the line, its
    passes included (Java ended the branch at a pass). A move without `PL` whose new first
    continuation is a move plays on in that move's colour, as the record reads after saving and
    reopening (Java kept the old side to play until the record was reopened); the move's stored
    analysis is dropped when its side changes.
  - 显示落子矩形 (综合设置 > 对局与操作 > 鼠标交互与坐标格式; 是 / 仅对局时 (default) / 否): a
    small square in the colour to play marks the empty point under the pointer on the main board
    and 浮动主棋盘. 仅对局时 means a game against the engine (人机对局 or 分析模式对局) on your
    turn; 终局点目 never shows it, and it goes when the pointer leaves the board.
  - 回看 a stone: with 启用点击棋子回看 (Edit menu or 综合设置 > 对局与操作, off by default), or
    from the stone context menu's 回看 whatever that setting says, the board shows the position
    before that stone was played (the latest such move on the current line) and the stored best
    variation of that position, one more move every 分支回放间隔. Moving to another point
    (after 300 ms), leaving the board or moving in the record ends it, as in Java; releasing the
    button alone does not. It only changes what is drawn: the current node, the record's saved
    state and the analysis stay as they are.
  - Comments: click the comment pane to edit; the text is saved to the node it was opened on when
    another place is pressed or the position changes. While typing, keys never play or navigate.
  - Markup (标记工具, shown when switched on): letters and numbers count on (A, B, … / 1, 2, …),
    triangle, square, cross, the eraser and 清除标记.
  - 自由涂鸦 (the top toolbar button after 清除标记, shown with the markup tools; also found by
    function search): a layer over the workbench between the toolbars to draw on while
    explaining. Drag with the left button to draw 3 px lines; the buttons at its top right choose
    the blue, green or red pen (the chosen one framed), take back the last line, clear every line
    and close the layer, as `Esc` does. While it is open the board and panels take no clicks,
    right clicks, wheel or keys. The lines are never saved: they do not enter the record or mark
    it unsaved, and they go when the layer closes. Only the pen is kept (saved on closing, used
    the next time, imported from LizzieYzy Next).
  - 起始局面设置 (编辑 menu): setup mode is available on a record without moves (otherwise it
    asks to turn the current position into the starting position) while no foreground engine
    runs, and no engine starts while it is on. Clicks place black or white setup stones or erase
    them (right click the other colour); 黑先 / 白先 set the side to play (`PL`). Setup stones take
    no move number, so the bottom bar's 手数 jump lands on the node that shows the number asked
    for, also past setup snapshots within the record (Java counted nodes and landed a move short
    there). 将当前盘面设为起始局面 converts the current position.
  - 编辑棋局信息 (`I`: names, komi; a komi that is not a number keeps the dialog open with the
    field marked and 无效的数字 under it until the field is edited), 设置棋盘大小 (`Ctrl+I`; 其他's width and height fields show, on one line, only while 其他 is chosen; 其他 sizes are remembered), 新建 and
    the bottom bar 清空棋盘 (Java's "新的棋盘?" prompt with 不再提示, Cancel by default),
    清空棋盘 `Ctrl+Home` without asking, 交换黑白 and the rotations / mirrors
    (`Ctrl+Shift+Alt+Right`, `Ctrl+Alt+arrows`; rotation needs a square board), 交换落子顺序
    (changes the side to play when the engine analyses either side, else passes) and 试下 (`V`,
    bottom bar button hidden by default as in Java): the record is kept aside and comes back,
    with the position, when 试下 ends.
  - Every edit of saved content raises the document revision, so edits made while a save runs
    stay unsaved, and analysis is kept for every position an edit did not change.
  - 五子棋无提子规则 (综合设置 > 高级选项, asks "五子棋?" when switched on, off by default):
    moves capture nothing and a point without liberties is a normal move; records opened while
    it is on are read the same way. Positions already placed keep their stones when it is
    switched; it is not a Gomoku rule set (no five-in-a-row detection).
