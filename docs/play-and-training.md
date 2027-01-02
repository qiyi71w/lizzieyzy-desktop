# Games and training

Games against engines, **AI Coach** (AI 陪练), **Strength estimate** (棋力评估), **AI Commentary** (AI 解说)
and life-and-death problems.

On a Gomoku record, **AI Coach**, **AI Commentary**, **Strength estimate** and the
life-and-death problems (**Tsumego frame** (死活题), **Local study** (局部研究), **Capture Tsumego**
(抓取死活题) and the problem pictures **Open tsumego picture** (打开图片) and **Paste tsumego
picture** (粘贴图片识图)) are unavailable: their menu items and toolbar buttons are greyed out with
the reason as their tooltip, function search lists them as unavailable with the same reason, and
their shortcuts show it instead of acting. Opening a Gomoku record, or making the empty record a
Gomoku one, closes the **AI Commentary** window; going back to a Go record makes everything
available again.

## Games

- Games against AI (**Game** (棋局) menu, `N` / `Alt+N`, the toolbar's **New game** (新对局) button):
  Java's **New game (genmove mode)** (新对局(Genmove模式)) and **New game (analyze mode)** (新对局(分析模式))
  dialogs choose the engine, colour, **Continue from the current position** (当前局面续弈), handicap (KataGo may
  choose the points with **Enable free handicap (KataGo only)** (自由让子(仅支持KataGo))), **Komi** (贴目) (starting at the chosen engine's **New-game komi** (新局贴目) from the **Engine list** (引擎列表), see [Engines](engines.md#engine-list-and-engine-options), and again when another engine is chosen), **Limit My Time** (限制我的用时) (**Main
  time (min)** (保留时间(分)), **Byoyomi (sec)** (读秒(秒)) and **Times** (次数), with countdown
  sounds configurable in **Config** (综合设置) > **Play & Controls** (对局与操作) > **Byoyomi sounds**
  (读秒声)), the engine's
  time (**AI Time Per Move** (AI每手用时), a raw GTP time command, KataGo's **Byoyomi** (读秒制) /
  **Fisher** (加秒制) / **Absolute** (包干制) or the engine's own time; the **Custom Compute** (自建算力)
  engine takes only **AI Time Per Move** or its own time, and a Genmove game or a continued game
  with another clock is refused before anything is saved, with Java's message), KataGo visit limits,
  **AI ponder** (AI后台思考), **Enter play mode** (进入对弈模式) (analysis hidden during the game), the
  candidates shown for each side and **Auto Save Game Record** (自动保存棋谱); the **New game
  (analyze mode)** dialog adds **AI Use Raw Net Only** (AI只使用纯网络思考), Java's resignation thresholds, **Disable
  analysisWideRootNoise in Game** (对局时不使用分析广度拓展) and the AI move settings (time, total or
  first-candidate visits), remembered as the automatic-move settings that **AI time use
  settings** (修改AI用时) and **Board synchronization tool** (棋盘同步工具) also set. A game has started only
  once the engine answered its setup (moves are refused with Java's "wait for the engine" message
  until then). A game on a new board first sets KataGo back to the startup rules when those are
  applied at startup (see [new boards](records.md#new-board-rules)), also before the engine's
  first move when it plays Black. The engine's move becomes the record's next move only if it
  answers the game, record
  and position it was asked for; a late answer after **Regret move** (悔棋), a new board, the end of
  the game or an engine exit changes nothing. **Pass** (停一手) (`P`), **Pause** (暂停) /
  **Continue** (继续), **Regret move** (back to the human's previous turn), **Resign** (认输) (no
  confirmation), **Stop game** (结束对局) (`Space`) and the engine's own resignation or the human's
  timeout end the game as Java does: the result (B+R, W+R, B+T, W+T) is recorded, the played line
  becomes the main line, the game is saved as `MyGames/<time>(<black>_Vs_<white>).sgf` among the
  automatically saved games (**File** (文件) > **Open auto-saved games** (打开自动保存的棋谱) opens their
  folder, and the dialog's **Auto Save Game Record** (自动保存棋谱) switch shows it), and analysis
  stays paused; a finished game is counted with **Game** > **Final score** (终局点目). If that save
  fails (the
  [engines and games folder](settings-and-data.md#location-of-the-engines-and-games-folder) may be on a disk
  that is not connected), `Game not saved automatically` says why and where at once, and **Save as** (另存为)
  there saves that very game, even when the next one is already running; the open record and its
  unsaved changes stay as they are. The notice stays until the game is saved or you choose
  **Don't save** (不保存). Closing the program with such games asks once for all of them: **Stay**
  (留在应用中) goes back to the notices, **Exit anyway** (仍然退出) loses the games. While a game runs or gives its engine back, opening records,
  browsing, engine switching (also a resource plan's **Switch to this engine now** (立即切换引擎); saving
  the plan without switching stays available), komi/rules changes and the other analysis modes are
  refused; the engine is given back only after it answered the game's setup and confirmed the
  restore of the parameters the game changed (`maxTime`, visit limits, `analysisWideRootNoise`). A
  refused or unconfirmed restore leaves the engine marked unrestored; when the engine refuses the
  position (`play`) behind which its move was asked, the game ends as failed and that move's answer
  is ignored (Java fails an engine game the same way); an engine that never answers the move it is
  thinking about can be restarted or closed to end the wait. Opening a new-game dialog ends a
  running game and pauses analysis (cancelling resumes it); an analysis-mode game turns automatic
  moves on for the engine's side and off again at its end, and **Final score** stops the game's
  analysis. Enter / `Alt+Enter` and the **Game** > **Continue game against AI** (人机续弈) menu items
  continue from the current position; **AI time use settings**, **AI Random Opening** (AI随机开局) and
  `Alt+,` (one engine move) are available. Replaying a Go record onto a new board for a Genmove
  continued game carries the original record's declared rules (see
  [record rules](records.md#record-rules)). Differences from Java: results are always SGF (`B+R`, not
  the localized Japanese, Korean or Thai text Java writes there), the dialogs' switches are saved
  only with **Confirm** (确定) (Java saved some even when cancelled), a new board during a game ends
  the game first, **AI Random Opening** weights close candidates by their share of the most searched
  candidate's visits (Java compares with that count only when its unrelated `check-random-visits`
  option is on), and **Continue from the current position** keeps the setup stones (`AB`/`AW`/`AE`) and side
  to play (`PL`) set between moves on the way to the current position (Java replayed only the moves,
  so the game could start from another position).
- <a id="engine-games"></a>Engine games (**Game** > **New game** > **New engine game**,
  `Alt+E`): two engines of the engine list, or one engine against itself, play each other in Java's
  **Genmove mode** (Genmove模式) (the engines' own `genmove` with per-side **Time** (每手用时) (sent to the
  **Custom Compute** engine as KataGo's per-move `maxTime`), the engine's own time or a raw GTP time
  command) or **Analyze mode** (分析模式) (the mover's analysis plays when its time, total or
  first-candidate visits are reached, with per-side resignation thresholds and **Random
  moves** (随机落子)). The dialog, **Engine game config** (引擎对局设置) (from the dialog's
  **More settings** (更多设置)), **Manual intervention** (人工干预) (**Play now** (立即落子),
  **Allow manual moves** (允许人工落子), **Black resigns** (黑认输), **White resigns** (白认输)), **Stop engine
  game** (终止引擎对局) / **Pause/continue engine game** (暂停/继续引擎对局) and **Modify engine game batch
  numbers** (修改多盘引擎对局数) follow Java, including **Match rules** (本局规则) (verified on KataGo with
  `kata-get-rules`; an engine that cannot confirm them asks for consent; in a short window a long
  message scrolls between the question's title and its buttons), komi, handicap (on a 19×19 board
  only; when the black engine's board is another size the game starts without handicap), **Batch
  game** (多盘对局) with **Exchange black/white** (交换黑白), **Continue from the current position**, **Load sgf
  opening** (加载开局SGF) (in order or at random), **Max moves** (最大手数) and **Allow ponder** (允许后台计算). In
  the dialog, the **Choose engine** (选择引擎) and **Genmove mode** boxes take the width of their longest
  entry (at least a column) as far as the row has room; a longer entry, such as a very long engine
  name, is cut at the box's edge. In a narrow dialog (a small window or a large **Interface font
  size** (界面字体大小)) each of those two rows puts Black's box above White's, each across the row. Both
  engines run as their own processes (other running engines are closed), also when one engine plays
  itself: a local engine then loads its weights twice, and once the game or batch is over one of the
  two is closed. Two sides with the same name are numbered in the game, its record, file names
  and batch summary: `KataGo (1)` is the engine chosen for Black and `KataGo (2)` the one chosen for
  White, also after colors are exchanged. The engine to move is the foreground engine, so its
  analysis is what the board, the lists and the graph show. While a game
  is on, the **Comments** (评论) panel shows the game's summary of the position being searched (the
  side to play's win rate and lead, with the change since that engine's previous move, as the saved
  record writes it) and below it `Move time:` with the whole seconds the move has taken so far. It
  counts while the engine thinks; in an analysis-mode game it stops while the game is paused and
  counts again from the new search after **Continue**, while a Genmove move already being chosen
  keeps counting until it lands. With **Append candidate info to comment** (记录选点信息到评论中) on,
  the panel keeps the summary of the move just played until the next engine reports. From the third
  move on, the saved record gives each move that had analysis its time in seconds to the
  millisecond (such as `Move time:4.012 seconds`), also a move made with **Play now**; a Genmove
  engine that reports no analysis while choosing leaves neither summary nor time. With **Display
  candidates** (选点显示) set to **Previous move** (前一手) in **Engine game config**, the panel shows the
  previous position's comment as recorded, without a running time. A match is
  accepted before it starts: it starts only once both engines are ready and answered their setup. A
  move counts only if it answers the game, record and position it was asked for; a late answer after
  the match is stopped, a new game or an engine exit changes nothing. **Pause** lets a Genmove move
  already being chosen land (as Java) and asks for no further move until **Continue**. A game ends
  by resignation, two passes, a full board or **Max moves** (the board area × 2 when off or 0);
  two-pass and move-limit games are saved but not scored. Games are saved as Java names them under
  `EngineGames/` (a batch under `EngineGames/<batch name>/`, default `<first>_VS_<second>_<time>`)
  among the automatically saved games, with Java's move comments, together with the batch's
  `result<time>.txt` summary (`result` in the interface language; score, wins as black/white, time,
  visits, Elo and confidence intervals) and, with **Auto save winrate graph** (自动保存胜率图), the winrate
  graph. The end message shows the record folder only after a successful SGF save. When a game
  or batch ends, a single message lists the counts of unsaved records and graphs and reports
  any failure to save the final summary. This also covers earlier games in a batch you stop
  or an engine exit interrupts. Engine and restoration warnings appear separately.
  The saved record's **Match
  rules** block and the summary name each engine with its command as Java does, with credential
  values in it (`--token …`, `password=…`) masked by the credential sanitizer. After every game both
  engines are given back, and the next game of a batch starts only once both confirmed it: the rules
  the game changed are restored and read back, and the **Max visits limit** (最大计算量) of a
  Leela Zero / Sai participant (see [Engines](engines.md#engine-list-and-engine-options)) is written
  back and its answer confirmed, without a query, also when the game or its start was stopped; a
  refusal or a missing confirmation marks the engine unrestored and stops the batch, as does an
  engine that took the game's rules after refusing the game's rules query, whose own rules are
  unknown. **Opening breadth** (开局广度) and **Opening aggressiveness** (开局激进度) are not given back
  after each game; they stay for the whole batch (below). An engine exit retires the game and ends
  the batch (the exit is logged, without the message that the engine process ended unintentionally),
  after which that engine starts again (back in the foreground seat when it held it and no engine
  has taken the seat since, synced to the position then shown); a failure to start it is only logged
  and it is not tried again. When an engine was playing itself, its other process takes the seat
  instead. While a match runs, opening records, browsing, engine switching,
  editing and the other analysis modes are refused. **Match rules** on the board: from the start of
  an engine game, the rules caption in the **Captures** (提子) panel shows the game's rules instead of
  the engine's (**Checking match rules** (正在检查本局规则) while the engines are asked; the target's name,
  such as **Chinese** (中国规则), once both engines confirmed it; else each side's rules, such as
  `Black: Chinese / White: Unconfirmed`). When both engines confirmed the target rules, a Go engine
  game also declares them as the record's rules (`RU` on save); when any side is unverified, `RU` is
  omitted while **Match rule details** (本局规则详情) keep the snapshot (see
  [record rules](records.md#record-rules)). A played game's **Match rules** belong to its board: they
  stay while that board is shown and are gone once another board is opened or created. A start that
  failed once an engine had answered (rules refused, an engine that quit, or **Stop engine game**
  before the rules were read back) is kept as the latest failed preparation instead: it is shown on
  any board without its own game's **Match rules**, an ordinary SGF opened afterwards included,
  until the next engine game starts preparing. When both engines confirmed the rules and the game's
  opening values then failed (below), that failed preparation keeps the target's name in the
  caption, and **Match rule details** shows the target, **Match rules could not be
  prepared.** (无法准备本局规则。) and each side's confirmed rules. A click on the caption text or `Shift+D`
  opens **Match rule details**: a read-only, selectable text with the target, the outcome and, per side,
  the engine and its command, its status and the rules it confirmed (or why they are unavailable
  and, after a failed operation or preparation, the last rules observed, marked as not current). The
  text is the same as the saved record's **Match rules** block and is frozen when shown; no engine
  is asked again. **Close** (关闭) or `Esc` closes it. Without **Match rules** a click on the caption
  does nothing new and `Shift+D` opens the [rules panel](analysis.md#rules-panel). When the panel is
  too small for the caption it is left out, as the engine's rules caption is; `Shift+D` still opens
  the details. A saved engine game opened again shows no **Match rules** (Java does not read them
  back either). **Match rules** choices (an addition: Java's dialog has a single Chinese entry, the
  2002 rules): the list starts with the rules panel's three Chinese rule sets, worded as there with
  their komi (**Chinese 2027** (中国规则 2027); 2027 with a draw going to whoever passed first;
  **Chinese 2002** (中国规则 2002)), followed by Java's **Ancient Chinese** (中国古棋), **Japanese /
  Korean** (日本／韩国规则), **AGA / BGA** (AGA／BGA 规则), **New Zealand** (新西兰规则),
  **Tromp-Taylor** (Tromp-Taylor 规则), **Ing (GOE)** (应氏规则) and **Custom** (自定义) entries. Picking an
  entry fills the dialog's **Komi** with the komi of its rule set (7, 7 and 7.5 for the Chinese
  ones, 6.5 for **Japanese / Korean**, 7.5 for **Ancient Chinese**, **Tromp-Taylor** and **Ing (GOE)**;
  **AGA / BGA** and **New Zealand** have none and leave it), which can still be edited; in a
  handicap game the komi is left alone, and opening the dialog or changing the handicap never
  changes it. The entry is saved when a game starts, so the two Chinese entries with the same KataGo
  rules (2027 and 2002) reopen as picked; saved rules without a readable entry show as 2002, and so
  does a saved 2027 draw-to-White entry (below). The engines get KataGo's `chinese` rules for two of
  them and the button rules (`hasButton`) for the draw-to-first-pass one. The game's rules are named
  by the rules alone, so in the caption, **Match rule details**, the consent question and the saved record
  the button rules are **2027, tie to 1st pass** (2027·平局先停胜) and the other two are **Chinese**,
  also for a game set up another way. Analysis-mode opening parameters: the dialog's **Opening
  breadth** (0–2, `analysisWideRootNoise`) and **Opening aggressiveness** (−3–3,
  `playoutDoublingAdvantage`) rows hold one value for **Engine 1** (引擎 1) and one for **Engine
  2** (引擎 2) (default 0; they follow the engine, not the colour, when colours are exchanged) and are
  hidden in **Genmove mode**, where neither parameter is touched; the old switch of this dialog that
  disabled `analysisWideRootNoise` is gone. They are plain text fields read as Java reads a number
  (`0.5`, `5e-1` and `+1` are all taken); at **Confirm** a value that cannot be read or lies outside
  its range, a negative breadth included, is refused with `Breadth must be a number from 0 to
  2.` or `PDA must be a number from -3 to 3.` and no game starts. Before each game searches, each process the batch has not used yet has
  its values read once; then the breadth is written to both engines and read back with
  `kata-get-param`, then the aggressiveness likewise (0 is written too). An engine that is not
  KataGo takes neither value, and a `KataGoPda` engine keeps its own aggressiveness, which is never
  read or written (its move comments show the aggressiveness the engine reports). Such a value of 0
  is left alone; any other refuses the start, naming the engine and the parameter, before a
  parameter command goes to either engine. When a value is not confirmed (a refusal, no answer
  within 8 s, another value read back, a command that could not be sent, **Stop engine game** or an
  engine exit before the answer) the game does not start: the message names **Engine 1** / **Engine
  2** and the reason, and the batch ends. The values stay for every game of the batch, also between
  games; only when the batch ends or is stopped does each process that was read get its values back
  (set and read back, one command at a time). **Stop engine game** pressed while a finished game is
  still giving its engines back starts no further game: the engines are given back first and then
  get their values back. A game whose start is not done within 180 s ends the batch the same way:
  each process that was read still gets its values back, or is reported and stopped, before its
  engine is released. Until that is over no other engine game can start; starting one is refused, as
  while a game runs. A process that has ended in the meantime is not written (its replacement keeps
  its own values) and is reported; one that refuses or does not answer is reported and stopped
  rather than reused. A participant whose connection closes while its values are being given back,
  before they are confirmed, is unrestored because the restore failed (**restore failed** (恢复失败), as
  for quick analysis), not because it could not be stopped. **Game parameters** (对局参数) (**Game** >
  **Game parameters**, the top toolbar's **Game parameters** beside **Pause**, function
  search): while an analysis-mode game is playing or paused, a panel shows **Black Settings** (黑方设置)
  and **White Settings** (白方设置) columns with each side's engine (**Engine 1** / **Engine 2**), its
  confirmed **Breadth** (广度) and **PDA** (激进度) (**Unconfirmed** (未确认) while unknown,
  **Not supported** (不支持) for an engine that cannot take it: not KataGo, or **PDA** on a
  `KataGoPda` engine) and a field for each. **OK** (确定) sends only the fields that were changed
  (nothing when none was); the game stops searching, waits for a komi change in progress (at most 30
  s), writes each new value to its engine and reads it back, then searches again; the panel shows
  **Applying {0}** (正在应用 {0}) under the value while it waits and closes once both engines confirmed.
  A value that is not confirmed, also one whose command could not be sent, pauses the game: the
  panel (or, when it is closed, a message) names the engine and the reason (**the change was
  interrupted** (修改被中断), an unconfirmed change, **timed out waiting for the current
  move** (等待当前一手超时), **the game ended before the engine answered** (引擎回复前对局已结束), **the engine
  reports {0} instead of {1}** (引擎回报 {0}，而不是 {1}), …), its fields and **OK** are usable again, and
  **Continue** is refused until a revision is confirmed. An answer that comes after its command
  timed out, a refusal included, changes nothing: the game stays paused for the time-out, and a
  revision confirmed later lets it go on. Fields typed for one game are gone in the next. The menu
  item is always there and says why it is disabled without such a game; the toolbar button shows
  during an analysis-mode batch (disabled between its games) and stays hidden in **Genmove mode**.
  The toolbar's own **Breadth** / **PDA** groups and **KataGoPda PDA settings** (KataGoPda
  激进度设置)'s "..." are hidden from the batch's start until it gave the values back. Differences from
  Java: results are always SGF `B+R` / `W+R`; the batch summary lists each engine's own settings
  after colours are exchanged (Java mixed the black and white sides there); a custom batch folder
  name made only of dots or separators is refused, so files stay under `EngineGames`; **Continue
  from the current position** and **Load sgf opening** keep setup stones and side to play set between moves
  (Java replayed only the moves); the **Match rule details** window masks credential values in the
  engine commands (Java showed the command as typed); **Game parameters** shows **Applying {0}**
  while it waits for the engines (Java `EngineGameParametersDialog.ParameterCell.show` hides it once
  **OK** is pressed); a start stopped, or left by an engine that quit, while the rules are being
  checked leaves no **Match rules** when neither engine had answered the rules query, and the failed
  preparation with what was answered otherwise (Java kept showing **Checking match rules** until the
  next game); an unconfirmed opening value names each engine and its reason (Java gave a general
  start failure). The old choice that disabled `analysisWideRootNoise` is no longer read for engine
  matches, so a user who used to play them with breadth now starts at **Opening breadth** 0 until it
  is set. **Game parameters** is a modal panel (Java's is not): the game goes on and the board stays
  visible behind it, and an applied revision goes on after the panel is closed. Its menu item stays
  in **Game**, disabled with the reason, where Java hides it without an analysis-mode game.
- <a id="gomoku-games"></a>Gomoku games (games against AI and engine games on a Gomoku record):
  - Engines: the engine boxes of both **New game** dialogs and the **New engine game** dialog list
    every engine, but only those of the record's engine category (Gomoku, or Caro on a **Caro**
    record) can be chosen; the others are greyed out with their category, and a note under the box
    says why. An engine whose category is not known yet counts as a Go engine. Starting with an
    engine of another category (also by **Continue** or a key) is refused with a message. An
    engine that turns out, once started, to be of another category than the record (on any
    record, Go included; it was not identified yet, or reports another category than at its last
    start) plays nothing: the game or engine game (and its batch) stops before it is asked
    anything, without a result, and a message names the engine and both categories.
  - Settings: there is no komi, handicap or match rules; **Draw bias** (和棋归属) takes the
    **Komi** row and is the same session value as the toolbar's and the **Gomoku rule** (五子棋规则)
    panel's. The engines get the record's rule and the draw bias through their Gomoku commands
    before their first move, never Go rules or komi. During a game the panel's **OK** with the rule
    unchanged sets the draw bias as the toolbar does; changing the rule waits for the game to end.
  - End of a game: five in a row (as the record's rule counts it) wins at once (`RE` `B+` / `W+`);
    a full board, or both sides passing in a row (two passes one after the other), is a draw
    (`RE` `0`), and a message says which. A single pass is recorded as a move and the game goes on;
    the engine game's move limit still applies. The first of these ends on a record's path decides
    (passes after a full board leave it a full-board draw); the board does not mark the end while
    you review or edit, and moves can still be added. A game or engine game started with
    **Continue from the current position** from a position that has already ended this way ends at
    once with that result, without asking an engine for a move. Resignation follows the existing
    win-rate thresholds only (no score condition), and resignation and timeouts write `B+R` /
    `W+R` / `B+T` / `W+T` as on a Go record. An engine game counts both kinds of draw (`_Draw` in
    the file name, written in the interface language; `Draw: n` in the batch summary, not as
    two-pass games) and its graph's second line is the scoring engine's draw rate. KataGomo engines
    pass once neither side can still make five, so an engine game heading for a draw ends as a
    draw on the first two passes in a row (one by each side; a single side passing twice is not a
    draw).
  - Forbidden points (**Renju** (有禁手), Black to play): during a game or an engine game
    the board shows no move preview over them and their tooltip says Black cannot play there;
    clicking one plays nothing. If Black's engine chooses one, nothing is played: the game (and a
    batch) stops without a result and a message names the move number, the point, the kind of
    forbidden move and the rule. Such a game is not saved automatically.
  - <a id="opening-library"></a>**Opening library** (开局库): on a Gomoku record the **New game**
    dialogs have an **Opening library** row (**No opening library** (不用开局库) or a library) and
    each game starts from an opening picked at random from it; the row is not used with **Continue
    from the current position**. The **New engine game** dialog's **Load opening** (加载开局) box
    offers **None** (不用), **Opening library: …** (开局库：…) and **SGF files** (SGF 文件, the
    existing SGF openings), with **Random** (随机) or **In order** (按顺序); in order, each opening
    is played twice with the engines swapping colours. Only libraries whose rule is the record's
    can be chosen. Libraries are managed in **Config** (综合设置) > **Play & Controls** (对局与操作) >
    **Opening library** (tagged as Gomoku only): a table of name, rule, number of openings and source,
    **Import** (导入), **Delete** (删除) and **View license** (查看许可); importing and deleting apply
    at once. Two formats can be imported: KataGomo text (UTF-8, one opening per line as the board
    size followed by the moves in GTP coordinates, `#` comments, blank lines, CRLF and a BOM
    allowed) and SGF (each game's main line is one opening, its rule from `RU`). A file that names
    no rule asks for one. Every opening must be on a square 15–20 board, start with Black on an empty
    board, alternate colours, and contain no pass, occupied or off-board point, no forbidden move
    under Renju and no five in a row; one bad opening rejects the whole file with its line or game
    number, and nothing is imported. Imported libraries are kept in `opening-libraries.json` in the
    configuration directory.
  - Built-in library: **KataGomo five-move openings** (KataGomo 五手开局), 982 Renju openings on a
    15×15 board, cannot be deleted. It is KataGomo's `cpp/configs/openings/renju5_982.txt`
    (branch `Gom2026`, commit `9e65ca4124fe9d53be233fd41a94f7619b831497`), Copyright 2019 David J
    Wu ("lightvector") and/or other authors, shipped with its MIT-style license, which **View
    license** shows.
- <a id="coach"></a>**AI Coach** (HumanSL; the menu bar's **AI Coach** button, **Game > New game >
  AI Coach**, function search): a game against KataGo's human-imitation (HumanSL) network on the
  main board. The setup dialog follows Java: **Training mode** (训练方式) (**Live feedback** (边下边提醒),
  the default, rates each of the player's moves as described below; **Post-game review** (实战后复盘)
  hides candidates, the winrate graph, **Kata Position** (Kata形势), policy and heat map and pauses
  the foreground analysis during the game, as **Live feedback** does too; **Live analysis** (边下边分析)
  keeps the foreground analysing with both sides' candidates shown; none changes the saved display
  settings; the chosen mode's one-line description is shown under it; saved settings without a mode,
  or with one that cannot be read, start in **Live feedback**, and a saved mode is kept), **Opponent
  strength** (对手棋力) (31 opponents named by their Fox / Tygem rank, **Fox 17-18K** (野狐 17-18K) to
  **Fox 10D** (野狐 10D), each followed by its KataGo level, **10 kyu** (10级) to **11 dan** (11段) with
  the **Strong** (强) half steps between dan levels; **Fox 3D** (野狐 3D), **KataGo 3 dan** (KataGo 3段)
  by default; under the row's name the chosen level's KataGo level and real-world grade, such as
  `KataGo 3 dan · Amateur 3 dan`, and **Rank table** (等级对照表), which opens the community table of all
  31 levels, strongest first: KataGo level, Fox / Tygem rank and real-world grade (Chinese amateur
  grades, equal grades merged). The current level is highlighted; ↑/↓ and Home/End move the
  highlight, Enter, Space or a click on a row picks that level and closes the table, and Escape, the
  close box or **Close** close it without changing the level), colour (random, black or white), **AI
  thinking time** (AI 思考时间) (**Natural** (自然), **Fast** (快), **Slow** (慢)), and under **More
  settings** the **Engine** (引擎), the **Rules** (规则), the **Handicap** (让子) and the **Komi**.
  **Engine** offers **Follow the running engine** (跟随运行中的引擎), the default, and each entry of
  the **Engine list** by its number and name; the row names the entry followed and the weights the
  choice runs, such as `Now [1]KataGo · Weights: kata1-b18c384nbt.bin.gz`. Following runs the
  analysis command made from the running engine's entry, else the default engine's. Remote engines
  (SSH, remote compute, or a command that starts `ssh`) are listed as unavailable, since the
  HumanSL model is a file of this computer. The choice is remembered with the last started game; an
  entry removed since then follows the running engine again. Unlike Java, AI Coach does not use the
  **Deep analysis settings** (精析设置): neither their analysis command, their remote engine nor
  their rules. **Rules** is not a choice. During a tsumego session, **Start from current
  position** (从当前局面开始) shows the rules to be restored with the original record and White's
  handicap compensation under those rules. The engine still has to confirm them before play.
  If the record follows the engine's rules, the usual rule selection below applies.
  A game on a new board shows the startup rules when they are applied at KataGo
  startup and a KataGo is in front, because that game sets the engine back to them (`Rules applied
  when starting on a new board; change them in KataGo rule settings`, see
  [new boards](records.md#new-board-rules)); otherwise, and with **Start from current
  position** outside a session, it shows the rules the running engine reported (`The
  running engine's rules; change them in KataGo rule settings`, see the [rules
  panel](analysis.md#rules-panel)); before the engine reported any, the rules applied at KataGo
  startup; without either, the 2027 Chinese rules, which the row says. The komi shown follows
  the same rules. On a new board the game waits, up to 5 seconds, for the engine to confirm the
  startup rules before the board is replaced: the open record stays as it is meanwhile, and
  cancelling the start keeps it. Without a confirmation in that time, if the engine's current rules
  already match those startup rules, the game opens the new board without prompting; otherwise the
  question about rules the engine cannot use appears once and the game is played under the rules the
  engine reported before. The AI's moves, **Live
  feedback**, the review and the final count all use them (Java asked under the analysis rules,
  read again for every request, and Tromp-Taylor without any). **Handicap** offers **No handicap**
  (不让子), **Black first** (让先) and 2 to 9 stones. With **Black first** the player takes Black and
  moves first, and no stone is placed. Stones go where GTP's fixed handicap places them (on the
  fourth line from 13×13, the third below): odd square boards from 9×9 take up to nine stones, 7×7
  and even square boards up to four, and smaller or non-square boards only **Black first**. The
  dialog disables the rest and says how many the board takes, and a remembered handicap larger than
  that is lowered to it. Earlier versions placed stones on 19×19 only, so a handicap game on another
  board started without stones (Java does the same). **Start from current position**
  continues the current record in a new variation once at least one move has been
  played, with no handicap added and the record's komi (**Handicap** is disabled and the colour
  can be chosen). During a tsumego session, this option uses the position and komi of the record
  set aside when the session began. With the option off, the new board takes that record's size
  and handicap limit. The record's komi and handicap also determine the fallback komi for an even
  game. Trial moves, the frame, the size of an imported problem and local study komi do not count.
  When the engine has not taken the record's rules and the rules
  question was not answered with going on under the engine's rules, starting from the current
  position asks that question again and waits: **Use engine's rules** (按引擎规则继续) starts the
  game under the engine's rules at that position, and **Don't go on** (不继续) does not start it.
  When the rules or engine change meanwhile and the engine asks again, the start waits for the new
  question and an answer to the earlier one is ignored; when they change without a new question,
  answering the earlier one does not start the game. A change of record or position does not start
  it either. Whenever the start ends without a game, the dialog says why. Without a running
  engine, or while it is still confirming the rules, the
  start is refused with `AI Coach did not start: the engine has not confirmed the current rules
  yet. …`. The komi is not a choice. An even game uses the rule set's komi (7 under the 2027
  rules, 6.5 under Japanese rules). When several rule sets share the rules reported by KataGo,
  the record's komi distinguishes them. Before the engine reports any rules, the startup rules
  use the chosen rule set's komi if they match it. If no rule set matches, a handicap record
  gives the next even game the foreground engine's **New-game komi**; otherwise it keeps the
  record's komi. A coach game with a handicap, **Black first** included, gives the
  player Black with komi 0.5. With handicap stones, White's compensation for them follows the coach
  rules (KataGo's `whiteHandicapBonus`), and the komi row says what it is: `White also gets 4 points
  for the handicap stones` for four stones under Chinese rules, `White gets no points for the
  handicap stones` under Japanese rules. **Black first** places no stone and gives no such points.
  From the current position of a handicap record the row adds White's compensation for the record's
  stones, also when it is none. The dialog shows the komi and the colour as fixed, with the reason. The last started
  settings are remembered (a komi saved by earlier versions is ignored, and saved settings with a
  handicap come back with Black). The AI's moves come from a separate `katago analysis` process
  with `-human-model`, made from the chosen **Engine** (a Windows TensorRT engine uses the installed
  CUDA package instead); the game starts only after that process answered a real HumanSL request,
  with Java's loading stages shown meanwhile. A remote engine is refused before anything starts (and
  before the HumanSL model is downloaded), also when following a running engine that is remote; Java
  ran the **Deep analysis settings** remote command on this computer, where its paths usually do not
  exist. A chosen entry that is not a KataGo command line (no `gtp` mode) is refused as not KataGo,
  and a chosen engine that does not become ready says that AI Coach needs KataGo 1.15 or later, with
  the engine's output behind **Details** (查看详情). When the command lacks a part, the dialog names
  the first one in Java's order and links to **KataGo auto setup** (KataGo 一键设置) (its **Weights**
  (权重管理) page for the weight, the overview otherwise), closing the dialog first: no engine to run
  (no engine set up, or **KataGo auto setup**'s engine file gone), the analysis config (an engine's
  `analysis.cfg` that cannot be created beside its config), or the weight file an installed engine's
  command names. An engine set up for play only still gets its `analysis.cfg` made from KataGo's
  example and starts. As in Java, only commands of an engine **KataGo auto setup** installed are
  checked for files; a command of your own runs as written (its paths may be the engine's own, such
  as a Windows engine's run from WSL), and a missing file then shows as a failed start. These
  messages read as Java's alone; earlier versions put **Failed to start HumanSL engine** (启动 HumanSL
  引擎失败) before **No engine selected.** (未选择引擎。). Each opponent plays with the HumanSL settings its
  rank was measured with (the community comparison of KataGo's human-style levels with Fox / Tygem
  ranks that Java follows): up to 1 kyu the AI samples the raw HumanSL policy of a pre-AlphaZero
  profile (`preaz_20k` … `preaz_7k`) from one visit, damping only moves under 1% of the policy, and
  does not search; from 1 dan it runs one KataGo search with the level's `rank_` profile, visits and
  PiKL settings and plays the move KataGo's genmove would choose from that search. The search budget
  is 10 s a move, 20 s for **Strong 10 dan** (强10段) and **11 dan** (200 and 400 visits); no setting
  changes it. **AI thinking time** only paces the replies, never the strength: the AI takes about as
  long as a player of its level would over the move, quick when nearly everyone at that level plays
  the same move, longer when the choice is open, a little quicker in the opening (**Natural** 0.4–8
  s, **Fast** 0.25–1.8 s, **Slow** 0.8–14 s, counted from the start of the AI's turn); an engine
  answer that arrives later is played at once, and ending the game while the AI waits plays nothing.
  KataGo's own search decides when the AI passes (a 1-dan-or-stronger level's search, a kyu level's
  extra 40-visit check without the human model), from the point where 40% of the board's points have
  been played, or right after the player passed; after the player's pass the AI also passes when
  that gives up at most a point, and where most players of a kyu level would pass but KataGo still
  sees a point that matters, the AI plays KataGo's move. When both players have passed, KataGo
  counts the position (200 visits, at most 20 s) and the result goes into the record's RE and on the
  bar; under button rules the first player to pass gets half a point, so an equal count goes to
  them. A count that fails or runs out of time ends the game without a result in the record.
  **Resign** on the bar ends the game at once, also while the AI thinks, with the AI winning by
  resignation (`B+R` / `W+R`); on a browsed position it first brings the board back. The AI resigns
  a hopeless game, never before 40% of the board's points have been played: a kyu level after 20
  turns in a row at a win rate of at most 0.5% and at least 40 points behind, a dan level after 10
  turns at most 1% and 20 points behind; a message says so and the player's win by resignation goes
  into the record. After the game the bar states the outcome for the player and the result (**You
  won** (你赢了) · **Black wins by resignation** (黑中盘胜), **You lost** (你输了), **Draw** (和棋), or **Game
  over** (对局结束) for a game KataGo did not count), the summary's figures (**N moves** (共 N 手); in
  **Live feedback** also **N key mistakes** (关键失误 N 处), the **Blunder** (恶手) moves, and **N
  hints** (提示 N 次), the positions where a hint was asked for; **N take-backs** (悔棋 N 次)), and **Play
  again** (再来一盘) before **Finish and review on board** (结束并复盘): **Play again** ends the session as
  **Finish and review on board** does, then opens the setup dialog again with the last game's
  settings. Browsing earlier moves does not end the game: the AI's reply is played on the game's
  position and the board goes back there; on a browsed position a click or **Pass** only brings the
  board back (saying so), and the next one plays there. **Take back** (悔棋) on the bar takes back the
  player's last move and the AI's reply, or, while the AI still thinks or its chosen reply waits for
  its think time, only the player's move; that reply is dropped and never played. It is unavailable
  when the game has no move of the player's to take back (before the first move, when the AI opened
  as Black, in a handicap game with only the stones) and while KataGo counts or after the game. A
  take-back only steps the game back: the withdrawn moves stay in the record as a variation, and the
  session counts the take-backs. Playing the same move again follows the withdrawn one, and the AI
  is asked again: the same reply follows its old move with whatever came after it, a different reply
  becomes the game's line while the older one stays beside it; a different move of the player's
  takes the game line's place the same way. This memory belongs to the game; a new game starts
  without it. In **Post-game review** the paused foreground engine is not told about a take-back; in
  **Live analysis** it follows the board as after any move. Moves cannot be deleted during the game,
  nor after it until **Finish and review on board**: `Delete`/`Backspace`, **Delete move** (删除一手),
  **Delete branch** (删除分支), the bottom bar's **Delete** and the stone menu's **Delete** leave
  the record as it is and show a 3-second message pointing to **Take back** (Java shows it for the
  keys; its menu and toolbar deletes are not blocked). If the game's moves are deleted, the session
  ends with a message; an AI answer for a game that has ended or been replaced, or whose position
  changed, is dropped without touching the record. A companion process that exits is started again
  for the next move; two failed attempts show **Retry AI** (重试 AI). The bar under the board shows
  the opponent's Fox / Tygem rank, both clocks and the turn, **Your last move** (你的上一手) with the
  player's last move (**Pass** for a pass) in every training mode, with **Hint** (提示) (**Live
  feedback** only), **Take back**, **Pass** (`P`), **Resign** and **Finish and review on board**. It
  shows from the start of the game until the session is over; a session cancelled during its
  preparation never had a game and shows none, also while it stops. Ending, cancelling or a failed
  start stops the companion and gives the foreground engine back as it was (after **Post-game
  review** and **Live feedback** analysis resumes on the finished game); a failed restore offers
  **Retry cleanup** (重试清理). Opening a record, a new board or another game during a session first
  ends the session, then proceeds. The training report and live correction strings present in Java
  are not reachable there and are not shown here. **Live feedback**: while the player thinks, the
  same companion process reviews their position (400 visits, at most 1.5 s, with the opponent's
  HumanSL profile); the foreground engine is not used and no analysis is shown. Once the player
  moved, the move is rated from the player's win chance as players of the opponent's rank would see
  it (KataGo's score lead turned into a chance with the position's score spread, 12 points when
  KataGo gives none): losing at least 5% of it is **Slow** (缓手), 10% **Questionable** (问题手) and 20%
  a **Blunder**; in a game already decided (a chance below 5% or above 95%) giving away 10 or 20
  points also makes it **Questionable** or a **Blunder**. KataGo's own choice that under 10% of the
  rank's players would play, where the move most of them play would lose a **Slow** move's worth, is
  **Brilliant** (妙手); everything else is **Good** (好棋). A move the first review hardly looked at
  (fewer than 16 visits, or a twentieth of the best move's) gets a shorter review of the position
  after it (200 visits, at most 0.8 s); a review that has not answered in 15 s is ended and the move
  is left unrated. The bar shows **Your last move** with the move and its rating (**Rating** (正在评估)
  meanwhile, **This move could not be rated.** (这手没能评估。) when there is none). The AI's reply, once
  its think time is over, waits up to 4 s for the rating; after a **Blunder** rated within that wait
  it waits for the player instead (**Your call** (等你决定), with the clocks counting the player's
  time): **Play it again** (重下这手) takes the **Blunder** back like **Take back**, **See the AI
  move** (看 AI 推荐) marks KataGo's choice on the board, and **Keep it and play on** (不重下，继续对局) plays
  the reply. A rating that comes after the wait still counts but no longer holds the reply.
  **Hint** (or `H`) on the player's turn marks the area of KataGo's choice first (one of nine,
  **Look around the top left corner** (关键在左上角这一带)), then **One more hint** (再给一步) marks the point
  (**The AI would play Q16** (AI 推荐下在 Q16)); the session counts the positions where a hint was asked
  for, keeps every rating of the moves still in the game, and drops ratings of moves that were taken
  back (**Take back** also stops reviewing them, so the next move is rated without waiting) and any
  that arrive after the session ended. On a browsed position **Hint** first brings the board back.
  In **Post-game review** `H` says that analysis stays hidden, from the start of the game until
  **Finish and review on board**, also after the game has ended; in **Live analysis**, before a game
  has started (also while a session cancelled during its preparation stops), and outside **AI
  Coach**, `H` toggles **Show raw net** (纯网络) as before. Unlike Java, there is no coach side panel
  or move card: the rating, the hint and the three choices are on the training bar, the marks are on
  the main board, and the rest of the coach's information takes the place of the **Winrate
  graph** (胜率图) panel, so no panel changes its place or size and none is hidden for it. In **Live
  feedback**, where the **Winrate graph** panel is hidden, that place under the **Captures** panel
  holds a card: **Your win chance** (你的胜率) as players of the opponent's rank would see it, with a
  bar in the stones' colours and the curve through every rated move (before and after it) up to the
  position to move in; the count of each rating; and **Recent moves** (最近几手), the latest rated moves
  newest first with their rating and the change of the win chance, as many as fit. After the game
  the list becomes **Worth a second look · click to go there** (值得复盘的几处 · 点一下跳到那一手): the three worst
  mistakes (the most severe rating first, then the largest drop) in the order played; a click on one
  ends the session and shows the position before that move; analysis is not started there (the
  foreground engine is given back as it was before the game). In **Live analysis** the **Winrate
  graph** panel shows KataGo's live win chance for the player in the same form, its curve filling
  the panel; a **Winrate graph** panel hidden in **Window > Panel** (窗口 > 面板) stays hidden. In
  **Post-game review** that place says that analysis is hidden, from the start of the game until
  **Finish and review on board**. Where the place is too small for the curve (a small window, or a
  layout without it), or after the game too small for every one of those moves, **Your last move**
  on the bar (after the game the figures) becomes a button with ⌃ that opens the same information
  over the board, with all of those mistakes, both players' captures and the komi; when not one of
  the mistakes has room on the card, the card leaves out the **Worth a second look · click to go
  there** heading and keeps its line blank. Escape, a click elsewhere or moving the focus out closes
  the popover, and Escape gives the focus back to the button. Enter and Space press the focused
  button on the card, in the popover and on the bar once, as a click does; they do not reach the
  workbench keys there (Space does not pause or resume the analysis). At the minimum window the bar
  then takes one line more in **Live analysis** and **Post-game review** and after the game.
  Strength change from earlier versions: every rank used to pick among human-style candidates and
  then check them with a deeper search, which made the opponents far stronger than their names
  (upstream measured the old 3 dan losing fewer points a move than its 9 dan model); each opponent
  now plays with the settings its rank was measured with (this product has not measured the levels'
  strength itself). The professional-style presets (modern professional style and network 9 dan) are
  gone, and the move time choice (10 s, 30 s, 1 min, unlimited) is replaced by **AI thinking time**.
  Settings saved before keep working: a numbered rank becomes the plain level of that number (kyu
  ranks weaker than 10 kyu become **Fox 17-18K**), the two retired presets become 9 dan, 1 min and
  unlimited become **Slow** and shorter times **Natural**; values that cannot be read fall back to 3
  dan and **Natural**. Unlike Java's setup sheet, the opponent is picked from a list in the dialog's
  existing rows (its slider and big rank text are not used), and **KataGo auto setup** is a link
  after the message rather than only named in it.
- Switching between games against AI, engine games and **AI Coach**: two of them never run together.
  During a game a match or **AI Coach** is refused and a new game ends the running game first;
  during a match a game or **AI Coach** is refused; a new game or match asked during **AI Coach**
  ends the session first (see above). A mode also waits until the engines of an ended one have
  confirmed they are given back. A game or a match does not start while automatic quick analysis,
  **Flash analysis** (闪电分析), **Whole-game deep analysis** (整盘精析), **Auto analyze** (自动分析) or a batch
  uses the foreground engine (the "engine already in use" message). **AI Coach** starts beside them
  as in Java: as a new game, its new record ends quick, flash, whole-game (failed as the game
  changed) and automatic analysis once its opponent is ready; from the current position, the start
  ends them first (stopped like their own stop, results kept). During a batch it asks to stop the
  batch first (**Stop batch and start** (停止并开始) stops it as stopping the batch analysis does,
  keeping finished results), because in Java a batch outlives the coach's new board. A move, an **AI
  Coach** answer or an **AI Commentary** reply that arrives after its mode or its record has ended
  is dropped and never reaches the record that follows. Back in review, analysis stays paused after
  a game and resumes after **Post-game review**.
- HumanSL model (**Engine settings** (引擎设置) > **Weights**, or **Download and start** (下载并开始) in
  the **AI Coach** dialog): the official `b18c384nbt-humanv0.bin.gz` (99,066,230 bytes) is
  downloaded from katagotraining.org on demand and accepted only with the catalog's size and
  SHA-256; a file with the official name but another digest is reported as missing and never used.
  Once the project owner approves it (not in this version), the same file in the project's website
  mirror ([Updates](updates.md#the-website-mirror)) is a second address of the model whatever
  **Download source** (下载源) says: the faster of the two is used, and a copy that does not match the
  size and SHA-256 gives way to katagotraining.org. No accelerator is put before either address.
  **Import HumanSL model** (导入 HumanSL 模型) copies another `.bin.gz` / `.txt.gz` HumanSL model
  (larger than 1 MB) into `human-sl-models/` of the engines and games folder. The model is not an analysis
  weight and is not offered as one. Its block on **Weights** has no switch (a HumanSL feature loads
  the model when it needs it): **Not downloaded** (未下载) with **Download on demand** (按需下载) and
  **Import HumanSL model**, or **Downloaded** (已下载) with **Import HumanSL model**.

## Assessment and commentary

- <a id="strength"></a>**Strength estimate** (**Analyze** (分析) > **Strength estimate**, the top
  toolbar's **Strength** (棋力评估) button, function search): estimates each side's playing strength
  from the analysis already stored on the main line. The dashboard has four tabs, in this client's
  order: **Assessment** (测评) (rank, confidence and per-side metrics), **Match** (吻合度) (overall match
  and the per-move hit map), **Performance** (发挥水准) (move quality distribution) and
  **Phases** (分阶段), with **Detailed data** (详细数据) beside them. The tabs stay in one row; in a window
  too narrow for them the row scrolls sideways, fades at the side that hides a tab, and brings the
  chosen tab (clicked, or reached with ←/→) fully into view. Under each side's rank on
  **Assessment** a **Rank scale** (段位标尺) places it on one continuous ruler from 20 kyu to AI (kyu,
  amateur dan, **Pro** (职业), **Top pro** (一线职业) and AI sections, ticks at the levels and labels that
  give way or take a second line when the width is short). **Phases** splits the game at two
  boundaries (by default after moves 60 and 150, so **Opening** (布局) 1–60, **Middle game** (中盘)
  61–150, **Endgame** (官子) from 151) and estimates each side's rank over each phase's own moves with
  the game's model: a card per phase with both ranks, their confidence, a ruler with both stones and
  who played better there (even within 0.3 of a rank, clearly from 1.0), the best and weakest phase
  of each side, and the phase worth a closer look. A phase the game did not reach, or with fewer
  than six analysed moves of a side, says so instead of a rank; with **Human style** (人类风格模型) moves
  after the 210th are left out, as that model reads only the first 210. Drag a boundary on the
  timeline (or focus it and use ←/→, Shift for ten moves) to move it; each phase keeps at least ten
  moves and the middle game ends by move 1000 at the latest, the cards follow while dragging, and
  the boundaries are saved once when it is released, or at each key press (`strength-phase-bounds`),
  and used for later games; **Reset** (恢复默认) returns to 60 / 150. Boundaries that are not two whole
  numbers in order, with at least ten moves to each of the first two phases and the middle game
  ending by move 1000, are replaced by the defaults when the settings are read or saved; such a pair
  in a Java import is reported as not usable and the current boundaries stay. **Detailed data** on
  **Phases** lists the eight figures for each phase. Ranks and rank ranges (**Professional** (职业),
  **Top pro**, AI and the kyu / dan ranges) are written in the interface language, from the newer
  Java's language bundles. A side without analysed moves shows Java's **No move samples to display
  yet.** (暂无可展示的选点样本) note instead of empty gauges. Until a game has enough analysed moves (six) the
  dialog shows what is missing instead of the figures: a game that is not (yet) analysed offers
  **Analyze the whole game** (分析整盘棋), which starts the same **Whole-game lightning
  overview** (整盘速览（闪电）) as the analysis menu, with its progress window, and shows how many of the
  main line's moves are analysed while any whole-game, flash or automatic quick analysis runs; when
  no analysis runs and some moves are analysed but too few, the page's title says so (**Only X of Y
  moves of this game are analyzed** (这盘棋只分析了 X / Y 手)) above the same **Analyze the whole game**.
  The figures appear as soon as there are enough. A game whose every move is analysed and that is
  still too short says so, without the button. Figures that rest on fewer than nine in ten of the
  moves come with a line saying how many are analysed and **Analyze the whole game** for the rest.
  Hovering a figure (the rank, **Confidence** (可信度), each metric of **Assessment** and **Match**,
  each move count and share of **Performance**, each row of **Detailed data** including **HumanSL 9d
  difficulty** (HumanSL 9d 难度) and **HumanSL 9d coverage** (HumanSL 9d 概率覆盖)) explains what it
  means, and screen readers get the same text; the rank's explanation comes before the **Rank
  scale** tiers. The model menu names the models by what they do: **Standard** (标准模型), marked
  **Recommended** (推荐), is Java's bundled XGBoost 20TUN with its residual calibrator, giving exactly
  the fixed Java build's numbers on the same analysed game; **Human style**, marked
  **Experimental** (实验), is HumanSL 40; imported models keep their own names. Each entry has a
  one-sentence description and the technical name. The menu's last item, **Import model** (导入模型),
  adds another XGBoost rank-value booster (`.json`, with a sibling `metadata.json` / calibrator if
  present, or a `.zip` bundle) under `strength-models/` in the engines and games folder and selects it; the
  chosen model lasts for the session, as in Java. **Human style** needs a one-time calculation per
  game: until the game has one, the dialog explains it, with **Start calculation** (开始计算) and its
  progress, **Prepare automatically while analyzing** (分析棋局时自动准备) with what it costs, and, while the
  HumanSL network is not on this computer, the size of its first download as listed in the resource
  catalogue; **Start calculation** asks before that download with the same size. **Start
  calculation** runs a separate policy-only `katago analysis` process on the official HumanSL
  network (download offered if missing) for the first 210 moves of a 19×19 game without setup
  stones. The dashboard shows the run in place (Java opens a modal progress dialog): the status line
  and bar follow the download, then the moves prepared, and **Cancel** (取消) takes **Start
  calculation**'s place until the run ends; **Cancel**, or closing the dashboard, stops it. Policies
  are cached per query under `strength-humansl40-policy-cache/`, so the same game is not queried
  again. **Prepare automatically while analyzing** (off by default, saved) prepares the same data
  while the foreground engine analyses, and stops when analysis is paused or a game, engine match or
  **AI Coach** needs the engine. Its HumanSL policies come from network sampling, so its ranks can
  differ slightly between runs. As in Java, the other models read only the candidates within the
  maximum number of candidates (plus the one the board keeps after it just dropped out, and the
  points tracked by point evaluation), and a move that is no candidate is scored from the two
  positions' evaluations; when only one of them has a score (for example a Leela Zero position next
  to a KataGo one), this client uses the win-rate difference instead of Java's score of 0 for the
  scoreless position. Differences from Java: Java (`StrengthDashboard`, `StrengthCompareCard`,
  `StrengthDistributionCard`, `StrengthDetailTable`) lays the dashboard out as a match report:
  **Assessment**'s metrics in one table comparing the two sides row by row, **Performance** mirrored
  about the rank names and **Detailed data** as one table with a column per side; here each side
  keeps its metrics in its own section on **Assessment**, its own six-row table on **Performance**
  and its own card in **Detailed data**. Java's tabs are **Assessment**, **Phases**, **Match**,
  **Performance**, and in a narrow window Java moves the model menu and **Detailed data** to a row
  of their own and shortens the tab names to fit. Java replaces saved boundaries with the defaults
  only when they are missing, not positive or not in order, and otherwise moves them up to the
  nearest usable pair without an upper limit, so a very large boundary overflows when the game is
  split (Java `StrengthDialogHost.parseBounds`, `StrengthPhases.normalize`). When part of a game is
  analysed but too little to estimate, Java's page still says **This game has not been analyzed
  yet** (这盘棋还没有分析) (Java `StrengthDashboard.showReport`). Java gives no hover explanation for the
  **Performance** counts and shares or for the two HumanSL rows of **Detailed data**. Java's
  human-style page and its download question both name a fixed `about 99 MB`
  (`PlayerStrengthEstimate.empty.humanStyle.download`, `HumanSL40.downloadPrompt`), where this
  client gives the catalogue's size (94.5 MB for the current file).
- **AI Commentary** (**Analyze > AI Commentary**, the **AI Commentary** button after **AI Coach** in
  the menu strip, shown as **Explain** (解说) when the strip is narrower than 900 px, function
  search): explains the analysis already stored on the record in plain language through a
  language-model service you configure. It starts no engine computation, so analyse the positions
  first. The window follows Java: **Next move** (下一手) compares the recorded next move with the first
  three KataGo candidates (plus the played move when it is a lower candidate), **Range** (区间) and
  **Whole game** (整局) pick at most five key positions of the main line, at least three moves apart,
  by score loss (then win-rate loss, then visits), and **Follow-up question** (继续追问) asks about the
  current explanation with the same evidence. **Analysis evidence** (分析依据) shows exactly what was
  sent: candidates and losses, stone groups and liberties, the replayed continuation and candidate
  lines, and up to two grounded matches from the bundled common-pattern teaching catalogue, and the
  shape of the recorded move and of each candidate's first move when the stones alone settle it (for
  example hane, cut, attachment, 3-3 invasion, corner approach, extension along the side, invasion;
  each name is sent in English with the Chinese in parentheses, such as `hane (扳)`, in every
  interface language).
  The prompt asks the answer to call a listed move by that name, to give its coordinate at most
  once, and never to use a shape name that is not listed; as in Java, no separate shape check is
  applied. Its life-and-death and tesuji problems take part in board matching only once their
  diagram is marked as a verified position (none of the bundled problems carries the mark yet);
  until then they are never matched against the board, so their diagram coordinates are not sent. A
  reply that names a coordinate outside that evidence is sent back once for correction; a second
  unsupported reply is reported as unverified and not saved. Verifier notes on an accepted reply are
  shown, never saved. With **Add commentary to the game comments** (将解说加入棋谱评论) checked (the
  default), the answer goes into the node's comment as a separate `[LizzieYzy AI Commentary BEGIN]`
  … `[LizzieYzy AI Commentary END]` block that replaces an earlier block and leaves your own comment
  untouched; save the record to keep it, and the comment panel shows it as its own **AI Commentary**
  section. The block goes to the node the request was made for (**Next move** and **Range**: the
  current node; **Whole game**: the root) even if you navigate meanwhile; if that node is deleted or
  its position is edited after its evidence was taken (also when **Follow-up question** reuses that
  evidence), the answer is shown but not stored (Java stored it into the stale node). **Stop** (停止),
  closing the window or opening another record cancels the request, closes the connection, ends the
  reply reader and discards a late reply. **Settings** (设置) > **Connection** (连接服务) offers Java's two
  connections. **API key** (API Key) works with any OpenAI-compatible service: service address
  (`/v1` is added to an address without a path), key and model; **Get models** (获取模型) lists
  `/models`; requests stream from `/chat/completions` and fall back to `/responses` only when the
  service answers 404 or 405. HTTPS is required, except that `http://` is accepted for `localhost`,
  `127.0.0.1`, the IPv6 loopback `[::1]` and a private network address written as such: IPv4
  `10.x.x.x`, `172.16.x.x`–`172.31.x.x` or `192.168.x.x` in plain dotted decimal, or an IPv6 unique
  local address (`fc00::/7`, for example `http://[fd00::1]:8080`). A name is never looked up to
  decide this, so a host name needs HTTPS even when it resolves to a private address, and other
  spellings of an address (one number, octal or hexadecimal parts, IPv4 inside IPv6) are refused.
  Plain HTTP is unencrypted: use it only on networks you trust. The service requests follow
  **Settings** > **Network proxy** (网络代理), and when a plain `http://` request goes through a proxy
  (a manual proxy, or one the system settings pick for that address), the proxy can read the request
  and its key; the address note says so. The key filled in from this session belongs to the saved
  address: changing the address empties the field, so **Get models** never sends it to another
  service, and a model list still loading when the address or key changes is dropped (Java sent the
  filled key to the new address and offered the old address's models for it). **ChatGPT
  login** (ChatGPT 登录) is OpenAI's Sign in with ChatGPT in the browser and uses your ChatGPT plan
  (**Manage usage** (管理用量) opens its usage page); several accounts can be added and switched.
  **Remember key** (记住密钥) keeps the key in the system credential store (Windows DPAPI, macOS
  Keychain, Linux Secret Service through `secret-tool`); without one the key lasts for this session
  only. Keys and sign-in tokens are never written to the settings files or logs.
  **Preferences** (讲解偏好) (level, style, terminology, pace, variations) only shape the prompt.
  Importing the Java settings migrates Java's AI commentary settings; a remembered Java API key is
  copied only when you tick it, and ChatGPT sign-ins are not migrated (sign in again). Accounts and
  costs belong to your provider; nothing is sent until you start a commentary. The settings' fields
  and lists share one width; in a narrow **AI Commentary** window (a small work area) they narrow to
  fit their rows, so none runs past the dialog.

## Life-and-death problems

- <a id="tsumego-frame"></a>**Tsumego frame** (死活题; **Analyze** > **Tsumego frame**, Shift+E,
  the top toolbar's **Tsumego** (死活) button, function search) starts a **Tsumego analysis**
  (死活分析) session on the shown position. A local shape becomes the original problem (原题面):
  click the board to play moves in turn, and the running foreground engine analyses every position
  you reach. An empty board opens **Edit problem** (改题) to place the stones first. The open record
  is set aside untouched, with its cursor, komi and engine results. A position whose stones reach
  all four edges starts the session in [**Local study**](#local-study) (局部研究) instead; a board
  too small for a frame starts no session and says why in a message.
  - Only the foreground engine analyses a problem; none is started, switched or downloaded for
    you. Playing, stepping back or changing variation moves the analysis to the new position.
    **Stop** (停止) / **Start** (开始) in the panel, Space and the bottom toolbar's **Analyze**
    button are the same switch. Moves do not resume a stopped analysis; it starts again
    when you start it, import another problem or finish **Edit problem**. The ordinary time and
    visit limits stop only the position they are reached on. When there is no analysis the
    panel says why: no engine running (with **Start engine** (启动引擎)), an engine starting or
    failed, rules the engine has not confirmed, or a search it cannot restrict. While a problem is
    open the GTP console takes only queries and settings, and the board synchronization tool gets
    no engine move and plays none automatically.
  - Without a wall, both players' first seven moves of a search stay in the calculation range.
    It starts one line beyond the box around the problem's stones and the moves played so far.
    Open ground that touches only one colour and runs out of the box is normally left out,
    except for first-line cuts. Once both sides play in the same open area bordering both colours,
    the engine can also consider straight extensions of up to three spaces from nearby stones.
    You can play elsewhere. Stepping back restores the range for that position. With a wall,
    **Search inside frame only** (仅限框内搜索) keeps the whole search to the points inside
    the wall and its ko threats; with that option off the whole walled board is searched.
  - Keeping both players to a set of points takes KataGo 1.6 or later, or Leela Zero or SAI 0.17
    or later; a custom cloud service must report KataGo 1.8 or later. With another engine, or one
    that refuses the restriction, the panel says so and nothing is analysed. Such an engine still
    works with a wall and **Search inside frame only** off.
  - The first page lists the **moves** (手顺): the problem with its first player, then every move
    of the line in use, a pass as a pass. Click a row to go there; the later moves stay listed.
    Where another move was tried at the same point the row ends with **Also tried** (另试): click
    one to switch to it and what followed. A new move midway becomes the line, and the earlier one
    joins **Also tried**. All of this works without an engine. The arrow keys, Home, End and the
    wheel on the board step along the same line. A long list scrolls by itself and keeps the shown
    move in sight.
  - Below stand whose turn it is, the result of a finished verification with its proved move to
    play, and up to three of the engine's legal moves inside the problem, in its order, each with
    its share of the visits of all the moves the engine reported and how it goes on; **Played**
    (走过) marks one you have tried. Click one to play it. While the pointer or
    the keyboard is on one, the board numbers its continuation. The rows keep their places as long
    as either is in the list: only the numbers change, and a move the engine no longer offers
    cannot be played. A click whose position changed before the release plays nothing. The
    board, the candidate list, previews and the best-move command use the same moves; passes,
    points outside the problem and ko threats are never among them. When the engine suggests no
    legal move inside, the panel says so. A proven first move takes precedence for the best-move
    command. Playing on the board is open to every legal point.
  - The **Tsumego analysis** panel is a window of its own, above the main window but not above
    other programs. It first opens to the right of the main window, or inside it at the right when
    there is no room. Drag its title bar to move it: it stays there when the main window moves, and
    opens there next time, also after a restart. If no screen shows that place any more, or after
    **Window** > **Reset window positions** (重置界面位置), it opens as the first time. Its height
    follows what it shows, up to the height of the screen; then its content scrolls and the bottom
    row stays in sight. Known limitation: in a native Wayland session on Linux the compositor decides
    where windows go. The panel opens where the compositor puts it (GNOME: over the middle of the main
    window), also when it comes back from **Minimize** (最小化) or after a restart. Where you drag it, it
    stays while it is on the screen. It cannot move up to make room for its content there: it ends at
    the screen's end and scrolls earlier, and is higher again once you drag it up.
    Hover over **Minimize** to see the restore shortcut in the title bar. Minimizing clears the
    tip and hides the panel. Shift+E or the **Tsumego** button brings it back with keyboard focus.
    It has no taskbar button of its own. Minimizing the main window hides it
    too, and restoring the main window brings it back unless you had minimized it yourself.
    Closing it is **Back to game record** (返回原谱). Moving, minimizing and restoring it keep the
    moves and the running analysis. If the window cannot be opened, the same panel appears inside
    the main window, where it can be dragged, minimized and closed as well.
    If a verification finishes while you hold down the stop button, releasing it does nothing;
    then play the proved move, or continue searching when nothing is proved.
    **Verification and wall** (验证与围墙) opens the second page: **Verification** (验证死活),
    then **Add wall** (加围墙) or **Remove wall** (去掉围墙) with the wall's komi, **Attacker**
    (进攻方) with the side **Auto detect** (自动检测) resolved to for the wall in place (for example
    `Auto (Black attacks)`), **Add Ko Threat** (添加劫材), **Wall Distance** (墙面间距) and **Search
    inside frame only**. **Back to moves**
    (返回手顺) returns to the first page. The bottom row holds **Back to game record** (返回原谱), or
    **Back to local study** (返回局部研究) while a [local study](#local-study) of this session waits, and
    two menus: **New problem** (换一题) captures the screen, opens or pastes a picture, or goes back to the
    [previous problem](#previous-problem); **Save**
    (保存) has **Keep on main board** (保留到主棋盘), **Save as SGF** (另存为 SGF) and **Export
    original problem** (仅导出原题面). Every control is reached with Tab; Space or Enter presses it,
    and Space elsewhere starts and stops the analysis. In a number field, press Enter or Tab to
    apply the edit. Enter leaves the cursor in the field, so you can edit the number again and
    press Tab to apply the new value. A **Wall Distance** still being typed counts when **Add wall**
    or another option is pressed; out of range, it is marked and nothing changes. Minimizing or
    closing the panel, or switching problems, drops a number that was not entered.
  - The problem's row switches its first player, the only one there is: the wall, the verification,
    the engine and the exported or kept problem all take it. Changing it starts the trial again.
  - **Edit problem**, on the problem's row and on the second page, shows only the editing tools:
    left click places Black, right click places White, clicking a stone of the
    same colour removes it and clicking the other colour replaces it. The panel offers **Clear
    problem** (清空题面), **Position** (位置) with five anchors, one-line moves and **Problem to
    play** (题面先手); an empty board offers **Capture screen** (截屏), **Open picture** (打开图片),
    **Paste picture** (粘贴图片) and **Back to previous problem** (回到上一题) instead. Nothing
    is analysed meanwhile. **Done** (完成) or Enter returns to the trial: with the stones and the
    side to play as they were, the trial moves, those not shown included, and the shown position are
    kept; otherwise the trial starts again without any of them and the panel says so, or, when the
    wall no longer fits the problem, why there is none. A problem without stones cannot be finished.
  - **Add wall** builds the frame around the original problem and **Remove wall** takes it away. A
    running analysis goes on with the new board, a stopped one stays stopped. The trial moves stay,
    also when a frame option changes with the wall in place: they are replayed on the new board with
    its captures and ko. When the shown position cannot be reached there, the board shows the
    nearest earlier move that can. Moves the board does not allow, in any variation, are not shown;
    both pages say how many there are, and they come back once a board allows them. Moves played with
    the wall stay after it is removed if they can still be played.
  - What goes wrong with the wall is said in the panel, beside the control it is about: stones that
    reach all four edges at this wall distance, a side whose ko threats have no room (the wall is
    built without them), or a **Wall Distance** out of range. A wall that cannot be built leaves the
    board without one, and a change that cannot be made leaves the wall, the position and the
    options as they were.
  - To verify a group, choose **Choose groups** (选棋块) and click its stones: a click selects the
    whole connected group, another click drops it. Several groups of one color can be selected.
    Clicking the other color or a stone of the wall changes nothing and says why; clicking an
    empty point plays nothing. Right click, Esc or **Done choosing** (选好了) ends it, with the
    selection kept; **Change groups** (改选) opens it again. The panel gives the color and the
    number of groups and stones, and the board marks the same stones. With several groups,
    saving any one counts as alive; only capturing all of them counts as dead.
  - The selection follows the trial. Groups that become connected count as one. A captured group
    loses its mark and has it again when you step back; an immediate snapback that takes the
    capturing stone also restores it. Where a selected stone is not played yet, the others keep
    their marks and the panel asks you to go to a move that has it. The other color can be
    selected only after every selected group is dropped, each where it is on the board. A group
    whose move the wall hides stays selected and counts again once the move is shown.
    After a move outside the problem, step back to verify. After editing the problem, choose again.
  - While the engine cannot analyse the shown board (none runs, it failed to start, its rules are
    not confirmed, or it cannot keep to the points the search needs), the verification stands on
    the first page, under the engine's line. An analysis you stopped, one that is starting or one
    that reached its limit leaves it on the second page.
  - **Start verification** (开始验证) uses the CPU and needs neither an engine nor a wall. Only moves
    inside the dashed box on the board are searched; stones and liberties outside it still count.
    Verification supports simple ko (the default), positional and situational superko, without
    suicide. A fresh setup starts a new history. Record history and trial passes count. The
    verification and the engine's analysis run side by side, and stopping one leaves the other.
  - The result stands on both pages with the side to play and what it assumes: nothing changes
    outside the dashed box, and the ko threats given to each side. It belongs to the shown
    position: a move withdraws it. When nothing is proved it says `Undecided`, why, and what to do
    next. Stopping or reaching a limit never means that a group is dead. Hard problems often stay
    undecided.
  - With groups selected, **Black ko threats** (黑方劫材) and **White ko threats** (白方劫材) take
    0–9 each. A change withdraws the result; verify again. A valid number still being typed counts
    when you press another button of the verification or go to a page without it. A wrong one is
    marked, and dropped when you go. Each threat buys one forced outside answer, lifting the
    immediate ko ban. These exchanges have no board coordinates. Neither the
    wall's stones nor threats in the real game are counted.
  - Verified seki requires a closed two-group fight with one shared liberty and one private
    liberty each. Both sides must survive every attack after punishing a fill. Other forms
    of mutual life can remain undecided.
  - Select **Review proof** (回看证明) to inspect one proving move or all legal replies at
    each step. Choose a move to follow its continuation. **Back one move** (退一手) retraces
    the preview without changing the record. For seki, inspect fills by either side and
    the survival proof after capture. Only the first placement in a preview can be tried
    on the current board, and only for the player to move. A pass or a virtual exchange
    has no trial point. The coordinate on an exchange identifies the lifted ko ban.
  - While a verification runs, the second page counts its nodes. **Search limit** (计算上限) is 1,000,000
    nodes unless you choose 10,000 or 100,000; the search then goes at most 32, 16 or 24 moves deep.
    After the limit is reached the button goes on with a higher one, or continues at the highest. A
    stopped verification waits for you to continue. Each run gets its own limit.
  - Try a move or step back on the board and verify again. The solver can reuse work
    for that position and move history. Changing the problem, the selected groups, the turn, rules
    or ko threats discards unfinished work. Leaving the session also clears it.
  - **Play proved move** (走已证手) plays the proved first move when the side to play has one. With a
    wall in place the move must also work on that board. Returning to the original record drops the
    proof; the trial moves stay with the [previous problem](#previous-problem).
  - **Auto detect** identifies the outer surrounding side (attacker) and inner surrounded
    side (defender) from the stones' open-side outer contour, bounding-box enclosure, and outward
    distribution relative to the problem's corner/edge/center anchor—rather than comparing stone
    counts—so a large surrounded dragon with more stones than the outer wall is still classified as
    the defender; only an exact geometric tie falls back to the effective side to play.
  - Wall and territory filling run through a single canonical orientation across all four sides
    (left, right, top and bottom) on both square and non-square boards without ever overwriting or
    removing original problem stones.
  - **Wall Distance** must be a whole number from `1` up to `max(width, height) - 3` for the
    board; anything else is marked in the field and the frame keeps the last valid distance.
  - **Add Ko Threat** scans all four board corners (both horizontal and vertical orientations) and
    then safe edge slots inside the opposite territory without touching the problem interior or
    outer wall safety margin, reporting a missing side only when no legal slot exists.
  - The frame komi is calculated from the exact attacker/defender outside area difference to a
    half-integer within ±150, negated when White attacks, and is sent to the engine. The frame
    options are remembered, `allowBoxOnly` included (default `false`; older settings files without
    it load with `false`).
  - **Back to game record** restores the set-aside record with its cursor, komi and engine results.
    If the rules were changed during the session, a record that declares its rules sends them to
    KataGo again. A record that declares none, or is analysed with **Use engine's rules**, keeps
    the rules chosen, as the engine does, and drops the results of both engines made under the
    earlier rules.
    **Keep on main board** makes the session's record a new unsaved record: the shown board, with
    the wall when there is one, and its trial variations without the moves not shown; undo
    brings the record set aside back with the results of both engines, unless its komi or
    rules no longer match the ones they were made under. **Export original problem** saves only
    the original problem (no frame, no variations) through the system save dialog. Previews and
    proof trees stay out of both files.
  - Leaving never asks about the problem, on **Back to game record**, on closing the panel, or when a
    record is opened or pasted, a new board or record is made, the game type is switched, or a game,
    an engine game or **AI Coach** starts. The questions about the game record itself stay, and are
    about the record set aside. While one is open, and when it is declined or the file can't be
    read, the session goes on unchanged. An **AI Coach** start that is cancelled or fails brings the
    problem back.
  - <a id="previous-problem"></a>**Back to previous problem** (回到上一题; **New problem** in the
    panel, the page of an empty problem, **Analyze** (分析) and function search) brings back the
    problem last left or replaced: its stones and side to play, every trial move, those not shown on
    the current board included, the position, the wall with its options and the selected groups. The
    analysis then goes on. A problem left halfway through **Edit problem** comes back there, also
    when its stones had been cleared, and **Done** treats its moves as above. Used in a session, it
    swaps the two problems, so you can go back and forth; a running **Local study** waits instead.
    It also works from a game record, which is set aside as usual; a problem isolated from a study
    in an earlier session then comes back without that study.
  - One problem is kept. A board that never had a problem stone and a **Local study** do not take its
    place, and the command is greyed out while there is none. The problem is kept in memory only: it
    is not in the settings, the recovered record or any file, and it is gone after you quit. Quitting
    does not ask about it, so save a problem you want to keep. The board shown when you quit is
    another matter: with automatic saving on it is saved for recovery as usual, also when it is a
    problem.
  - A game, an engine match or **AI Coach** started from a problem leaves it only when play begins.
    If you cancel, decline the match rules, or an engine fails first, the problem and the record are
    back as they were.
  - While a problem is solved the board sync tool leaves it alone, and trial moves are not sent to
    the other board. The record follows that board again after **Back to game record**; if the tool
    cleared or resized the board meanwhile, the record is replaced by a new board then.
  - Sessions are refused during a game, an engine match, **AI Coach** or **Whole-game deep
    analysis**. While the engine is choosing a move for the board sync tool or for the user (`Alt+,`),
    neither a problem nor **Local study** opens, and a running study does not switch to a problem:
    `The engine is choosing a move. Try again once it has played.` A problem being solved takes no
    engine move.
- <a id="local-study"></a>**Local study** (局部研究; **Analyze** > **Local study**, function search,
  or Shift+E and the **Tsumego** button on stones that
  reach all four edges) studies a local fight of a real game: every stone, capture and the game
  information stay, a ko just taken is still a ko, and what followed the position in the record
  becomes the start of the study's trial variations. Browsing back stops at that start, and its
  position stays as it is: deleting, moving or recolouring its stones does nothing, while the stones
  of trial moves can be edited as usual. **Back to game record** restores the record set aside, its
  engine results (rules changed meanwhile are handled as for a tsumego frame) and the calculation
  region in use; **Keep on main board** makes the study the record instead, with the record set
  aside reachable with undo and no calculation region. The calculation region settings are never
  changed.
  - A click on the board plays a trial move as usual. A drag across two or more intersections marks
    an area the engine's search is confined to (`kata-analyze` `allow` for both colours); further
    drags add areas, for example outside ko threats. Alt+drag also marks an area, and so does every
    click or drag while **Mark area** (框选／追加区域) is on. **Undo last area** (撤回上一块区域) and
    **Clear areas** (清除区域) take them back; with no area the whole board is searched, and the
    panel shows how to mark one. In **Double engine mode** (双引擎模式) both engines keep to the
    areas, and marking or clearing an area or changing the move depth empties the right board until
    the secondary engine's first result with it. A secondary engine that cannot keep to them (for
    example Leela Zero before 0.17) stops analysing: the right board shows no candidates and the
    panel says `The sub engine can't keep its search inside the marked areas, so its analysis
    stopped. Choose another sub engine, or clear the areas.` Clearing the areas starts it again.
    **Show raw net** (纯网络) is not a search: it shows the whole board's on both boards, except on
    a right board whose engine stopped this way.
  - **Move depth** (手数深度) `1`, `4`, `8`, `999` or a typed whole number from 1 to 999 sets how
    many moves the areas bind, for this study only. It starts at the calculation region's depth.
  - **Balance komi** (平衡贴目) sets komi from KataGo's score lead of the shown position, rounded to
    the nearest half point within ±149.5, so that the win rate returns to about 50%, and locks it:
    later trial moves keep it, and the panel shows it, for example `Balanced komi 26.5 (was 7.5)`.
    With no lead yet, the engine analyses until the first one arrives (`Calculating…`, with
    **Cancel** (取消)); **Show raw net** (纯网络) turns off then, since the lead comes from the
    search. **Rebalance** (重新平衡) takes the current lead again, the **Komi** (贴目)
    field sets a komi by hand (a multiple of 0.5 within ±150) and **Restore komi** (还原贴目) goes
    back to the game komi. Without a ready KataGo in the foreground, **Balance komi** is greyed and
    pressing it says why; a typed komi still works. The record keeps the game komi: **Keep on main
    board** and **Save as SGF** always write it, and leave out engine results made with another
    komi.
  - **Start to play** (起点先手) **Black** (黑先) / **White** (白先) restarts the study from its start
    with that side to play; trial variations are cleared (the panel says so) and the record is
    unchanged.
  - **Isolate as tsumego** (隔离为死活题) takes the stones inside the marked areas out as an
    original problem to play on; without stones it opens **Edit problem**. With no area, a position
    a frame fits is taken whole; one it does not fit (stones on all four edges, or a board too small
    for a wall) stays in the study, and the panel says `Mark a local area first, then isolate it as a
    tsumego.` The study waits: while it does, the bottom row has **Back to local study**
    (返回局部研究) in place of **Back to game record**, also when another problem has taken the
    isolated one's place. It returns to the study as it was (areas, move depth, locked komi, side to
    play and trial variations), and the problem becomes the [previous problem](#previous-problem)
    unless it never had a stone. The study's engine results come back too, unless the rules were
    changed meanwhile and the record declares none or is analysed with **Use engine's rules**: then
    they are dropped and the study is analysed again under the rules chosen. Closing the window goes
    straight to the game record; the study then ends.
  - Its window is the tsumego one, named **Local study**, with the study's controls alone; its
    **Save** menu has **Keep on main board** and **Save as SGF**. **Analyze** > **Local study** while
    a problem is solved returns to the study that waits. With none, it studies the record's position
    the session began on, or, in a session started on an empty board, a captured problem or the
    previous problem, that problem itself.
- **Capture Tsumego** (**Analyze** > **Capture tsumego**, the **Tsumego analysis** panel's
  **Capture screen** (截屏), Shift+T): reads a problem shown by any other program. **Analyze** >
  **Capture tsumego** shows the instructions first: the grid is found on the screen or marked by
  three clicks (pictured), then the corner squares align it and **Import problem** (导入题面) or Enter
  imports it. **Start** (开始抓取) or Shift+T there, and Shift+T on the
  workbench, start the capture straight away. It is refused before the screen is taken, with the
  same reason as **Tsumego frame**, during a game, an engine match, **AI Coach**, **Whole-game deep
  analysis** or on a Gomoku record.
  - **Hide the main window before capturing** (抓取前隐藏主窗口), in the instructions window and in
    its **Settings** (参数设置), hides the main window first, so it neither covers the problem nor
    has its own board taken for it; it comes back when the capture ends. It is on until switched
    off. The capture waits until the window has actually gone (two seconds at most,
    then it goes ahead; on Wayland, which does not tell, 0.3 seconds for the desktop's closing
    animation), and takes the screen at once when it is not hidden.
  - Each display is taken and frozen: each gets a full-screen window showing its own picture at
    its own size (a picture pixel is a physical pixel of that display, at any display scale),
    dimmed, and the one under the pointer has the focus. The problem is marked there as in **Align
    board grid** (标定棋盘) below, on whichever display shows it: found automatically when the
    display shows a regular grid, otherwise by three clicks, then adjusted by the corner squares,
    with the magnifier, **Sensitivity** (灵敏度) and right-click a step back. The bar and the step's
    guide float at the top of the screen and stay there while points are marked; to reach a point
    under them, drag the bar anywhere else, where it then stays. Unless dragged, they move to the
    other edge once the grid is set and it, or the corner being dragged, comes under them and that
    edge is clear. Clicks pass through the guide to the picture.
  - On macOS, the app checks its screen recording access each time you start a capture.
    It shows where to allow access only if macOS reports it missing, once per app launch.
  - Enter or **Import problem** on any display, Escape or **Cancel** (取消), or closing
    any of the windows ends the capture on every display, brings the main window back with the
    focus and leaves the instructions closed. After confirmation the stones become the original problem of a
    **Tsumego analysis** session, played on at once, or opened in **Edit problem** when there are
    none, exactly as for a picture file below, and a running session keeps the record it set aside
    first.
  - The client takes the pictures itself: GDI on Windows, Core Graphics on macOS (needs System
    Settings > Privacy & Security > Screen & System Audio Recording),
    `GetImage` for each display on X11. On Wayland the desktop portal's screenshot gives one
    picture of the whole desktop, shown in one full-screen window and fitted like a picture file;
    the bar has a place of its own there and cannot be dragged.
    The desktop may ask once whether the program may take screenshots (GNOME: `Allow Applications
    to Take Screenshots?`, remembered after **Allow**). GNOME asks only the program in front, so
    the first capture after the program starts takes that answer before the main window hides; a
    refusal ends the capture with its reason. Java used only the primary screen and re-captured
    the live screen while the pointer moved.
- <a id="tsumego-pictures"></a>**Open tsumego picture** (打开图片; **Analyze**, the **Tsumego
  analysis** panel, function search) reads a problem from a PNG, JPEG, WebP or BMP file picked in
  the system's file dialog; **Paste tsumego picture** (粘贴图片识图; the same places) reads the
  picture on the clipboard, and with none there a note says to copy one first and nothing else
  happens. In **Edit problem**, with focus outside a field on the board or in the separate panel,
  Ctrl+V (Cmd+V or **Edit** (编辑) > **Paste** (粘贴) on macOS) uses the picture even if the
  clipboard also holds SGF. If the picture is missing or cannot be read but text is available,
  the paste shortcut or menu command uses the text as a game record. **Paste tsumego picture**
  instead asks you to copy a picture. An empty clipboard shows the same note and leaves the
  session open. If the clipboard cannot be read or a picture fails to load and no text is available,
  the message is `Couldn't read the clipboard. Copy the picture again, then paste.` A file larger than
  32 MB, a file or clipboard picture of more than 12000 pixels a side or 25 megapixels in all, and
  a file cut short or damaged or in another format are refused with the reason and
  the limits, before the alignment opens. One picture is read at a time: a second open or paste
  while one is loading or being aligned is ignored.
  - The picture opens in **Align board grid** (标定棋盘), over the whole window. When the picture
    shows a regular grid, it starts on that grid;
    otherwise three clicks mark it: an intersection at a corner of the problem, the next one
    diagonally (to set the square size), then the opposite corner
    of the problem (the grid follows the pointer). The four corner squares of the grid are then
    dragged until its lines lie on the board's: a drag of about a square adds or drops a line, a
    shorter one evens out the spacing. A magnifier beside the pointer shows the picture enlarged
    while marking or dragging, a guide at the top says what to do next, and right-click goes back
    a step (from a found grid, to marking by hand). The stones read show as yellow (black) and
    magenta (white) dots and follow every change, with **Sensitivity** in the layer's bar; the
    value set there is kept for the next picture. **Start over** (重新标定) marks again, Escape or
    **Cancel** (取消) closes, and Enter or **Import problem** (导入题面) imports the problem.
  - The final grid includes any empty rows and columns you marked. Each visible board edge
    locates the grid along one axis. If a distance is unclear, place the grid's upper left
    intersection on the board or enter the missing distances from the left and top edges.
    Zero means the grid starts at that edge. Cancel to keep the current position.
  - The stones become the original problem of a **Tsumego analysis** session, Black to play.
    A grid that shows all four board edges keeps its own dimensions. Otherwise the current
    board is used if the grid fits, or a square board as wide as the longer side opens.
    With stones the session goes straight to playing and analysing; choose
    **Edit problem** to correct a stone or the side to play. A picture without stones opens **Edit
    problem**. Outside a session this starts
    one on the shown record, refused like **Tsumego frame** during a game, an engine match, **AI
    Coach**, **Whole-game deep analysis** or on a Gomoku record. Inside a session the picture
    replaces the original problem, which **Back to previous problem** brings back; the record set aside when the
    session started stays as it was, however many pictures follow, and **Back to game record**
    restores it.
