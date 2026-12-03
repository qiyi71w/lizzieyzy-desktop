# Games and training

Games against engines, AI 陪练, 棋力评估, AI 解说 and life-and-death problems.

## Games

- 人机对弈 (棋局 menu, `N` / `Alt+N`, the toolbar's 新对局 button): Java's 新对局(Genmove模式) and
  分析模式 dialogs choose the engine, colour, 接着当前局面下, handicap (KataGo may choose the points
  with 自由让子), komi, 限制我的用时 (保留时间, 读秒 and 次数, with Java's countdown voices), the
  engine's time (每手用时, a raw GTP time command, KataGo's 读秒/加秒/包干 or the engine's own
  time; the 自建算力 engine takes only 每手用时 or its own time, and a Genmove game or 续弈 with
  another clock is refused before anything is saved, with Java's message), KataGo visit limits,
  后台思考, 对弈模式 (analysis hidden during the game), the candidates
  shown for each side and 自动保存棋谱; 分析模式 adds 纯网络, Java's resignation thresholds, 不使用
  分析广度拓展 and the 落子条件 (time, total or first-candidate visits), remembered as the 自动落子
  settings that 修改AI用时 and 棋盘同步工具 also set. A game has started only once the engine
  answered its setup (moves are refused with Java's "wait for the engine" message until
  then). The engine's move becomes the record's next
  move only if it answers the game, record and position it was asked for; a late answer after
  悔棋, a new board, the end of the game or an engine exit changes nothing. 停一手 (`P`), 暂停 /
  继续, 悔棋 (back to the human's previous turn), 认输 (no confirmation), 结束对局 (`Space`) and
  the engine's own resignation or the human's timeout end the game as Java does: the result
  (B+R, W+R, B+T, W+T) is recorded, the played line becomes the main line, the game is saved to
  `MyGames/<time>(<black>_Vs_<white>).sgf` in this client's application data directory, and
  analysis stays paused; a finished game is counted with 棋局 > 终局点目. While a game runs or
  gives its engine back, opening records, browsing, engine switching (also a resource plan's
  立即切换; saving the plan without switching stays available), komi/rules changes and the
  other analysis modes are refused; the engine is given back only after it answered the game's
  setup and confirmed the restore of the parameters the game changed (`maxTime`, visit limits,
  `analysisWideRootNoise`). A refused or unconfirmed restore leaves the engine marked unrestored;
  when the engine refuses the position (`play`) behind which its move was asked, the game ends
  as failed and that move's answer is ignored (Java fails an engine game the same way);
  an engine that never answers the move it is thinking about can be restarted or closed to end
  the wait. Opening a 新对局 dialog ends a running game and pauses analysis (cancelling resumes
  it); an 分析模式 game turns 自动落子 on for the engine's side and off again at its end, and
  终局点目 stops the game's analysis. Enter / `Alt+Enter` and the 续弈 menu items continue from
  the current position; 修改AI用时, AI随机开局 and `Alt+,` (one engine move) are available.
  Differences from Java: results are always SGF (`B+R`, not the localized Japanese, Korean or
  Thai text Java writes there), the dialogs' switches are saved only with 确定 (Java saved some
  even when cancelled), a new board during a game ends the game first, AI随机开局 weights
  close candidates by their share of the most searched candidate's visits (Java compares with
  that count only when its unrelated `check-random-visits` option is on), and 接着当前局面下 keeps
  the setup stones (`AB`/`AW`/`AE`) and side to play (`PL`) set between moves on the way to the
  current position (Java replayed only the moves, so the game could start from another position).
- <a id="engine-games"></a>引擎对战 (棋局 > 新对局 > 引擎对局, `Alt+E`): two different
  engines of the engine list play each other in Java's Genmove模式 (the engines' own `genmove`
  with per-side 每手用时 (sent to the 自建算力 engine as KataGo's per-move `maxTime`), the
  engine's own time or a raw GTP time command) or 分析模式 (the mover's
  analysis plays when its time, total or first-candidate visits are reached, with per-side
  resignation thresholds and 随机落子). The dialog, 引擎对局设置 (from the dialog's 更多设置),
  人工干预 (立即落子, 允许人工落子, 黑认输, 白认输), 终止 / 暂停继续引擎对局 and
  修改多盘引擎对局数 follow Java, including 本局规则 (verified on KataGo with `kata-get-rules`; an
  engine that cannot confirm them asks for consent; in a short window a long message scrolls
  between the question's title and its buttons), komi, handicap (on a 19×19 board only; when
  the black engine's board is another size the game starts without handicap), 多盘对局 with
  交换黑白, 当前局面续弈, 加载开局SGF (in order or at random), 最大手数 and 后台计算. In the dialog,
  the 选择引擎 and Genmove模式 boxes take the width of their longest entry (at least a column)
  as far as the row has room; a longer entry, such as a very long engine name, is cut at the
  box's edge. In a narrow dialog (a small window or a large 界面字体大小) each of those two rows
  puts 黑方's box above 白方's, each across the row. Both engines run
  as their own processes (other running engines are closed); the engine to move is the
  foreground engine, so its analysis is what the board, the lists and the graph show. A match
  is accepted before it starts: it starts only once both engines are ready and answered their
  setup. A move counts only if it answers the game, record and position it was asked for; a
  late answer after 结束, a new game or an engine exit changes nothing. 暂停 lets a Genmove move
  already being chosen land (as Java) and asks for no further move until 继续. A game ends by
  resignation, two passes, a full board or 最大手数 (the board area × 2 when off or 0);
  two-pass and move-limit games are saved but not scored.
  Games are saved as Java names them under `EngineGames/` (a batch under
  `EngineGames/<batch name>/`, default `<first>_VS_<second>_<time>`) in this client's application
  data directory, with Java's move comments, together with the batch's `结果<time>.txt` summary
  (score, wins as black/white, time, visits, Elo and confidence intervals) and, with 自动保存胜率图,
  the winrate graph. The saved record's 本局规则 block and the summary name each engine with its
  command as Java does, with credential values in it (`--token …`, `password=…`) masked by the
  credential sanitizer. After every game both engines are given back, and the next game of a
  batch starts only once both confirmed it: the rules the game changed are restored and read
  back, and the 访问量 of a Leela Zero / Sai participant (see [Engines](engines.md#engine-list-and-engine-options)) is written back and its answer
  confirmed, without a query, also when the game or its start was stopped; a refusal or a
  missing confirmation marks the engine unrestored and stops the batch, as does an engine that
  took the game's rules after refusing the game's rules query,
  whose own rules are unknown. 开局广度 and 开局激进度 are not given back after each game; they
  stay for the whole batch (below). An engine exit retires the
  game and ends the batch (the exit is logged, without the 引擎异常关闭 window), after which that
  engine starts again (back in the foreground seat when it held it and no engine has taken the
  seat since, synced to the position then shown); a failure to start it is only logged and it is
  not tried again. While a match runs, opening records, browsing, engine switching, editing and
  the other analysis modes are refused.
  本局规则 on the board: from the start of an engine game, the rules caption in the 提子 panel
  shows the game's rules instead of the engine's (正在检查本局规则 while the engines are asked;
  the target's name, such as 中国规则, once both engines confirmed it; else each side's rules,
  such as `黑方: 中国规则 / 白方: 未确认`). A played game's 本局规则 belong to its board: they
  stay while that board is shown and are gone once another board is opened or created. A start
  that failed once an engine had answered (rules refused, an engine that quit, or 终止 before the
  rules were read back) is kept as the latest failed preparation instead: it is shown on any
  board without its own game's 本局规则, an ordinary SGF opened afterwards included, until the
  next engine game starts preparing. When both engines confirmed the rules and the game's opening
  values then failed (below), that failed preparation keeps the target's name in the caption, and
  本局规则详情 shows the target, 无法准备本局规则。 and each side's confirmed rules. A click on the
  caption text or `Shift+D` opens 本局规则详情:
  a read-only, selectable text with the target, the outcome and, per side, the engine and its
  command, its status and the rules it confirmed (or why they are unavailable and, after a
  failed operation or preparation, the last rules observed, marked as not current). The text is
  the same as the saved record's 本局规则 block and is frozen when shown; no engine is asked
  again. 关闭 or `Esc` closes it. Without 本局规则 a click on the caption does nothing new and
  `Shift+D` opens the [规则面板](analysis.md#rules-panel). When the panel is too small for the caption it is
  left out, as the engine's rules caption is; `Shift+D` still opens the details. A saved engine
  game opened again shows no 本局规则 (Java does not read them back either).
  本局规则 choices (an addition: Java's dialog has a single Chinese entry, the 2002 rules): the
  list starts with the 规则面板's three Chinese rule sets, worded as there with their komi
  (中国规则 2027; 2027 with a draw going to whoever passed first; 中国规则 2002), followed by Java's
  中国古棋, 日本／韩国规则, AGA／BGA, 新西兰, Tromp-Taylor, 应氏 and 自定义 entries. Picking an entry
  fills the dialog's 贴目 with the komi of its rule set (7, 7 and 7.5 for the Chinese ones, 6.5
  for 日本／韩国规则, 7.5 for 中国古棋, Tromp-Taylor and 应氏; AGA／BGA and 新西兰 have none and
  leave it), which can still be edited; in a handicap game the komi is left alone, and opening
  the dialog or changing the handicap never changes it. The entry is saved when a game starts,
  so the two Chinese entries with the same KataGo rules (2027 and 2002) reopen as picked; saved
  rules without a readable entry show as 2002, and so does a saved 2027 draw-to-White entry
  (below). The engines get KataGo's `chinese` rules for two of them and the button rules
  (`hasButton`) for the draw-to-first-pass one. The game's rules are named by the rules alone,
  so in the caption, 本局规则详情, the consent question and the saved record the button rules are
  2027·平局先停胜 and the other two are 中国规则, also for a game set up another way.
  分析模式 opening parameters: the dialog's 开局广度 (0–2, `analysisWideRootNoise`) and 开局激进度
  (−3–3, `playoutDoublingAdvantage`) rows hold one value for 引擎 1 and one for 引擎 2 (default 0;
  they follow the engine, not the colour, when colours are exchanged) and are hidden in
  Genmove模式, where neither parameter is touched; the old 禁用WRN switch of this dialog is gone.
  They are plain text fields read as Java reads a number (`0.5`, `5e-1` and `+1` are all taken);
  at 确定 a value that cannot be read or lies outside its range, a negative 广度 included, is
  refused with 广度须为 0 到 2 之间的数值。 or 激进度须为 -3 到 3 之间的数值。 and no game starts.
  Before each game searches, each process the batch has not used yet has its values read once;
  then 广度 is written to both engines and read back with `kata-get-param`, then 激进度 likewise
  (0 is written too). An engine that is not KataGo takes neither value, and a `KataGoPda` engine
  keeps its own 激进度, which is never read or written (its move comments show the 激进度 the
  engine reports). Such a value of 0 is left alone; any other refuses the start, naming the engine
  and the parameter, before a parameter command goes to either engine. When a
  value is not confirmed (a refusal, no answer within 8 s, another value read back, a command
  that could not be sent, 终止 or an engine exit before the answer) the game does not start:
  the message names 引擎 1 / 引擎 2 and the reason, and the batch ends. The values stay for every
  game of the batch, also between games; only when the batch ends or is stopped does each
  process that was read get its values back (set and read back, one command at a time). 终止
  pressed while a finished game is still giving its engines back starts no further game: the
  engines are given back first and then get their values back. A game whose start is not done
  within 180 s ends the batch the same way: each process that was read still gets its values
  back, or is reported and stopped, before its engine is released. Until
  that is over no other engine game can start; starting one is refused, as while a game runs. A
  process that has ended in the meantime is not written (its
  replacement keeps its own values) and is reported; one that refuses or does not answer is
  reported and stopped rather than reused. A participant whose connection closes while its
  values are being given back, before they are confirmed, is unrestored because the restore
  failed (恢复失败, as for 快析), not because it could not be stopped.
  对局参数 (棋局 > 对局参数, the top toolbar's 对局参数 beside 暂停, function search): while an
  analysis-mode game is playing or paused, a panel shows 黑方设置 and 白方设置 columns with each
  side's engine (引擎 1 / 引擎 2), its confirmed 广度 and 激进度 (未确认 while unknown, 不支持 for
  an engine that cannot take it: not KataGo, or 激进度 on a `KataGoPda` engine) and a
  field for each. 确定 sends only the fields that were changed (nothing when none was); the game
  stops searching, waits for a 贴目 change in progress (at most 30 s), writes each new value
  to its engine and reads it back, then searches again; the panel shows 正在应用 {0} under the
  value while it waits and closes once both engines confirmed. A value that is not confirmed,
  also one whose command could not be sent, pauses the game: the panel (or, when it is closed, a
  message) names the engine and the reason (修改被中断, 修改未能确认, 等待当前一手超时,
  引擎回复前对局已结束, 引擎回报 {0}，而不是 {1}, …), its fields and 确定 are usable again, and 继续 is
  refused until a revision is confirmed. An answer that comes after its command timed out, a
  refusal included, changes nothing: the game stays paused for the time-out, and a revision
  confirmed later lets it go on. Fields typed for one game are gone in the next. The
  menu item is always there and says why it is disabled without such a game; the toolbar
  button shows during an analysis-mode batch (disabled between its games) and stays hidden in
  Genmove模式. The toolbar's own 广度 / 激进度 groups and 激进参数PDA设置's "..." are hidden from
  the batch's start until it gave the values back.
  Differences from Java: results are always SGF `B+R` / `W+R`; the batch summary lists each
  engine's own settings after colours are exchanged (Java mixed the black and white sides there);
  a custom batch folder name made only of dots or separators is refused, so files stay under
  `EngineGames`; 当前局面续弈 and 加载开局SGF keep setup stones and side to play set between
  moves (Java replayed only the moves); 本局规则详情 masks credential values in the engine
  commands (Java showed the command as typed); 对局参数 shows 正在应用 {0} while it waits for the
  engines (Java `EngineGameParametersDialog.ParameterCell.show` hides it once 确定 is pressed); a
  start stopped, or left by an engine that quit,
  while the rules are being checked leaves no 本局规则 when neither engine had answered the rules
  query, and the failed preparation with what was answered otherwise (Java kept showing
  正在检查本局规则 until the next game); an unconfirmed opening value names each engine and its
  reason (Java gave a general start failure). The old 禁用WRN choice is no longer read for engine
  matches, so a user who used to play them with 广度 now starts at 开局广度 0 until it is set.
  对局参数 is a modal panel (Java's is not): the game goes on and the board stays visible behind
  it, and an applied revision goes on after the panel is closed. Its menu item stays in 棋局,
  disabled with the reason, where Java hides it without an analysis-mode game.
- <a id="coach"></a>AI 陪练 (HumanSL; the menu bar's AI 陪练 button, 棋局 > 新建对局 > AI 陪练, function search): a
  game against KataGo's human-imitation (HumanSL) network on the main board. The setup dialog
  follows Java: 训练方式 (边下边提醒, the default, rates each of the player's moves as described
  below; 实战后复盘 hides candidates, the winrate graph, Kata形势, policy and heat map and pauses
  the foreground analysis during the game, as 边下边提醒 does too; 边下边分析 keeps the foreground
  analysing with both sides' candidates shown; none changes the saved display settings; the
  chosen mode's one-line description is shown under it; saved settings without a mode, or with
  one that cannot be read, start in 边下边提醒, and a saved mode is kept),
  对手棋力 (31 opponents named by their Fox / Tygem rank, 野狐 17-18K to 野狐 10D, each followed by
  its KataGo level, 10 级 to 11 段 with the 强 half steps between dan levels; 野狐 3D, KataGo 3段 by
  default; under the row's name the chosen level's KataGo level and real-world grade, such as
  `KataGo 3段 · 约业余3段`, and 等级对照表, which opens the community table of all 31 levels,
  strongest first: KataGo level, Fox / Tygem rank and real-world grade (Chinese amateur grades,
  equal grades merged). The current level is highlighted; ↑/↓ and Home/End move the highlight,
  Enter, Space or a click on a row picks that level and closes the table, and Escape, the close
  box or 关闭 close it without changing the level), colour (random, black or white), AI 思考时间
  (自然, 快, 慢), and under 更多
  设置 handicap (0–9); 从当前局面开始 (only when the current position has moves) continues the
  current record in a new variation, otherwise a new record is started. The komi is not a choice:
  an even game takes the even-game komi of the rules the foreground KataGo plays (7 under the 2027
  rules, 6.5 under Japanese rules); when KataGo has reported no rules of a known rule set, it
  takes the komi new games start with if the current record is a handicap game (that of the rule
  set chosen in the 规则面板 while 启动时自动应用 is on, else 7.5), and the current komi otherwise.
  A coach game with handicap stones of its own gives the player Black
  with komi 0.5. The dialog shows the komi and the colour as
  fixed, with the reason. The last started settings are remembered (a komi saved by earlier
  versions is ignored, and saved settings with a handicap come back with Black). The AI's moves
  come from a separate `katago analysis` process with
  `-human-model`, started from the 精析设置 analysis command (a Windows TensorRT engine uses the
  installed CUDA package instead); the game starts only after that process answered a real
  HumanSL request, with Java's loading stages shown meanwhile. When the command lacks a part, the
  dialog names the first one in Java's order and links to KataGo 一键设置 (its 权重管理 page for
  the weight, the overview otherwise), closing the dialog first: no engine to run (no engine set
  up, or 一键设置's engine file gone), the analysis config (an engine's `analysis.cfg` that cannot
  be created beside its config, or the one an installed engine's command names), or the weight
  file an installed engine's command names. An engine set up for play only still gets its
  `analysis.cfg` made from KataGo's example and starts. As in Java, only commands of an engine
  一键设置 installed are checked for files; a command of your own runs as written (its paths may
  be the engine's own, such as a Windows engine's run from WSL), and a missing file then shows as
  a failed start. These messages read as Java's alone; earlier versions put "启动 HumanSL 引擎失败："
  before 未选择引擎. Each opponent plays with the
  HumanSL settings its rank was measured with (the community comparison of KataGo's human-style
  levels with Fox / Tygem ranks that Java follows): up to 1 kyu the AI samples the raw HumanSL
  policy of a pre-AlphaZero profile (`preaz_20k` … `preaz_7k`) from one visit, damping only moves
  under 1% of the policy, and does not search; from 1 dan it runs one KataGo search with the
  level's `rank_` profile, visits and PiKL settings and plays the move KataGo's genmove would
  choose from that search. The search budget is 10 s a move, 20 s for 强10段 and 11段 (200 and
  400 visits); no setting changes it. AI 思考时间 only paces the replies, never the strength: the
  AI takes about as long as a player of its level would over the move, quick when nearly everyone
  at that level plays the same move, longer when the choice is open, a little quicker in the
  opening (自然 0.4–8 s, 快 0.25–1.8 s, 慢 0.8–14 s, counted from the start of the AI's turn); an
  engine answer that arrives later is played at once, and ending the game while the AI waits plays
  nothing. KataGo's own search decides when the AI passes (a 1-dan-or-stronger level's search,
  a kyu level's extra 40-visit check without the human model), from the point where 40% of the
  board's points have been played, or right after the player passed; after the player's pass the
  AI also passes when that gives up at most a point, and where most players of a kyu level would
  pass but KataGo still sees a point that matters, the AI plays KataGo's move. When both players
  have passed, KataGo counts the position (200 visits, at most 20 s) and the result goes into the
  record's RE and on the bar; under button rules the first player to pass
  gets half a point, so an equal count goes to them. A count that fails or runs out of time ends
  the game without a result in the record. 认输 on the bar ends the game at once, also while the
  AI thinks, with the AI winning by resignation (`B+R` / `W+R`); on a browsed position it first
  brings the board back. The AI resigns a hopeless game, never before 40% of the board's points
  have been played: a kyu level after 20 turns in a row at a win rate of at most 0.5% and at least
  40 points behind, a dan level after 10 turns at most 1% and 20 points behind; a message says so
  and the player's win by resignation goes into the record. After the game the bar states the
  outcome for the player and the result (你赢了 · 黑中盘胜, 你输了, 和棋, or 对局结束 for a game
  KataGo did not count), the summary's figures (共 N 手; in 边下边提醒 also 关键失误 N 处, the 恶手,
  and 提示 N 次, the positions where a hint was asked for; 悔棋 N 次), and 再来一盘 before
  结束并复盘: 再来一盘 ends the session as 结束并复盘 does, then opens the setup dialog again
  with the last game's settings. Browsing earlier
  moves does not end the game: the AI's reply is played on the game's position and the board goes
  back there; on a browsed position a click or 停一手 only brings the board back (saying so), and
  the next one plays there. 悔棋 on the bar takes back the player's last move and the AI's reply,
  or, while the AI still thinks or its chosen reply waits for its think time, only the player's
  move; that reply is dropped and never played. It is unavailable when the game has no move of the
  player's to take back (before the first move, when the AI opened as Black, in a handicap game
  with only the stones) and while KataGo counts or after the game. A take-back only steps the
  game back: the withdrawn moves stay in the record as a variation, and the session counts the
  take-backs. Playing the same move again follows the withdrawn one, and the AI is asked again:
  the same reply follows its old move with whatever came after it, a different reply becomes the
  game's line while the older one stays beside it; a different move of the player's takes the
  game line's place the same way. This memory belongs to the game; a new game starts without it.
  In 实战后复盘 the paused foreground engine is not told about a take-back; in 边下边分析 it
  follows the board as after any move. Moves cannot be deleted during the game, nor after it
  until 结束并复盘: `Delete`/`Backspace`, 删除一手, 删除分支, the bottom bar's 删除 and the stone
  menu's 删除 leave the record as it is and show a 3-second message pointing to 悔棋 (Java shows
  it for the keys; its menu and toolbar deletes are not blocked). If the game's moves are deleted,
  the session ends with a message; an AI answer for a game that has ended or been replaced, or
  whose position changed, is dropped without touching the record. A companion process that exits is
  started again for the next move; two failed attempts show 重试 AI. The bar under the board
  shows the opponent's Fox / Tygem rank, both
  clocks and the turn, 你的上一手 with the player's last move (停一手 for a pass) in every
  training mode, with 提示 (边下边提醒 only), 悔棋, 停一手 (`P`), 认输 and 结束并复盘. It shows from
  the start of the game until the session is over; a session cancelled during its preparation
  never had a game and shows none, also while it stops. Ending,
  cancelling or a failed start stops
  the companion and gives the foreground engine back as it was (after 实战后复盘 and 边下边提醒
  analysis resumes on the finished game); a failed restore offers 重试清理. Opening a record, a
  new board or another game during a session first ends the session, then proceeds. The
  training report and live correction strings present in Java are not reachable there and are
  not shown here.
  边下边提醒: while the player thinks, the same companion process reviews their position (400
  visits, at most 1.5 s, with the opponent's HumanSL profile); the foreground engine is not used
  and no analysis is shown. Once the player moved, the move is rated from the player's win chance
  as players of the opponent's rank would see it (KataGo's score lead turned into a chance with
  the position's score spread, 12 points when KataGo gives none): losing at least 5% of it is a
  缓手, 10% a 问题手 and 20% a 恶手; in a game already decided (a chance below 5% or above 95%)
  giving away 10 or 20 points also makes a 问题手 or a 恶手. KataGo's own choice that under 10% of
  the rank's players would play, where the move most of them play would lose a 缓手's worth, is a
  妙手; everything else is a 好棋. A move the first review hardly looked at (fewer than 16 visits,
  or a twentieth of the best move's) gets a shorter review of the position after it (200 visits,
  at most 0.8 s); a review that has not answered
  in 15 s is ended and the move is left unrated. The bar shows 你的上一手 with the move and its
  rating (正在评估… meanwhile, 这手没能评估。 when there is none). The AI's reply, once its think
  time is over, waits up to 4 s for the rating; after a 恶手 rated within that wait it waits for
  the player instead (等你决定, with the clocks counting the player's time): 重下这手 takes the 恶手
  back like 悔棋, 看 AI 推荐 marks KataGo's choice on the board, and 不重下，继续对局 plays the
  reply. A rating that comes after the wait still counts but no longer holds the reply. 提示 (or `H`)
  on the player's turn marks the area of KataGo's choice first (one of nine, 关键在左上角这一带),
  then 再给一步 marks the point (AI 推荐下在 Q16); the session counts the positions where a hint
  was asked for, keeps every rating of the moves still in the game, and drops ratings of moves
  that were taken back (悔棋 also stops reviewing them, so the next move is rated without waiting)
  and any that arrive after the session ended. On a browsed position 提示 first brings the board
  back. In 实战后复盘 `H` says that analysis stays hidden, from the start of the game until
  结束并复盘, also after the game has ended; in 边下边分析, before a game has started (also while a
  session cancelled during its preparation stops), and outside AI 陪练, `H` toggles 纯网络 as
  before. Unlike Java, there is no
  coach side panel or move card: the rating, the hint and the three choices are on the training
  bar, the marks are on the main board, and the rest of the coach's information takes the place
  of the 胜率 panel, so no panel changes its place or size and none is hidden for it. In
  边下边提醒, where the 胜率 panel is hidden, that place under the 提子 panel holds a card: 你的胜率
  as players of the opponent's rank would see it, with a bar in the stones' colours and the curve
  through every rated move (before and after it) up to the position to move in; the count of each
  rating; and 最近几手, the latest rated moves newest first with their rating and the change of
  the win chance, as many as fit. After the game the list becomes 值得复盘的几处: the three worst
  mistakes (the most severe rating first, then the largest drop) in the order played; a click on
  one ends the session and shows the position before that move; analysis is not started there
  (the foreground engine is given back as it was before the game). In
  边下边分析 the 胜率 panel shows KataGo's live win chance for the player in the same form, its
  curve filling the panel; a 胜率 panel hidden in 界面 > 面板 stays hidden. In 实战后复盘 that place
  says that analysis is hidden, from the start of the game until 结束并复盘. Where the place is
  too small for the curve (a small window, or a layout without it), or after the game too small
  for every one of the 值得复盘的几处, 你的上一手 on the bar (after the game the figures) becomes a
  button with ⌃ that opens the same information over the board, with all of those mistakes, both
  players' captures and the komi; when not one of the mistakes has room on the card, the card
  leaves out the 值得复盘的几处 heading and keeps its line blank. Escape, a click elsewhere or moving
  the focus out closes the popover, and Escape gives the focus back to the button. Enter and Space
  press the focused button on the card, in the popover and on the bar once, as a click does; they
  do not reach the workbench keys there (Space does not pause or resume the analysis). At the
  minimum window the bar then takes one line more in
  边下边分析 and 实战后复盘 and after the game.
  Strength change from earlier versions: every rank used to pick among human-style candidates
  and then check them with a deeper search, which made the opponents far stronger than their
  names (upstream measured the old 3 dan losing fewer points a move than its 9 dan model); each
  opponent now plays with the settings its rank was measured with (this product has not measured
  the levels' strength itself). The 职业棋风 presets (现代职业棋风 and 网络 9 段) are gone, and
  用时 (10 s, 30 s, 1 min, unlimited) is replaced by AI 思考时间. Settings
  saved before keep working: a numbered rank becomes the plain level of that number (kyu ranks
  weaker than 10 kyu become 野狐 17-18K), the two retired presets become 9 段, 1 min and unlimited
  become 慢 and shorter times 自然; values that cannot be read fall back to 3 段 and 自然. Unlike
  Java's setup sheet, the opponent is picked from a list in the dialog's existing rows (its
  slider and big rank text are not used), and 一键设置 is a link after the message rather than
  only named in it.
- Switching between 人机对弈, 引擎对战 and AI 陪练: two of them never run together. During a game
  a match or AI 陪练 is refused and a new game ends the running game first; during a match a
  game or AI 陪练 is refused; a new game or match asked during AI 陪练 ends the session first
  (see above). A mode also waits until the engines of an ended one have confirmed they are
  given back. A game or a match does not start while 自动快析, 闪电分析, 整盘精析, 自动分析 or a
  batch uses the foreground engine (the "engine already in use" message). AI 陪练 starts beside
  them as in Java: as a new game, its new record ends quick, flash, whole-game (failed as the
  game changed) and automatic analysis once its opponent is ready; from the current position, the
  start ends them first (stopped like their own stop, results kept). During a batch it asks to
  stop the batch first (停止并开始 stops it as 停止批量分析 does, keeping finished results), because
  in Java a batch outlives the coach's new board. A move, an AI 陪练 answer or an AI 解说 reply that
  arrives after its mode or its record has ended is dropped and never reaches the record that
  follows. Back in review, analysis stays paused after a game and resumes after 实战后复盘.
- HumanSL model (引擎设置 > 权重管理, or 下载并开始 in the AI 陪练 dialog): the official
  `b18c384nbt-humanv0.bin.gz` (99,066,230 bytes) is downloaded from katagotraining.org on demand
  and accepted only with the catalog's size and SHA-256; a file with the official name but another
  digest is reported as missing and never used. 导入 copies another `.bin.gz` / `.txt.gz` HumanSL
  model (larger than 1 MB) into `human-sl-models/` of the resource directory. The model is not an
  analysis weight and is not offered as one. Its block on 权重管理 has no switch (a HumanSL feature
  loads the model when it needs it): 未下载 with 按需下载 and 导入 HumanSL 模型, or 已下载 with 导入.

## Assessment and commentary

- <a id="strength"></a>棋力评估 (分析 > 棋力评估, the top toolbar's 棋力评估 button, function search): estimates each
  side's playing strength from the analysis already stored on the main line. The dashboard has
  four tabs, in this client's order: 测评 (rank, confidence and per-side metrics), 吻合度 (overall
  match and the per-move hit map), 发挥水准 (move quality distribution) and 分阶段, with 详细数据
  beside them. The tabs stay in one row; in a window too narrow for them the row scrolls
  sideways, fades at the side that hides a tab, and brings the chosen tab (clicked, or reached
  with ←/→) fully into view. Under each side's rank on 测评 a
  段位标尺 places it on one continuous ruler from 20 级 to AI (级, 业余段, 职业, 一线职业 and AI
  sections, ticks at the levels and labels that give way or take a second line when the width is
  short). 分阶段 splits the game at two boundaries (by default after moves 60 and 150, so 布局
  1–60, 中盘 61–150, 官子 from 151) and estimates each side's rank over each phase's own moves
  with the game's model: a card per phase with both ranks, their confidence, a ruler with both
  stones and who played better there (even within 0.3 of a rank, clearly from 1.0), the best and
  weakest phase of each side, and the phase worth a closer look. A phase the game did not reach,
  or with fewer than six analysed moves of a side, says so instead of a rank; with 人类风格模型
  moves after the 210th are left out, as that model reads only the first 210. Drag a boundary on
  the timeline (or focus it and use ←/→, Shift for ten moves) to move it; each phase keeps at
  least ten moves and the middle game ends by move 1000 at the latest, the cards follow while
  dragging, and the boundaries are saved once when it is
  released, or at each key press (`strength-phase-bounds`), and used for later games; 恢复默认
  returns to 60 / 150.
  Boundaries that are not two whole numbers in order, with at least ten moves to each of the
  first two phases and the middle game ending by move 1000, are replaced by the defaults when the
  settings are read or saved; such a pair in a Java import is reported as not usable and the
  current boundaries stay. 详细数据 on 分阶段 lists the
  eight figures for each phase. Ranks and rank ranges (职业, 一线职业,
  AI and the 级 / 段 ranges) are written in the interface language, from the newer Java's language
  bundles. A side without analysed moves shows
  Java's 暂无可展示的选点样本 note instead of empty gauges. Until a game has enough analysed moves
  (six) the dialog shows what is missing instead of the figures: a game that is not (yet)
  analysed offers 分析整盘棋, which starts the same 整盘速览 as the analysis menu, with its progress
  window, and shows how many of the main line's moves are analysed while any whole-game, flash
  or automatic quick analysis runs; when no analysis runs and some moves are analysed but too few,
  the page's title says so (这盘棋只分析了 X / Y 手) above the same 分析整盘棋. The figures appear as
  soon as there are enough. A game whose
  every move is analysed and that is still too short says so, without the button. Figures that
  rest on fewer than nine in ten of the moves come with a line saying how many are analysed and
  分析整盘棋 for the rest. Hovering a figure (the rank, 可信度, each metric of 测评 and 吻合度,
  each move count and share of 发挥水准, each row of 详细数据 including HumanSL 9d 难度 and
  HumanSL 9d 概率覆盖) explains what it means, and screen readers get the same text; the rank's
  explanation comes before the 段位标尺 tiers. The model menu names the models by what they do:
  标准模型 (推荐) is Java's bundled XGBoost 20TUN with its residual calibrator, giving exactly the
  fixed Java build's numbers on the same analysed game; 人类风格模型 (实验) is HumanSL 40; imported
  models keep their own names. Each entry has a one-sentence description and the technical name.
  The menu's last item, 导入模型…, adds another XGBoost rank-value booster (`.json`, with a
  sibling `metadata.json` / calibrator if present, or a `.zip` bundle) under `strength-models/`
  in the data directory and selects it; the chosen model lasts for the session, as in Java.
  人类风格模型 needs a one-time calculation per game: until the game has one, the dialog explains
  it, with 开始计算 and its progress, 分析棋局时自动准备 with what it costs, and, while the
  HumanSL network is not on this computer, the size of its first download as listed in the
  resource catalogue; 开始计算 asks before that download with the same size. 开始计算 runs a separate policy-only
  `katago analysis` process on the official HumanSL network (download offered if missing) for
  the first 210 moves of a 19×19 game without setup stones. The dashboard shows the run in place
  (Java opens a modal progress dialog): the status line and bar follow the download, then the
  moves prepared, and 取消 takes 开始计算's place until the run ends; 取消, or closing the
  dashboard, stops it. Policies are cached per query under `strength-humansl40-policy-cache/`, so the same
  game is not queried again. 分析棋局时自动准备 (off by default, saved) prepares the same data while
  the foreground engine analyses, and stops when analysis is paused or a game, engine match or
  AI 陪练 needs the engine. Its HumanSL policies come from network sampling, so its ranks can
  differ slightly between runs. As in Java, the other models read only the candidates within
  最大候选点数 (plus the one the board keeps after it just dropped out, and the points
  选点重点研究 tracks), and a move that is no candidate is scored from the two positions' evaluations; when
  only one of them has a score (for example a Leela Zero position next to a KataGo one), this
  client uses the win-rate difference instead of Java's score of 0 for the scoreless position.
  Differences from Java: Java (`StrengthDashboard`, `StrengthCompareCard`,
  `StrengthDistributionCard`, `StrengthDetailTable`) lays the dashboard out as a match report:
  测评's metrics in one table comparing the two sides row by row, 发挥水准 mirrored about the rank
  names and 详细数据 as one table with a column per side; here each side keeps its metrics in its
  own section on 测评, its own six-row table on 发挥水准 and its own card in 详细数据. Java's tabs
  are 测评, 分阶段, 吻合度, 发挥水准, and in a narrow window Java moves the model menu and 详细数据 to
  a row of their own and shortens the tab names to fit. Java replaces saved boundaries with the
  defaults only when they
  are missing, not positive or not in order, and otherwise moves them up to the nearest usable
  pair without an upper limit, so a very large boundary overflows when the game is split (Java
  `StrengthDialogHost.parseBounds`, `StrengthPhases.normalize`). When part of a game is analysed
  but too little to estimate, Java's page still says 这盘棋还没有分析 (Java
  `StrengthDashboard.showReport`). Java gives no hover explanation for the 发挥水准 counts and
  shares or for the two HumanSL rows of 详细数据. Java's human-style page and its download question
  both name a fixed "约 99 MB" (`PlayerStrengthEstimate.empty.humanStyle.download`,
  `HumanSL40.downloadPrompt`), where this client gives the catalogue's size (94.5 MB for the
  current file).
- AI 解说 (分析 > AI 解说, the AI 解说 button after AI 陪练 in the menu strip, shown as 解说 when the
  strip is narrower than 900 px, function search): explains the analysis already stored on the
  record in plain language through a language-model service you configure. It starts no engine
  computation, so analyse the positions first. The window follows Java: 下一手 compares the
  recorded next move with the first three KataGo candidates (plus the played move when it is a
  lower candidate), 区间 and 整局 pick at most five key positions of the main line, at least three
  moves apart, by score loss (then win-rate loss, then visits), and 继续追问 asks about the current
  explanation with the same evidence. 分析依据 shows exactly what was sent: candidates and losses,
  stone groups and liberties, the replayed continuation and candidate lines, and up to two grounded
  matches from the bundled common-pattern teaching catalogue, and the shape of the recorded move and
  of each candidate's first move when the stones alone settle it (for example hane, cut, attachment,
  3-3 invasion, corner approach, 拆二, 打入; in Chinese 扳、断、靠、点三三、挂角、拆二、打入). The prompt
  asks the answer to call a listed move by that name, to give its coordinate at most once, and never
  to use a shape name that is not listed; as in Java, no separate shape check is applied. Its
  life-and-death and tesuji problems
  take part in board matching only once their diagram is marked as a verified position (none of the
  bundled problems carries the mark yet); until then they are never matched against the board, so their
  diagram coordinates are not sent. A reply that names a coordinate
  outside that evidence is sent back once for correction; a second unsupported reply is reported
  as unverified and not saved. Verifier notes on an accepted reply are shown, never saved. With
  将解说加入棋谱评论 checked (the default), the answer goes into the node's comment as a separate
  `[LizzieYzy AI Commentary BEGIN]` … `[LizzieYzy AI Commentary END]` block that replaces an earlier
  block and leaves your own comment untouched; save the record to keep it, and the comment panel
  shows it as its own AI 解说 section. The block goes to the node the request was made for (下一手
  and 区间: the current node; 整局: the root) even if you navigate meanwhile; if that node is deleted
  or its position is edited after its evidence was taken (also when 继续追问 reuses that evidence),
  the answer is shown but not stored (Java stored it into the stale node). 停止, closing the window
  or opening another record cancels the request, closes the connection, ends the reply reader and
  discards a late reply.
  设置 > 连接服务 offers Java's two connections. **API Key** works with any OpenAI-compatible
  service: service address (`/v1` is added to an address without a path), key and model; 获取模型
  lists `/models`; requests stream from `/chat/completions` and fall back to `/responses` only when
  the service answers 404 or 405. HTTPS is required, except that `http://` is accepted for
  `localhost`, `127.0.0.1`, the IPv6 loopback `[::1]` and a private network address written as
  such: IPv4 `10.x.x.x`, `172.16.x.x`–`172.31.x.x` or `192.168.x.x` in plain dotted decimal, or an
  IPv6 unique local address (`fc00::/7`, for example `http://[fd00::1]:8080`). A name is never
  looked up to decide this, so a host name needs HTTPS even when it resolves to a private address,
  and other spellings of an address (one number, octal or hexadecimal parts, IPv4 inside IPv6) are
  refused. Plain HTTP is unencrypted: use it only on networks you trust. The service requests follow
  Settings > 网络代理, and when a plain `http://` request goes through a proxy (a manual proxy, or
  one the system settings pick for that address), the proxy can read the request and its key; the
  address note says so. The
  key filled in from this session belongs to the saved address: changing the address empties the
  field, so 获取模型 never sends it to another service, and a model list still loading when the
  address or key changes is dropped (Java sent the filled key to the new address and offered the
  old address's models for it).
  **ChatGPT 登录** is OpenAI's Sign in with ChatGPT in the browser and uses your ChatGPT plan
  (管理用量 opens its usage page); several accounts can be added and switched. 记住密钥 keeps the key
  in the system credential store (Windows DPAPI, macOS Keychain, Linux Secret Service through
  `secret-tool`); without one the key lasts for this session only. Keys and sign-in tokens are
  never written to the settings files or logs. 讲解偏好 (level, style, terminology, pace, variations)
  only shape the prompt. 导入 Java 配置 migrates Java's AI commentary settings; a remembered Java API
  key is copied only when you tick it, and ChatGPT sign-ins are not migrated (sign in again).
  Accounts and costs belong to your provider; nothing is sent until you start a commentary. The
  settings' fields and lists share one width; in a narrow AI 解说 window (a small work area) they
  narrow to fit their rows, so none runs past the dialog.

## Life-and-death problems

- 死活题 (分析 > 死活题, Shift+E, the top toolbar's 死活 button, function search): frames the
  current position for engine reading like Java's tsumego frame. The attacker (自动检测 picks the
  colour with more stones, Black on a tie, as Java's detection effectively does) walls in the
  stones' bounding box at the chosen 墙面间距 and fills the side of the board nearest the problem;
  the defender fills the rest. 添加劫材 adds Java's small corner shapes for either side and names
  a side whose shape has no room. 确定 replaces the open record with a new game holding only that
  position: moves, variations, names and the root comment go, the side to play is kept or set by
  先手方, and the komi becomes the frame's (7.5 for the attacker, or twice the attacker's area beyond
  half the board, negated for White; kept within ±150) and is sent to the engine like a typed
  komi. A position with stones out to all four edges is left as it is. The dialog's choices are
  remembered. Framing is refused during a game, an engine match, AI 陪练 or 整盘精析. The frame
  matches the fixed Java build's output exactly on randomized positions (7–19 lines, every option).
  Java's habit of going back before an earlier frame never applied after a real frame and is not
  kept.
- 抓取死活题 (分析 > 抓取死活题, the 死活题 dialog's 屏幕抓取, Shift+T): reads a problem shown by any
  other program. 开始抓取 minimizes the main window, takes one picture of the primary screen and
  shows it full screen (dimmed): click the corner intersection (0,0), then the opposite corner of
  the first square, then move until the blue grid covers the problem and click. Stones are read
  with Java's helper rules (near-gray pixels of a square-sized box: enough dark pixels make black;
  enough light ones make white when the box shows a stone's edge or shading, not a flat white
  background) and the 参数设置 thresholds. The problem lands in the board corner it came from on a
  new board (square of the captured width when the board is smaller), Black to play, and 死活题
  opens. Escape or a zero first square cancels and the instructions return. Java ran a separate
  Java helper and re-captured the live screen while the pointer moved; here the picture is taken
  once by the client itself: GDI on Windows, Core Graphics on macOS (needs System Settings >
  Privacy & Security > Screen & System Audio Recording; a one-time hint says so), `GetImage` on X11 and the desktop portal's screenshot on
  Wayland (the desktop may ask for permission). Only the primary screen is used, as in Java.
