# Analysis

Candidates, analysis information, the analysis modes, 问题手, 超级鹰眼 and rules.

## Analysis display

- Analysis: candidates on the board (win rate, visits, score lead), the variation shown when
  the pointer is anywhere in a candidate's square, as in Java, so moving between adjacent
  candidates goes straight from one variation to the next (captures are worked out by the
  core), the sub board cycling through
  candidates on click, the candidate tables, the win-rate graph, 统计 and Kata形势 (below), and
  the status and title lines. Candidates use
  Java's wood-backed allocation colours and row layout, including the separate visits font.
  Next-move dashed hints sit behind the labels; hovering a variation hides those hints until
  the pointer leaves. The bottom-bar analysis button uses pause/play
  icons and keeps its width when switching states. `Space` pauses
  and resumes for this session only (never saved); opening another record ends the pause (a
  paused 批量分析 stays paused, the pause being the batch record's). Time
  and visit limits stop the current position once and resume on the next one. Raising or
  unticking a limit (on the top toolbar or in 综合设置) lets a search a limit stopped go on at
  once when its visits and the time since it began are within the new limits; the resumed search
  stops again at the new limit. A stop by 空棋盘停止计算 is not lifted by a limit change. Results
  stay with the position, komi and rules they were requested for, so browsing quickly, switching
  records, changing komi or rules never shows another context's analysis; changing komi or rules
  discards the stored analysis like Java.
- 分析 黑 / 白 (top toolbar, shown with 自定义内容 > 选点分析控制): which sides analysis goes on for.
  It is a session choice, both ticked at every start and never saved. As in Java it is judged
  after each of your moves (including 停一手) and each browsing step or jump (forward, back,
  the variation tree, 跳转): when the side to move is unticked the engine stops there, without
  pausing; the next move or step to a ticked side resumes, and so does `Space`. Ticking or
  unticking the side to move starts or stops the current analysis at once. Opening or creating a
  record, 棋盘同步 and other whole-board syncs are not judged, and games, engine matches, AI 陪练
  and 自动分析 are not affected.
- Stored analysis and the Lizzie cache (分析 menu; 综合设置 > 高级 > 高级与性能, saved and taken over
  by the LizzieYzy Next import):
  - 启用 Lizzie 缓存 (on by default): a position's stored result is replaced only by a stronger
    one (more visits), after it was marked by 清除Lizzie缓存, or when it was made with another
    PDA than the engine now uses; automatic analysis, the playing engine of an engine match and
    总是覆盖 always replace. Off, every new result replaces the stored one. A live result is saved
    with the engine's PDA when it is nonzero, and with the breadth (广度) the engine had confirmed
    for it (see 记录选点信息到评论中 below).
  - 清除Lizzie缓存(全局) (`Shift+A`) / (此手) mark every analysed position or the current one: the
    analysis stays shown and saved, and the next result replaces it even when weaker. Nothing is
    sent to the engine.
  - 清除分析信息(全局) / (此手) remove the analysis of every position or the current one from the
    board, tables, graph and saved file (an erased position writes no `LZ` analysis, where Java
    still wrote a 50 % / 0-visit header). Then the current position is refreshed: the engine gets
    `clear_cache` if it lists that command, and a running analysis starts a new search. In 双引擎模式
    both engines' stored analysis is cleared and both engines are refreshed.
  - 空棋盘停止计算 (off by default): an ordinary analysis of the empty board (the root without
    setup stones) stops at its first result, without the limit notice; resuming it with `Space`
    searches on until the position changes. Games, engine matches and 自动分析 are not stopped.
- 显示 > 选点信息 > 总是显示黑胜率/目数 and 显示 > KataGo相关设置 > 目数显示 (计算贴目后目数差 /
  盘面目数差) are Java's two shared settings, both off by default, saved and taken over by the
  LizzieYzy Next import. The board candidates and the candidate table show the side to move, or
  Black with 总是显示黑胜率/目数 (the table's change column keeps Java's side-to-move difference); the graph,
  the statistics panel and the title always show Black. 盘面目数差 turns every shown lead into the
  board difference (plus the komi for Black, minus it for White) and switches the statistics
  label to 盘面. The 带评论 export follows the same settings.
- <a id="analysis-information"></a>Analysis information (Java menus, keys and defaults; the settings are saved and taken over by
  the LizzieYzy Next import):
  - Win-rate graph (显示 > 胜率图设置): Black's win-rate line, the score line or both, 面积填充
    (two-sided around 50 % when one curve shows), 恶手损失条, 鼠标悬停信息 and 初始最大目数差.
    The graph has a move axis along its foot, 25 / 50 / 75 % lines with their labels on the left
    and the score scale on the right, and a legend naming the curves in the plot corner the
    curves and 恶手损失条 cover least, its names on one row or stacked, whichever leaves them clear;
    it never covers a marker or a scale label, and the curves draw over it.
    Gaps without analysis are bridged by a dashed line that is never filled, an analysed move
    with no analysed neighbour shows as a dot, and a branch shows the main line dashed from the
    fork. The current move carries a guide and its markers. One readout at a time sits on the
    move axis, centred under its guide, the move numbers it covers giving way: hovering shows the
    hovered move's number, Black's win rate and the score lead; without a hover, the current
    move's readout shows only while the 胜率 panel (which reads the same values) is not shown.
    A graph without analysis, whether or not analysis is running, shows its grid and scales with
    no caption, as in Java, and a large
    graph sets its text a step up. Click or drag navigates (a click on a branch may jump to the
    main line through the fork), the wheel steps through moves, and a right click clears a
    selected table row or steps back.
    During an 引擎对局, and afterwards on that board, on a saved engine game (its root `DZ` tag)
    and on a watched 跑谱贡献 rating game, the graph is Java's engine-game graph: each engine's
    win rate as its own unfilled curve (Black's engine in the win-rate colour, White's in the
    theme's miss colour, drawn darker than the gap bridge while that colour is the default), one
    score curve from the KataGo side (the white engine when it is KataGo or Sai, else the black
    one; none when neither is), a readout of both engines' own win rates (as their curves plot
    them) and the lead, and a legend
    naming the two engines. Every save of such a board writes the `DZ` tag (`KW`, `KB` or `Y`),
    so a reopened game is one again. As in Java it ends with a new board, another record,
    清除Lizzie缓存(全局), starting 自动分析, or a 闪电分析, 自动棋谱快析 or 整盘精析 pass of the
    record that every position answered; a failed or cancelled one leaves it. 转为开局 reads it
    again from the record's `DZ` tag. Any other save, batch analysis copies included, writes
    `DZ[G]` for a KataGo record (KataGo is the foreground engine, the record holds KataGo
    results, or it was read with a KataGo `DZ` or rebuilt from a 跑谱贡献 game, until
    清除Lizzie缓存(全局) or 自动分析 ends that mark) and no `DZ` otherwise, so a record that is no
    longer an engine game never keeps its old tag.
  - 统计 shows the score label, the bar of both sides' win rates and 上一手 with the move's
    candidate rank and the change for the side that played it (against the position before, or
    two moves back when that one has no analysis). AI总评分 shows each side's mean match share
    over its analysed moves (a move counts as matching AI among the first 匹配AI候选数
    candidates with at least the given share of the most visits). Values the analysis has not
    produced are left out rather than shown as zero.
  - 选点列表 keeps the engine's order with the actual move marked or inserted (实战), Java's
    colours and resizable, remembered columns; a click shows a row's variation (the wheel over
    the list or the board lengthens it), a second click or a right click clears it. Columns start
    at their content's width (序号 only as wide as its labels), the actual move's row shows its
    rank with a small 实战 under it and each value with its change in small type after it
    ("15(实战)" / "50.4 ↓4.6" stay in the row's tooltip), and a narrow list puts the change
    under the value instead of cutting it. The pointer's row is shaded across every column,
    占比 included (the actual move's row keeps its loss-level colour, taken from the change as the
    cell writes it, to one decimal).
    独立选点列表 (`U`) opens it in its own window with 7 or 9 columns (sortable by header,
    also from the keyboard: `Tab` to the header, `←`/`→` to a column, `Enter` or `Space`),
    列表 / 柱状图 / 当前手 / 鼠标悬停, 总计算量 / 最高计算量 / 集中度, 总在最前 (`Q`) and a
    remembered position for each layout. It shows the side to move's values, as in Java. Its
    four switches at the foot are reached with `Tab` and toggled with `Space` (which then leaves
    分析 alone); a click on one keeps the focus on the list.
  - Kata形势 (显示 > Kata形势显示, the bottom-bar button, `.` with 使用快捷键): KataGo is asked for
    the ownership while it is shown, drawn on the main board, the sub board, both or hidden, in
    the five square styles; 按选点显示评估 shows a hovered candidate's own ownership, 记忆评估显示状态
    remembers the boards for the next start. Turned on, it shows with KataGo's next analysis
    output: KataGo restarts its search to report ownership, and that ownership is taken even
    while the stored result has more visits (the candidates stay until the new search passes
    them). When the analysis is paused or stopped by a limit, KataGo searches the position just
    until the estimate arrives and stops again; the pause or limit stop stays. The same happens
    when a hidden estimate is brought onto a board, and until that position's own estimate
    arrives no other position's is shown in its place. While a quick analysis or another task
    holds the engine, the estimate comes once it is given back; switching to another engine
    before it arrives drops that search, and the new engine stays paused.
  - 终局点目 (棋局 menu, `Ctrl+Q`, bottom bar when added): analysis pauses, clicks mark dead
    groups and 不计入 points, the 点目结果 window counts by area or territory (切换规则), 重新计算
    starts over, 确定 writes the result into the game info, and leaving resumes analysis. The
    core decides the result once and the window only shows it: the winner and the margin, a
    whole margin without `.0` (黑胜4目, 白胜0.5目), and 和棋 when the totals are equal, as they
    can be with a whole-point komi such as 7. When the foreground KataGo reports rules with the
    button (数子规则下收后方贴还0.5目: 是), equal totals go to the player who passed first on
    the way to the position (黑胜（和棋，黑方最先放弃着手）); if nobody has passed, it stays 和棋.
    Unlike Java, which put its localized wording (黑胜3.5目) into `RE`, the result is written in
    SGF form so other programs can read it: `B+3.5`, `W+4`, `0` for a draw, and `B+` / `W+` for
    a draw won by passing first.
  - 记录选点信息到评论中 (显示 menu, on by default): while an engine runs, the comment pane
    shows the move's comment with its analysis summary, and saving writes those summaries into
    the move comments. Saving also writes the analysis itself (`LZ`, `LZOP`) and opening a record
    reads it back, so a reopened file shows its analysis without an engine.
    - Each saved result keeps the breadth (广度, KataGo `analysisWideRootNoise`) it was made with,
      for the primary and the 双引擎模式 secondary engine separately: `wrn=<value>` follows the
      header's six fields and `rootVisits=`, as LizzieYzy Next writes it, with a known 0 written
      too. A breadth is known when the engine had confirmed it (start-up read-back or an accepted
      setting) for a KataGo result; 闪电分析, 自动快析, 整盘精析 and results of an engine match in
      genmove mode record none. Records without `wrn=` (older files of this product or of LizzieYzy
      Next), an empty or unreadable value, or one outside 0 to 2 read as unknown, never as 0;
      the rest of the analysis reads as before. Copying the record, 试下 and a followed live
      game keep each breadth; 清除分析信息 clears it with the analysis.
    - The summary shows a nonzero PDA (激进度) and a known nonzero breadth (广度) after the komi,
      each with its own label; an unknown or zero breadth is not shown.
    - Differences from LizzieYzy Next: Java counts an engine's breadth as 0 until it read one
      back, so its results are always known; here they stay unknown until the engine confirmed
      a breadth. Values written are re-read by both programs; tiny values (below 0.001) are
      written as plain decimals rather than Java's `1.0E-4` form.
- An analysis time limit of 0 seconds means 9999 minutes, whether it is typed into the top
  toolbar's 限制: 时间 field, set in 综合设置 or read again after a restart; the saved value stays 0
  (Java stopped the analysis at once when 0 was typed into the toolbar, but read the same 0 as 9999
  minutes after a restart).

## Dual-engine mode and automatic analysis

- 双引擎模式 (窗口 > 布局模式, `Alt+6`; 默认模式 `Alt+1`): a second engine analyses the same
  position next to the foreground engine. The window keeps its size, and the two equal boards
  are the largest squares that fit side by side, centred in the workbench: the foreground
  engine's results on the left, the secondary engine's on the right, each with its 主引擎 /
  副引擎 status strip right under it. The secondary engine is chosen in its own menu (`[n]: name`, or
  未加载引擎) with restart and shut-down entries; the same engine cannot be both (第一引擎不能与
  第二引擎相同). Each result belongs to the engine and the node it was requested for, so results
  arriving after fast navigation are not shown on another move. Pausing (Space) and the
  foreground engine's analysis limits stop both engines; the secondary engine's own limits
  stop only it. With fast engine change the previous secondary engine keeps running and is
  chosen again when the new one fails while starting; no secondary engine is chosen during
  setup mode. The game komi, record rules, GTP console commands and 纯网络 apply to both.
  Hovering a point shows each engine's own variation, clicking either board plays there.
  独立选点列表 (`U`) opens a 主引擎 and a 副引擎 window side by side, each with its own engine's
  candidates, actual move and score columns (also from saved results without an engine);
  closing either closes both. Saving writes the secondary analysis as `LZ2` / `LZOP2` (and its
  summary in comments with 记录选点信息到评论中); opening a record that has it in 默认模式 asks
  whether to switch. Leaving the mode stops the secondary analysis but keeps the engine for the
  next time; the mode is remembered across restarts, the secondary engine is chosen again each
  session, as in Java. Changes from Java: the secondary strip shows the secondary engine's own
  开启 / 暂停 and only shows visits and win rate when that engine has a result (Java showed the
  foreground's state and 0 / 50 %), it is no longer cut short when the window is wider than the
  two boards, and the comment summary compares with the secondary engine's own previous result.
- 自动棋谱快析 (综合设置 > 棋谱加载 > 打开棋谱后自动快速分析, on by default): after a record is opened,
  every main-trunk move without analysis is analysed in the background. Which engine does it
  follows Java: a KataGo `analysis` process started for the task, or the foreground engine
  itself. 精析设置 > 复用当前前台引擎 borrows the foreground engine whatever it is; otherwise it is
  borrowed when it is a cloud engine, when it is this client's managed Windows NVIDIA KataGo with
  TensorRT, when it is the managed CUDA build and the lightweight model is off or cannot run (for
  example its model is not installed), or when the analysis command's program no longer
  exists. That last check covers a program named by a path (not one found on `PATH`, nor a
  command on 精析设置's SSH host) while the lightweight model is not in use; the application log
  says so once per run of the program instead of every record failing quietly. A record that
  declares rules waits until the engine confirms
  them. The foreground engine stays idle while an attempt runs and resumes when the task ends. A
  borrowed engine is taken over with `stop` and its rules are read (without them it is given back
  unsearched); it searches each move to 16 visits (longer games get an overview of every 8th move
  first) with the record's rules or 精析设置's specific rules, and is given back with its own rules
  and the browsing position; only an answered hand-back counts as given back, otherwise it stays
  "引擎状态未恢复" until 重启当前引擎. A failed attempt lets the foreground engine analyse until
  the next attempt, which comes 3.6 s later and twice as late after each further failure, up to
  30 s (the status line says so). Results are stored on the node they were requested for under
  闪电分析, never mark the record as changed and are saved with it like any analysis; results for
  a record that is no longer open, or asked under rules settings changed since, are dropped.
  Pausing analysis (Space) also cancels the record's quick analysis for good (resuming does not
  bring it back; a newly opened record starts afresh); opening another record while the engine is
  borrowed waits until it is given back.
- 精析设置 (分析 menu): the analysis engine command, 单步计算量, current or specific rules, 总是覆盖,
  preload, auto quit and 复用当前前台引擎 with its availability. A command that was never edited
  follows the current engine (`gtp` becomes `analysis` and the config becomes the `analysis.cfg`
  beside it, created from KataGo's example when missing; the dialog then says so under the
  command, with the file's path, instead of Java's separate message); 选择引擎 makes it the same way from a
  saved engine, and 自动生成 asks for the KataGo program, model and config files. 远程引擎 with
  设置 runs the analysis command on an SSH host instead (see [remote engines](engines.md#remote-engines)); the
  lightweight quick-analysis model is a file of this computer and is not used then. When it is
  used, its command carries the foreground KataGo's backend settings (DirectML, or OpenVINO with
  its cache folder and NPU device), so it runs on the same backend. The hint's
  这里 opens KataGo's analysis engine documentation in the system browser.
  - Batch size: KataGo pads every batch to `nnMaxBatchSize` on DirectML and on OpenVINO NPUs (and
    for any command with `onnxPadBatch=true` or `metalPadBatch=true`), and the bundled
    `analysis.cfg` sets 64. As in Java, every analysis process started for such a command
    (quick, flash, batch and whole-game analysis, and the preload) adds
    `nnMaxBatchSize = max(2, (analysis threads × search threads + 1) / 2)`, the size KataGo picks
    for those backends, when the configured size is larger; a quick request's 2 × 1 threads run
    batches of 2 instead of 64. A size written in the command's own `-override-config` is kept,
    and commands for other backends (CUDA, TensorRT, OpenCL, Eigen, Metal) are unchanged.
  - 启动Lizzie时预加载引擎 starts the analysis process with the configured command when the
    application starts, as in Java: at once, or, when the analysis depends on the foreground
    engine (复用当前前台引擎, a cloud foreground engine, or this client's Windows NVIDIA,
    TensorRT or OpenCL KataGo), once that engine is ready. No process starts when 闪电分析 would
    borrow the foreground engine (复用当前前台引擎, or a cloud foreground engine as below). Nothing is preloaded while
    analysis is paused or 自动分析, 整盘精析, a game or an engine match runs, or when the engine it
    depends on failed (also failed to launch). A record still being read (at start-up, the record
    given on the command line or the resumed game) is waited for; as in Java, opening an SGF
    record runs its engine sync (at once when there is no engine), whose end ends the preload,
    and a preload waiting for an opened record's rules to reach the engine gives up once they
    have (or were refused). A GIB record has no engine sync. Switching or restarting the engine,
    pausing, starting 闪电分析 or 自动分析 and changing the lightweight model also abandon a waiting
    preload; saving 精析设置 never starts one. Unlike Java, unticking the option while a preload
    waits cancels it. A failed preload is only logged, with no dialog and no retry.
  - As in Java, an idle local analysis process (preloaded, or kept after 闪电分析) ends as soon
    as the foreground engine starts analysing a position or a stone is placed, so it stays only
    while the foreground engine is idle (for example with no engine). One on the SSH host stays.
    The process ends with the application.

## Analysis runs

- 闪电分析 (分析 menu and the toolbar's lightning button): 整盘速览 (`Ctrl+B`) asks every main-trunk
  move, 局部精析 asks from its start move up to, not including, its end move (an empty field means
  from the first / to the last move; the range is remembered), and 全部分支精析 asks every move of
  every branch. Moves that already have more than 精析设置's 单步计算量 are skipped unless 总是覆盖 is
  on. Like Java the run uses 精析设置's analysis engine (a running quick analysis ends and hands
  its process over) or borrows the foreground engine the same way quick analysis does: with
  复用当前前台引擎, or when the foreground engine is a cloud engine, 精析设置's command was never
  edited and its 远程引擎 is off. Without an analysis command (and nothing to borrow) it offers 精析设置 first and then starts. A
  progress window (进度 n/m) blocks the workbench: 隐藏界面 hides it while the run continues,
  取消分析 ends the run and keeps the answers so far (an analysis process ends and the foreground
  engine it stopped stays paused until resumed; a borrowed engine is given back), and GTP控制台
  stays usable. Completion shows 分析完毕! for a second, steps from the root to the first
  move and lets the foreground engine analyse again unless it was paused. A rejected request ends
  the run with Java's failure message; a failed analysis process shows the engine failure and then
  精析设置 with 确定并重新计算; a borrowed engine that cannot be given back stays "引擎状态未恢复".
  Changing 精析设置's rules during a run ends it as a failed request, as in Java: answers asked
  under the old rules are not stored and browsing does not step to move 1.
  Results are stored like quick analysis results; opening another record ends the run silently.
  Each run searches the positions as they were when it was started: a position edited, deleted
  or added while it runs gets no result from it, answers land only on the node they were asked
  for, and browsing stays where the user went (only completion at the root steps to move 1, as
  in Java). A cancelled run's late answers never count for the next run.
  On a borrowed 智子 engine, 整盘速览 (also a 局部精析 with both fields empty) of at most 500
  visits per move waits for fewer network round trips, as in Java: the first position is set up
  with its moves written up to eight ahead of their answers and every other setup command on its
  own, and is searched once all of them are answered; after that the move to the next position
  ends the finished search in place of a separate `stop`. When the next position is at most eight
  moves ahead, its other moves and its search are written with that move; further ahead, the
  other moves wait until the finished search has ended and that move is answered, are then
  replayed with at most eight unanswered at a time, and the position is searched once all of
  them are answered, as in Java. A finished position's result is stored only once both the end
  of its analysis and the answer to that move have arrived, in either order. The last position,
  and one that needs the board rebuilt (setup stones), still end with `stop`. When the engine
  refuses such a move, the finished position keeps its result, the search written behind the
  move is discarded and the run ends as a failed request with the engine given back; unlike
  here, Java drops the finished position's result too when the move is refused (Java
  `AnalysisEngine.finishFailedRequestDispatch`). A run cancelled while part of a position's
  setup is still unwritten, or after the engine refused a setup command, gives the engine back
  with the whole position rebuilt; cancelled once every setup command was written, it waits for
  their answers and then gives the engine back the usual way, synced to the position the main
  window shows: when the engine already holds that position, nothing is sent to its board;
  otherwise, when the engine supports `undo` and both
  positions are in the same record, on the same board size and after the same last node with
  setup stones (the root when there is none), with `undo` and moves; otherwise the whole
  position is rebuilt. A setup not answered in time counts as refused.
  Unlike Java, the search of a position at most eight moves ahead is written without waiting
  for the move's answer; the end of the finished search and the move's answer are waited for
  1.2 seconds from the move, while Java waits 8 seconds while the search
  has not ended and 1.2 seconds after, counted from the engine's last activity. When that wait
  runs out, nothing from the finished position is stored, a `stop` ends what the engine is still
  searching (the next position's search only when it was already written, as it is up to eight
  moves ahead) and the run ends as a failed request, the engine given back with its position
  rebuilt; on this timeout Java, too, keeps nothing from either search. Searches of a borrowed
  engine report every centisecond, below Java's overview cap of 10. 自建算力 links, local
  engines, the other analyses and larger budgets keep stopping between positions. This was
  measured with the local fake service only; timing against the live service has not been
  measured.
- 强制计算区域 (toolbar region buttons, Alt+drag, the board's right-click menu): 设置强制计算区域
  / 设置强制不计算区域 lights its button and the next drag on the board selects the intersections
  inside the rectangle (Alt+drag always selects a calculation region; Alt+click clears an existing
  region, like 清除强制区域). The foreground KataGo request then carries `allow`/`avoid` for both
  colours; the depth comes from each button's popup (限制整个搜索过程 999, 仅限制第一手 1, or
  自定义限制手数, saved as `select-*-moves`). The board shades the region. A toolbar or Alt
  selection stays for later positions until cleared; a right-click 只分析此点 / 增加分析此点 /
  去除分析此点 (depth 1) or 不分析此点 lasts for that request only unless 持续分析/不分析 is
  checked; 清除分析/不分析 clears it. Regions are session state: they never change the record and
  belong to the open record only (批量分析's searches of its own records never carry them).
  Stored results of the position give way to the next restricted live result.
- <a id="track-point"></a>选点重点研究 (right-click 评估此点 / 取消评估 / 清除所有评估选点 on an empty point): on a local
  KataGo whose `kata-analyze` accepts `focus`, each tracked point gets extra search until its
  candidate reaches 选点重点研究累计计算量目标 (综合设置 > 引擎与分析, default 500) or makes no
  progress for 8 seconds, counted from the current search (a stored result with more visits does
  not count, and while points are tracked the position shows the current search's result).
  Adding or removing points re-sends only the analysis request, so KataGo keeps its search tree
  and the ordinary analysis time limit keeps counting; the engine is not restarted. The board
  draws a dashed outline in the move-rank colour of the point's candidate against the best one
  (综合设置 > 主题 > 关注点质量外框, with its opacity) and a blue progress ring while it is searched.
  Tracked points belong to one position, engine and setting: browsing, editing, komi/rules
  changes or another engine end them, and pausing ends the extra search. A point is taken only
  while the foreground engine analyses the position: while analysis is paused, stopped by a time
  or visit limit or waiting under 分析 黑 / 白, the menu item is disabled as 分析已暂停，不能评估此点
  and its tooltip says to press `Space` to resume first; points already tracked stay. A background
  task borrowing the foreground engine (整盘精析, 闪电分析, automatic quick analysis) interrupts
  the extra search; when the engine comes back to the same position, the interrupted points are
  searched extra again, counted from that search, and an engine still searching the position
  (整盘精析 on its own process after `Space` resumed the foreground engine) is sent nothing new.
  Whether analysis goes on after the hand-back is still up to the user's pause. Support is decided
  by each engine instance's own probe (`kata-analyze … focus pass 0`, then `stop`) when it starts,
  restarts or becomes the foreground engine, paused or not; the probe's output is never shown as
  analysis and never resumes a paused engine. An engine that rejects `focus` (for example the
  official v1.18.1 release build, or a 自建算力 link, whose adapter rejects the probe without a
  remote query) keeps ordinary analysis, and the menu item is disabled as
  选点评估需要升级引擎; a failed probe says so and is repeated by restarting the engine. Unlike
  Java, which keeps the item's name and adds the reason in brackets (评估此点（分析已暂停）), a
  disabled item names only the reason. Java keeps tracked points after 整盘精析 only when the engine
  is still searching the position and otherwise sends the position again, which ends them; here the
  interrupted points are searched again. This client does not ship a KataGo build with `focus`.
- 自动分析 (`A`, 分析 > 自动分析, or the bottom bar 自动分析 popup) opens Java's single-record
  settings: start/end move, per-position time, total visits or first-candidate visits (any limit
  advances), Black/White, all branches, stronger analysis on large fluctuations, pause-exit and
  automatic SGF saving. An empty start means the current position; a positive start begins at
  the position before that move. Defaults are start 1, 2 seconds, both sides, main line,
  pause-exit and auto-save on. It uses the normal foreground GTP engine, not another analysis
  process, and hands a running quick analysis back first. The board follows its progress;
  reverse-child depth-first traversal visits side branches before the main continuation.
  Stop (分析 > 终止自动分析 or the settings dialog) keeps the current position and results.
  Natural completion optionally strengthens the before/after positions of sufficiently large
  win-rate or score changes; forced stop asks before that phase. Space exits without saving when
  手动暂停分析则退出自动分析 is on (the exit notice can be disabled); otherwise it pauses the
  run until analysis resumes. Record or engine replacement ends the run without transferring it;
  positions deleted after the run planned them are skipped.
  Automatic saves after at least one completed position use the existing serial save lane:
  `<name>_已分析_<yyyyMMddHHmmss>.sgf` beside the source, or `AnalyzedGames/<timestamp>.sgf` in
  this client's application data directory for a new record. They are copies, not a rename of
  the source. The root gets Java's AI-match/top-ten-difference summaries for sides with at least
  ten evaluable moves; like Java, the open record shows them too without becoming unsaved.
- 批量分析 (`Ctrl+O` on the board, 分析 menu or the 自动分析 popup; also several record files
  dropped on the window) and 批量精析 choose several SGF/GIB files; as in Java, the first record
  is read before Java's settings dialog opens (an unreadable first record ends 批量分析 without
  the dialog; stopping automatic analysis during that read cancels the batch). As in Java,
  choosing or dropping records for either batch, and 进度表's 开始/结束, check 自动保存棋谱 for
  single-record analysis before the dialog shows, even if it is then cancelled; 开始/结束 starts
  批量分析 of the remaining rows the same way, reading their first record again. 批量分析 uses
  the 自动分析 fields (its start move defaults to the first move and
  its records are always saved); 批量精析 asks for the move range, 每手总计算量
  (`batch-analysis-playouts`, default 100; a search uses at least 2) and 分析所有分支, and its 设置
  button edits that value in 精析设置. Each record is read
  and analysed in turn, then saved beside its source as `<name>_已分析_<yyyyMMddHHmmss>.sgf`
  (always SGF; the source is not changed, and the copy keeps the source's secondary-engine
  analysis, `LZ2` / `LZOP2`, with all of its candidates whatever 最大候选点数 is, as Java reads
  those tags; variations follow 变化长度 as in Java). Unlike Java, the records are analysed as background
  documents with their own komi and declared rules: the open record stays on the board and can
  be browsed, edited and saved meanwhile, and nothing the batch does marks it saved or moves it.
  批量分析 runs automatic analysis with the foreground engine (which follows the batch record
  while it runs); 终止自动分析 or 进度表's 开始/结束 asks about strengthening as single-record
  analysis does, saves the current record and ends the batch (while the next record is still
  loading, it ends the batch there). 批量精析 uses the 精析设置 analysis process (or the borrowed
  foreground engine, decided as for 闪电分析 when the batch started) for the whole batch and shows its
  progress window; 取消分析 ends the engine without saving the current record, which stays first
  in 进度表 with the results it has, so 开始/结束(闪电模式) continues from it and asks only for
  the positions still below the requested visits (all of them with 总是覆盖已有分析结果). A
  borrowed engine searches a record that declares no rules with the rules it had when it was
  taken over, not with those of the record before.
  批量分析进度表 lists the current record and the ones still to
  analyse (finished ones leave the list), with the current record's progress, 增加棋谱, 清空
  (which stops a running batch first), and per-row 优先 / 上移 / 下移 / 删除; it opens by itself
  when 批量分析 of several records starts, and closing it leaves the batch running. A record
  that cannot be read ends 批量分析 naming that file, as in Java; 批量精析 reports it and goes on
  with the next record (Java analyses the previous record again and saves it under the
  unreadable file's name). Unreadable records and any save that fails are listed when the batch
  ends, and records already saved stay; a new batch starts only after the previous one's copies
  are written. The queue is not kept across restarts (Java keeps it only in memory). While a
  batch runs, including while its next record loads, single-record automatic, flash and
  whole-game analyses are refused with Java's conflict message. While a game against the engine
  runs or gives its engine back (or another mode holds the engine), choosing, dropping or
  starting either batch is refused with that mode's message before any record is read, as Java
  refuses loading a record in a game.
- 整盘精析 (分析 menu, `Ctrl+Shift+B`, or 自动分析 popup): a modeless dialog selects 500, 1,000,
  3,000, 10,000 or a custom 500–1,000,000 visits per position. It first fills the missing
  32-visit overview of the starting position and every main-trunk move, then searches missing
  deep results; real passes count, dummy passes and side branches do not. Deeper cached results
  are reused even with 总是覆盖 enabled. The
  progress bar gives the overview 20% and deep analysis 80%; a stored engine benchmark supplies
  the pre-start estimate, otherwise the dialog shows the ordinary visits hint. 暂停分析 closes
  the process or returns the borrowed foreground engine; 继续分析 re-plans only missing results.
  停止分析 keeps all completed results. Closing the dialog hides an active session; reopening
  shows it again. Completion closes it and shows a five-second result notice; with a borrowed
  engine this happens once the engine is confirmed back (until then progress stays at 99%), and a
  failed return reports the engine error instead. Browsing remains
  available throughout. The analysis process uses KataGo's whole-game throughput thread profile;
  an explicitly accepted matching whole-game measured profile takes precedence after off-thread
  artifact/hardware verification (stale or ambiguous profiles use the normal thread profile).
  Borrowing the foreground engine (复用当前前台引擎, or a cloud foreground engine as for 闪电分析)
  uses the same sequential foreground lease as quick analysis; a borrowed search
  is given up only after 8 s without any report from the engine (one that keeps reporting may
  take longer, as in Java); switching the
  foreground engine during such a run, or while it is still returning the engine after its last
  answer, stops it with its results kept; the new engine analyses at once. The foreground
  engine stopped by a dedicated run resumes on completion, cancellation or failure unless the
  user paused it. Main-line edits, rules/komi changes or replacing the record stop the task
  safely; game-info and komi editors refuse changes during the session. Analysed nodes show
  suggestions, variation previews, win rate/playouts and move evaluation without changing saved
  display preferences; this override ends on another document. Results are labelled 整盘精析,
  never make the record unsaved, and remain available for an explicit SGF save. With 精析设置's
  远程引擎 the run uses the remote analysis engine (measured tuning describes this computer and
  is not applied). The chosen depth is saved on start in `wholeGame.deepVisits`;
  invalid stored values fall back to 1,000, matching Java.

## 问题手, 超级鹰眼 and rules

- 快速曲线轻量模型 (引擎设置 > 权重管理): the official lightweight b10 model is downloaded on demand
  (size and SHA-256 checked), which turns 自动使用 on. A model file is used only while its SHA-256
  matches the catalog (checked again when the file changes); with 自动使用 and a KataGo of 1.17 or
  later in the foreground, quick analysis runs it in an analysis process of that KataGo. On
  权重管理 the block shows 未下载 with 按需下载, or once downloaded the 自动使用 switch; with a
  foreground KataGo known to be older than 1.17 the switch cannot be turned on (one that is on can
  still be turned off) and the requirement with 去引擎包页 shows under the description.
- <a id="problem-list"></a>问题手 (the 评论/问题手 panel): moves from move 2 on the main trunk whose player lost at least 10
  win-rate points against the analysis of the position before, best moves excepted, for black or
  white, sorted by loss or move number, with Java's empty states and the 评估中 / 已评估 / 评估完成
  status. The header holds only the 评论 and 问题手 tabs and that status; the 黑棋 / 白棋 switch
  sits at the start of the list's toolbar, before the sort, and each half shows how many problem
  moves that side has (0 when it has none), growing as an evaluation finds them; the old total
  ("N 手") is gone, as in the Java version. The switch is a pair of radio buttons (Tab reaches it,
  arrow keys pick a side; B / W on the focused header still pick one), each read as its side and
  number, with "N 手" as tooltip and description. In a sidebar too narrow for it, a number goes
  under its side's name and then the 白棋 half under the 黑棋 one. A mouse press on a half picks
  the side without taking the focus, so the workbench keys keep working. Clicking a row goes to
  the position before the move and marks it. The page, side, order and the
  显示评论/问题手面板顶部控制条 choice are remembered.
  Differences from Java: Java (`ProblemSideToggle`) draws a stone in each half, keeps each half on
  one line and stacks the halves as soon as they no longer fit side by side; it reads a half by
  its side's name alone, with the count as description, and a click on a half takes the focus. A
  row here keeps the move and its details on two lines, where Java puts them on one line with
  larger type when they fit (Java `BlunderListPanel`).
- 超级鹰眼 (`Y`, 视图 > 面板 and 分析 menus, the top toolbar's eye button, the bottom-bar button when
  enabled): a separate window on the analysis already stored with the record (nothing is
  analysed for it). Its 统计信息 page shows each side's 吻合度, 吻合率, 第一选点率, average score and
  win-rate loss and the loss distribution (the labels between the two sides share one size; where
  they do not fit, the column widens up to a third of the page and past that the labels shrink, so
  none runs under the bars); 简易列表 lists Black's and White's moves; 详细列表
  lists the checked sides' moves (12 columns with KataGo, 9 without), sortable by every column
  (the change columns cycle largest change, largest gain, largest loss; the header shows `|Δ|`
  and an arrow, or the arrow alone, and names the order). 胜率吻合 labels its win-rate scale on
  the left and, with KataGo data, its score scale (`B+` / `W+`) on the right; its readouts carry
  their units. The score readout moves beside the win-rate one where the two would overlap, and
  the current move's readouts show from move 2 without a mouse-over and stay inside the chart
  (Java left them out near the start, measuring against an absent mouse-over); with a mouse-over
  they give way when the two win rates would overlap as drawn (Java compared only how far apart
  they start). A move counts only when
  the position before it is analysed, its losses only when both positions are, and a
  first-candidate move loses nothing. 列表筛选 sets the win-rate / score / visits thresholds of
  the lists and 置顶当前手; 统计阈值 sets the loss bands; 分支 chooses the main trunk or the current
  line; the 统计 range is 当前, 全局, 布局, 中盘, 收官 or a custom move range. Below, nine charts
  (胜率吻合, 吻合度走势, loss distributions and statistics, 分段吻合度, 翻车现场) can be clicked, dragged
  or scrolled to browse. Clicking a row goes to the position before the move and marks it; under
  主干 only main-trunk moves can be chosen; during 自动分析 row clicks are ignored as in Java, chart
  clicks are not. A click on one record that arrives after another record opened is ignored. A value the stored
  analysis does not have (for example the score of a position analysed by Leela Zero) is an empty cell rather
  than Java's 0. A figure under the charts with no move to average (for example before any move
  is analysed) reads "—", or "已分析0手，尚无可计算的样本" for a side's whole sentence, where Java printed
  NaN, or 0 for a stage's loss. 关于吻合度's formula image carries the same formula as text for
  screen readers and sits in the dialog's own ground in either colour mode.
  Right-click a list for 导出为xls (a UTF-16
  tab-separated file named `.xls`, as Java writes it); the menu key or `Shift+F10` on a list opens
  the same menu under the chosen row, and it takes the menus' keys (`Up`/`Down`, `Enter`, `Esc`,
  focus back where it was). `Q` keeps the window on top. The page and
  chart tabs, the filters and the 统计 range (radio buttons) are reached with `Tab`; in a tab row
  `Left`/`Right`, `Home`/`End` choose the tab, and `Y`/`Q` work everywhere except in a text field.
  Each list's header row and body are a `Tab` stop each: in the header `Left`/`Right` choose a
  column and `Enter`/`Space` sort by it (the sorted column is announced); in the body `Up`/`Down`,
  `Home`/`End` move the selected row and `Enter`/`Space` go to its move, as a click does.
  双引擎模式
  opens a second window on the secondary engine's analysis. The open state, page, chart, filters,
  range, the primary window's bounds, sort and column widths are remembered; the window reopens
  at start when it was open. Java's `badmoves-always-ontop`, `show-badmoves-frame`,
  `movelist-*`, `move-list-*`, `moveList-selected-branch`, `show-*-matchai`, `opening-end-move`,
  `middle-end-move`, `game-statistics-custom-*`, `*-diff-range*`, `loss-panel-select-winrate` and
  `match-ai-firstmove/lastmove` are imported (an unmatched range selects 其他 with the imported
  custom moves, 10–200 by default, as Java does); window coordinates are not. Difference from Java:
  总在最前 is remembered (Java saved it under `badmoves-always-on-top` but read
  `badmoves-always-ontop`, so it never survived a restart; the former key is reported as unused).
  Not yet available: the 显示独立超级鹰眼 settings checkbox (with the settings dialog) and the
  engine-game hint.
- Rules: an SGF record's `RU` is applied to KataGo (`kata-set-rules`) before analysis. When the
  engine cannot confirm it, a dialog asks whether to continue with the engine's current rules
  (no pauses analysis). The rules caption names the rules KataGo reports together with the game
  komi. The core keeps one table of rule sets, each KataGo rules with the komi that belongs to
  them, in this order: 中国规则 2027 (komi 7), its 平局时最先放弃着手一方胜 variant (Chinese rules
  with the button, komi 7), 中国规则 2002 (7.5), 日本规则 (6.5), 中国古棋 (7.5), Tromp-Taylor (7.5)
  and 应氏规则 (7.5). Rule sets with the same rules are told apart by komi; one whose rules are its
  own is recognised whatever the komi. Java's 中国规则 2027·平局时白方胜 is not offered: it is the
  same rules with komi 7.5 and scores exactly like 中国规则 2002, so settings that hold it (the
  rule set chosen in the 规则面板, the 引擎对战 本局规则 entry, or a Java `rule-preset` brought
  over by the Java import) read as 中国规则 2002. The caption shows a short name for the two 2027
  rule sets (中国规则2027, 2027·平局先停胜) and otherwise the rules' name; it changes with the komi
  as well as the rules, so Chinese rules with komi 7.5 read 中国规则 and with a komi of no rule set
  (such as 6.5) still 中国规则. The same table gives the komi of an even game under the current
  rules: the recognised rule set's komi, otherwise the komi new games start with after a handicap
  game (the chosen rule set's, else 7.5), otherwise the current game komi. KataGo's Japanese and
  Korean presets have 未提净死子时允许停一手 off, as KataGo reports them; territory scoring does not
  use that field, so territory rules keep their name (日本规则) whichever way it is set. The same
  comparison names the engine game's 本局规则 and the 野狐 rules.
- <a id="rules-panel"></a>规则面板 (KataGo规则设置; `Shift+D` without 本局规则 to show, and 引擎规则 in the menu), top down:
  典型规则, a list of the seven rule sets (each with its komi in brackets) and 自定义, the current
  one selected; 贴目, a stepper (0.5 steps) starting at the game komi; 启动时自动应用; then
  逐项设置, the seven rules. Picking a rule set fills in its rules and komi and turns 启动时自动应用
  on; 自定义 changes nothing. After any change of the komi or a rule the list selects the rule set
  the rules and komi now are (2027 at komi 7 changed to 7.5 becomes 中国规则 2002; a changed rule
  matching no rule set becomes 自定义). In a handicap game the komi field keeps the game's komi and cannot be changed
  (让子棋：只换规则，贴目不变); picking a rule set there fills in only its rules. `Tab` walks the list,
  the komi, the switch, every rule and the buttons; `Up`/`Down` in the list pick a rule set as a
  click does. 确定 applies it
  all as one operation: first the settings are saved — with 启动时自动应用 on, the rules become
  KataGo's startup rules and a picked rule set becomes the chosen one, its komi the komi of the
  新对局 and 引擎对局 dialogs and of a cleared board on any engine (in a handicap game too); with
  自定义 picked last no rule set is recorded and those two komi stay as they were, even when the
  rules and komi match a rule set; with 启动时自动应用 off no default changes and 启动时自动应用 is
  saved off.
  A failed save is reported and nothing reaches the engine. Then, outside a handicap game, a
  different komi goes to the game and to KataGo, before the rules; last KataGo gets the rules. The
  panel closes once KataGo reads the rules back and otherwise stays open with
  设置引擎规则失败, 确定 usable again; that is also what happens when the KataGo process that took
  the rules ends before reading them back, and a KataGo started in its place does not count for
  that 确定. 确定 after a failure sends the rules to KataGo again, also unchanged ones. 取消 and the
  close box discard every change. Without a ready KataGo, during an
  engine game, while 整盘分析 starts or runs and while another task holds the engine, 确定 is
  refused with the matching message. The chosen rule set counts only while KataGo still starts
  with its rules; once the startup rules are others it no longer applies (Java `RulePreset.chosen`).
  Java's `rule-preset` setting is imported with `new-game-komi`, `new-engine-game-komi` and the
  startup rules. 精析规则 and 本局规则's 自定义 keep the rules editor with its five 典型规则 buttons.
  Difference from Java: Java offers the rule sets as a menu on a click of the rules caption,
  applied at once and always remembered for new games, with 更多规则设置… opening the rules dialog;
  here they are this panel's list, applied with 确定 and remembered only with 启动时自动应用 on, and
  a click on the caption does not open a menu. The panel's 贴目 stepper takes the place of Java's
  note that the komi differs from the rules' usual komi.
