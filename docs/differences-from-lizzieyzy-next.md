# Differences from LizzieYzy Next (Java)

Besides the reference commit, this client follows the changes of the newer LizzieYzy Next (Java) release
next-2026-11-19.1 (`6a5c8d1524f8bdfd9163162a38dcf64c23402a1b`), except for the items below.
Smaller differences, most of them Java defects fixed here, are noted where each feature is
described in the feature pages linked from the [README](../README.md).

Changes of the newer release that are not followed:

- The bottom bar's **Sync** (同步) button is still shown by default; the newer release hides it
  (Java `Config.liveButton` defaults to `false` there). See [the bottom bar](interface.md#bottom-bar).
- An **Evaluate this point** (评估此点) item that cannot be used still shows only the reason, also
  for the new analysis-paused case; the newer release keeps the item's name and adds the reason in
  brackets (Java `RightClickMenu.trackingUnavailableKey`). See
  [Evaluate this point](analysis.md#track-point).
- Remote engine host keys stay in `ssh-known-hosts.json`, and a changed key is trusted with
  **Trust new key and retry** (信任新密钥并重试) in the failure dialog; the newer release keeps an
  OpenSSH-format `ssh/known_hosts` file that is edited by hand (Java `SshKnownHosts`). See
  [remote engines](engines.md#remote-engines).
- The macOS Metal packages are built from KataGo's official source without the newer release's
  fixed-batch patch (`metal-fixed-batch.patch`), and the rules that come with the patch are not
  taken either: its later change to pad only when `nnMaxBatchSize` is not set, and **AI Coach**
  (AI 陪练) starting the Apple Silicon engine with `nnMaxBatchSize=4` and `metalPadBatch=true`
  (Java `HumanSlLaunchProfile.apply`). See
  [Engine resource sources](engines.md#engine-resource-sources).
- The engine resource catalog keeps this project's packages and folders; it does not follow the
  newer release's catalog changes, which concern that project's own macOS builds. See
  [Engine resource sources](engines.md#engine-resource-sources).
- A click on the rules caption does not open a menu of rule sets (Java `RulesQuickMenu`); the
  rule sets are in the reworked rules panel. See [rules panel](analysis.md#rules-panel).
- When the engine cannot take a record's rules, the question names both rules as the rules
  caption does and says why in a sentence; Java showed KataGo's rule fields and the failure's
  internal name. See [Rules](analysis.md).
- A chosen rule set does not override every engine's komi for new games (Java
  `RulePreset.newGameKomi`): each engine entry's **New-game komi** (新局贴目) on the **Engine list**
  (引擎列表) page either follows the chosen rules or keeps a fixed komi, and the **New game** (新对局)
  dialogs start from the chosen engine's new-game komi instead of the komi typed last. See
  [Engines](engines.md#engine-list-and-engine-options) and
  [ADR 0005](adr/0005-new-game-komi-per-engine-entry.md).

Layout and visual changes of the newer release that are not taken. New information and functions
they carry are placed in the existing interface instead:

- **AI Coach** has no coach side panel (Java `CoachPanel`) and no one-page setup sheet (Java
  `CoachSetupForm`): the coach's information is on the training bar and in the **Winrate graph**
  (胜率图) panel's place, and the setup keeps the dialog's rows. See
  [AI Coach](play-and-training.md#coach).
- **Strength estimate** (棋力评估) keeps its dashboard instead of the black-left, white-right
  match report (Java `StrengthDashboard`). See [Strength estimate](play-and-training.md#strength).
- The top toolbar keeps this client's icons instead of the newer release's vector glyphs (Java
  `ToolbarGlyph`), and the menus and the board's context menu keep their drawing instead of the
  restyled Swing menus (Java `TopMenuItemUI`, `BoardMenuStyle`).
- The win-rate graph's legend stays in a corner of the plot instead of a band above it (Java
  `WinrateGraphFrame.drawLegend`). See [analysis information](analysis.md#analysis-information).
- A row of the **Problem moves** (问题手) list keeps the move and its details on two lines; the
  newer release puts them on one line with larger type when they fit (Java `BlunderListPanel`).
  Moving the **Black** (黑棋) / **White** (白棋) switch to the list's toolbar is taken. See
  [Problem moves](analysis.md#problem-list).
- The previous move's change under the win-rate bar keeps the panel's text size; the newer release
  draws it up to 1.5 times larger (Java `MoveStatusLine`). See
  [main window wording](interface.md#main-window-wording).
- The bottom bar keeps its order, with the move number field and **Go to** (跳转) between the back
  and forward buttons; the newer release puts back one and forward one together and the move field
  after the step buttons (Java `BottomToolbarNavigation.visibleComponents`). See
  [the bottom bar](interface.md#bottom-bar).

Additions that are not part of the newer release's changes:

- Engine games show the game's own rules in the rules caption and in **Match rule details**
  (本局规则详情). Java has had them since the reference commit (Java `MatchRulesDetailsDialog`) and
  the newer release left them as they were; this client adds them. See
  [Engine games](play-and-training.md#engine-games).
- An engine game's **Match rules** (本局规则) choices start with the rules panel's three Chinese
  rule sets (2027, its draw-to-first-pass variant, and 2002); Java's list has a single Chinese
  entry (Java `MatchRuleOption.CHINESE`). See [Engine games](play-and-training.md#engine-games).
- One engine of the engine list can play an engine game against itself, as two processes; Java
  refuses it (Java `EngineManager.engineGameSameEngine`). Two sides with the same name are told
  apart as `(1)` and `(2)`. See [Engine games](play-and-training.md#engine-games).
- **AI Coach** no longer uses the **Deep analysis settings** (精析设置): it runs the running
  engine's entry, or another entry of the **Engine list** chosen under **More settings > Engine**
  (更多设置 > 引擎), and plays under the running engine's rules, fixed when the game starts; Java
  runs the **Deep analysis settings** command and asks under their rules. See
  [AI Coach](play-and-training.md#coach).
- A new Go board sets KataGo back to the startup rules when **Apply these rules as the KataGo
  startup default** (KataGo启动时自动应用此规则（启动默认配置）) is on: a cleared board, a new
  record, a new game and the other new boards send the rules and read them back as an engine
  start does. Java sends them only when an engine starts (Java `Leelaz.finishKataRulesAfterStartup`),
  so a new board there keeps the rules of the record opened before it, which may not be the
  rules the new game's komi was chosen for. See [new boards](records.md#new-board-rules).
- A Go record is saved with the rules it has now. Java writes back only the `RU` the file was
  read with (Java `SGFParser.saveToStream` has no `RU` of its own): rules changed in the rules
  dialog are not saved, and a new game, a continued game replayed to a new board, an engine game or
  an **AI Coach** game is saved without `RU`. Here the rules applied in the rules panel, a new
  board's starting rules, a coach game's rules, the original record's rules carried into a
  continued Genmove game, and a Go engine game's match rules when both engines confirmed them (if
  any side is unverified, `RU` is omitted while **Match rule details** are kept) are written; an
  `RU` that still names the same rules keeps its text, and rules without a name are written as
  KataGo's rules JSON. See [record rules](records.md#record-rules) and
  [ADR 0008](adr/0008-record-rules-written-to-sgf-ru.md).
- **Kata Position** (Kata形势) starts as the user last chose it, also with the bottom-bar button
  or `.`. Java remembers only turning it off in the menu unless **Remember display status**
  (记忆评估显示状态) is on, and never what the button or `.` did (Java
  `LizzieFrame.toggleShowKataEstimate`); this client has no such switch, and an import takes
  Java's saved state without it. See [Kata Position](analysis.md#analysis-information).
- A lost Zhizi session is reconnected at most three times in a row, 1, 2 and 4 seconds after
  each loss, and a session lost again after that is reported as a start that failed, with the
  engine seat left empty. Java rebuilds the session at once every time it is lost, without a
  limit or a wait (Java `EngineManager.restartUnresponsiveRemoteEngine`), so a service that
  accepts a session and drops it keeps being asked for new socket tokens. **Disconnect Zhizi
  engines** (断开智子引擎) ends a reconnection at any moment; Java counts a reconnecting engine as
  busy and refuses the disconnect (Java `Leelaz.zhiziConnectionBusy`), which left no way to stop
  it. The other refusals of a busy engine are the same. See
  [remote and cloud engines](engines.md#remote-and-cloud-engines).
- The iKataGo account form of **Generate** (自动生成) (**Choose platform** (选择平台)) writes
  `--password "{saved-password}"` into the engine command and keeps the password in the system
  credential store; Java writes the password into the command in plain text, so it is
  saved with the settings (Java `GetEngineLine`). Passwords already in a command are moved into
  the credential store at start, when the settings are saved and when Java settings are imported,
  where the store takes them; otherwise they stay in the settings as written. An
  earlier version of this client given such a command sends `{saved-password}` itself to iKataGo
  and the login fails until the command is generated again there. See
  [iKataGo](engines.md#ikatago) and
  [ADR 0012](adr/0012-ikatago-password-placeholder-and-credential-store.md).
- The window that reports a failed engine resource task is titled after the operation, for
  example `Could not import custom weight` or `Could not download`; Java titles every such
  failure `Auto setup failed` (Java `KataGoAutoSetupDialog`), which the first-use guide and the
  setup's own preview and confirmation keep. A failure with a reason of its own shows that
  reason alone, the technical detail going to the log. See
  [engine resources](engines.md#engine-resources-and-performance).
- **Starting position setup** (起始局面设置) can be entered while the foreground engine (and the
  secondary engine in **Double engine mode** (双引擎模式)) is running: analysis pauses without
  closing the running engines or reloading weights, setup edits invalidate stale in-flight
  analysis output, and leaving setup mode syncs the edited position and restores the prior pause
  state. LizzieYzy Next (Java) refuses entering setup mode while a foreground engine runs (Java
  `LizzieFrame.toggleSetupMode`). Starting or switching an engine, or restarting the foreground
  engine, during setup mode, the root-only and conversion checks, and mutual exclusion with games,
  engine games, **AI Coach** and **Whole-game deep analysis** (整盘精析) remain as before. See
  [Editing](records.md#editing) and [ADR 0013](adr/0013-tsumego-session-and-local-study.md).
- **Tsumego frame** (死活题) uses a modern, symmetric frame algorithm instead of reproducing Java's
  `Tsumego` defects: **Auto detect** (自动检测) determines the outer surrounding attacker from
  open-side contour and enclosure geometry rather than stone count (Java's per-colour bounding boxes
  always tied and fell back to whichever side had more stones); empty boards, positions reaching
  all four edges, and invalid **Wall Distance** (墙面间距) values (`< 1`, non-integers, or above
  `max(width, height) - 3`) leave the record unchanged with an explicit explanation instead of
  framing an empty board, silently ignoring the request, or falling back to an older saved value;
  all four wall directions and non-square boards share one canonical orientation (fixing Java's
  reversed defender stones on right-side frames and height-for-width miscalculations on top/bottom
  non-square frames); **Add Ko Threat** (添加劫材) scans all four corners in both orientations plus
  safe edge slots without touching the problem or outer wall safety distance and never reports
  missing room for a placed threat; and frame komi is balanced to a half-integer from the exact
  outside area difference (kept within ±150). See
  [Tsumego frame](play-and-training.md#tsumego-frame).
- A [tsumego](play-and-training.md#tsumego-frame) needs no frame: moves are played on the problem
  itself while the engine analyses each position with both players' first moves kept near it, and
  the wall is an option. With an engine that cannot be kept to those points, the panel says so
  instead of analysing.
- Local tsumego verification checks a selected group without an engine. A proved first move
  can be tried even when a frame cannot be built.
  The verifier can compare virtual ko budgets and identify snapback and limited seki.
- **Tsumego frame** (死活题) opens a **Tsumego analysis** (死活分析) window. The board and
  bottom toolbar keep their space. Closing the window goes back to the game record. In
  Java, the centred **Tsumego frame** dialog covered the board and its **Confirm**
  replaced the open record. A local position is played on and analysed at once, its stones can be
  corrected on the board in **Edit problem** (改题; left click Black, right click White), a wall is
  added and removed in the panel, and **Back to game record**
  (返回原谱) restores the record set aside with its engine results. Leaving does not ask about the
  problem: **Back to previous problem** (回到上一题) brings it back with its trial moves, position and
  wall until the program quits. Shift+E on stones that reach all four edges starts a **Local study**
  (局部研究) of the real position instead of doing nothing: the engine's search is confined to
  dragged areas, with a move depth and a locked **Balance komi** (平衡贴目) that the record never
  keeps. The stones of an area can be isolated as a tsumego and the study returned to afterwards.
  **Capture Tsumego** (抓取死活题) puts the captured problem into such a session
  instead of opening the frame dialog. See
  [Tsumego frame](play-and-training.md#tsumego-frame) and
  [Local study](play-and-training.md#local-study).
- **Capture Tsumego** reads stones against the board's own colour measured in the marked grid,
  with a **Sensitivity** (灵敏度) setting, instead of Java's fixed thresholds over a square box:
  dark boards and themes, paper scans, numbered or marked stones and JPEG noise read correctly,
  and a problem taller than it is wide keeps its bottom rows. **Settings** (参数设置) checks each
  value against the range its label gives and stays open on a wrong one (Java saved nothing and
  closed), and offers **Restore defaults** (恢复默认). **Open tsumego picture** (打开图片) and
  **Paste tsumego picture** (粘贴图片识图), with Ctrl+V / Cmd+V in **Edit problem**, read a problem from a
  picture file or the clipboard, which Java could not; the grid is found in the picture or marked
  with three clicks, then adjusted with corner handles and a magnifier. See
  [problem pictures](play-and-training.md#tsumego-pictures).
- **Capture Tsumego** (Shift+T) freezes every display, each in a window of its own (on Wayland,
  where only the desktop portal may take the screen, one picture of the whole desktop in one
  window), and the problem is marked on whichever display shows it, with the same alignment as a
  picture file and right-click a step back; Java covered the primary screen only, re-captured it
  while the pointer moved, and a mistaken click meant starting again. **Hide the main window
  before capturing** (抓取前隐藏主窗口) chooses whether the main window hides first (on by
  default), and a hidden window
  is waited for only until it has gone, two seconds at most (on Wayland, which does not tell, 0.3
  seconds); Java always minimised it and waited a fixed 600 ms. Escape
  after Shift+T ends the capture without opening the instructions window again. See [Capture
  Tsumego](play-and-training.md#life-and-death-problems).

Text that Java showed in Chinese whatever the interface language follows the interface language
here: the Yike follow statuses in the Yike web window's title, including the sync-stopped status;
the **Yike live** (弈客直播) list's **Status** (状态) column; the network proxy warning's title; the
**Board synchronization tool** (棋盘同步工具)'s KataGo-only notice for GMA; and the **Web Viewer**
(Web 旁观) page. See [online records and board sync](online-and-sync.md).

Board synchronization offers one tool per platform: Windows only the **Board synchronization
tool**, macOS and Linux only the **Board synchronization tool(Simplified)**
(棋盘同步工具(简易版)), which runs on a Java runtime shipped with the program. Java offered the
simplified tool on every platform, on Windows beside the native one (Java `Menu.readBoardJava`,
`BottomToolbar.syncBoardJava`), until LizzieYzy Next (Java) removed it in June 2026
(`b76103d104fd21c986e8f55860d82b1bc756c1ad`). Since then LizzieYzy Next (Java) offers only the native
tool on Windows and no board synchronization tool on macOS and Linux. This client offers the
simplified tool as it was before the removal (`f718484e95d803247ea9a15b14e36de83595fa66`), on
macOS and Linux only. Its name has its own traditional Chinese and Thai translation; Java
showed it in simplified Chinese in traditional Chinese. In a Linux Wayland session the tool is
started with one Java argument more than Java gave it, `-Dawt.robot.screenshotMethod=dbusRemoteDesktop`,
so that its **Two-Way Sync** (双向同步) clicks reach native Wayland windows. See
[board synchronization](online-and-sync.md#board-synchronization) and
[ADR 0007](adr/0007-simplified-board-sync-on-macos-and-linux.md).

Gomoku is a kind of record here, not a setting: Java's **Use no-capture rules for Gomoku**
(五子棋无提子规则) switch (Java `Config.noCapture`), which made every move and every record read
while it was on capture nothing, is not part of this client. An SGF record with `GM[4]` is a
Gomoku record with its own Gomoku rule and never captures; every other record is Go and captures
as in Java. A Java settings import reports the switch as not migrated. **File** (文件) > **New
board** (新建) is a submenu of Go and Gomoku records instead of one item, **Set board size** chooses the
game type too, and on a Gomoku record **Rules** (规则) and `Shift+D` open a **Gomoku rule** panel
with a **Draw bias** (和棋归属) that also replaces the toolbar's **Komi**. See
[Records](records.md#editing), [Interface](interface.md#menus-toolbars-and-dialogs) and
[Java settings import](settings-and-data.md).

The English interface corrects Java's English text: misspellings (`Crtl+Shift+S`, `Suggetion`),
words run together (`DoubleEngine mode`, `StopGame`), labels that named something else (**New
board** was `New File`, **Main time (min)** (保留时间(分)) was `Save time(min)`) and controls or terms
written several ways (**GTP console** (GTP 控制台), **Hawk Eye** (超级鹰眼)), following the
[term table](localization.md#terms). Controls that shared an English name now have their own: the
toolbar's **Save and load** (存档) button and **File** > **Save** (保存), the board context
menu's **Insert black** (插入黑子) and the **Add black** (添加黑子) mode, and **Match rule details**
and the **Match rules** choice. The lead after komi and the board difference are told apart:
exported comments' win-rate summaries write `Lead:` or `Board lead:`, and the title bar's
analysis tooltip names `Black lead` or `Board lead` by the score display mode, as the status bar
already did (`Black leads by 3.0` / `Board lead:10.5`); Java's English showed `lead:` for both. The score
result reads `Black wins by 4 points` instead of `Black win4 points`. Function search describes
**Reset window positions** (重置界面位置) as discarding the saved window positions so that the next
start uses the defaults; Java's English said it restored them. The Genmove pause hint, the
advanced time settings help and its parse-failure message, and the tip in the engine game
settings are rewritten as plain English; the tip also keeps the condition the Chinese text has
and Java's English left out: pondering may stay on when the two engines run on two computers.
The four items under **Game > Continue game against AI** (棋局 > 人机续弈) are written like the
new-game items beside them, with the AI's color capitalized: Java's
`Continue game(AI plays white)(Genmove)(Enter)` reads
`Continue game (AI plays White) (Genmove mode) (Enter)`, and the Black and `(Analyze mode)` items
likewise. The advanced time option is spelled one way in its three dialogs: Java's
`Advance Time Settings` and `Advance time setting` in the new game and engine game dialogs read
`Advanced time settings`, and `Advance time:` in the **AI time control settings** (AI用时设置)
window reads `Advanced time:`; the help window's title reads `About advanced time settings`.

The other interface languages get the same kind of correction from the same term table. `Crtl`
reads `Ctrl` in every language. Traditional Chinese, Japanese, Korean and Thai take the term
table's spelling where a core term was written several ways: the Thai interface called the engine
`เครื่องยนต์` (a car engine) and visits `การเข้าชม` (page views), Korean wrote byoyomi three ways,
traditional Chinese now writes the Taiwanese `座標`, `佔` and `工具列`, and no label keeps an
underscore (`플래시_분석`, `Flash_วิเคราะห์`). A win-rate summary that a comment already holds is
still replaced when it was written with the earlier Korean or Thai visits label. Evident
mistranslations are fixed: the engine-game minimum move count, which
Thai read as `นาทีย้าย` ("minute move"); **Main time (min)**, which Thai read as `ประหยัดเวลา`
("save time"); `Engine failed to load`, which Japanese, Korean and Thai worded as the engine being
down or stalled; and the Leela/Sai **Resign winrate** (认输胜率), which simplified Chinese wrote as
`放弃胜利率` and Japanese, Korean and Thai as resigning from an office. Text left in English or Chinese is
translated where its meaning is certain: the Japanese, Korean and Thai `move focus`, the Japanese
stable update channel `正式`, and the Korean status bar's `Black lead:`. In Japanese, Korean and Thai
the lead including komi and the board difference no longer share a label (see
[score lead labels](localization.md#score-lead-labels)). Korean text that was still whole English
sentences or words is translated: among them the question shown when a record analysed by two
engines is opened, the scoring hint, the Leela visits limit and the do-not-show-again check box.
Korean, Thai, Japanese and traditional Chinese text that mixed in English words, English menu
paths (`Menu-File-Save as`) or code-style compounds (`DoubleEngine`, `WinRateMatch`) is
translated, with menu paths and button names written as that language's interface shows them,
and simplified Chinese corrects three labels that still held English (`% of winDiff`, `default`,
`win`). Commands, parameters, file names and product names stay as they are, and those a
translation had changed are restored (`analysis.cfg`, `contribute_example.cfg`,
`playoutDoublingAdvantage`). Where the Chinese text names a help page this product does not have,
the translation leaves it out. The do-not-show-again check box of the new board and replace file
prompts and of the analysis limit notice says in every language, simplified Chinese included, that
**Settings** (设置) turns it back on: **Do not show again (turn it back on in the Settings menu)**
(不再提示 (可在[菜单-设置]中再次打开)); Java's text pointed to `Menu-View-Main panel settings`, which
held only the two prompts' switches. The Thai KataGo rules dialog's apply button reads
`นำไปใช้` ("apply") instead of `สมัคร` ("sign up"), as the diagnostics dialog's button does, and
the Thai shortcut list no longer contains the English word `toggle`. This is not a full
retranslation, and the Japanese, Korean, Thai and traditional Chinese wording has not been reviewed
by native speakers.

Java text that says something wrong is corrected in the languages named below; the other
languages keep Java's text. Where simplified Chinese is named, this client's simplified Chinese
also differs from Java's.

- An engine game that reaches the maximum number of moves (Java `EngineGameInfo.finishedByMoves`)
  and the batch summary's count of such games (`EngineGameInfo.outOfMoveGame`) said the game ran
  out of moves or was in progress. English ` out of moves` reads ` move limit reached` and
  `Out of move games:` reads `Games over the move limit:`; Korean ` 이동 횟수 없음` and
  `이동 중인 게임:` read ` 수 제한 초과` and `수 제한 초과 대국:`; Thai ` หมดการเคลื่อนไหว` and
  `เกมที่อยู่นอกการเคลื่อนไหว:` read ` เกินจำนวนตาเดินสูงสุด` and `เกมที่เกินจำนวนตาเดินสูงสุด:`.
- The Japanese advanced time settings help (`AdvanceTimeSettings.describe`) called c of
  `time_settings a b c` the number of byoyomi periods (`cは秒読みの回数です`); it reads
  `cは秒読み1回の間に打つ手数です`, the number of moves to play in each byoyomi period, as GTP
  defines it.
- The Remote Compute payment notice (`RemoteCompute.payment.providerNotice`, all six languages,
  simplified Chinese included) said that LizzieYzy Next does not store payment details, naming
  the Java program that showed it. The notice speaks of the program showing it, so it says this app:
  English `LizzieYzy Next does not store payment details.` reads
  `This app does not store payment details.`, simplified Chinese
  `算力服务与支付由智子提供，LizzieYzy Next 不保存支付信息。` reads
  `算力服务与支付由智子提供，本软件不保存支付信息。`, and the other languages likewise (`本軟體`,
  `このアプリ`, `이 앱`, `แอปนี้`).
- The random start's win-rate condition (`SetAnaGameRandomStart.lblWinrate.text`) in simplified
  and traditional Chinese, `胜率不低于最高值` and `勝率不低於最高值` ("not below the highest"),
  reads `胜率不低于首选` and `勝率不低於首選` ("not below the first choice"): the move is compared
  with the engine's first candidate, as the English, Japanese, Korean and Thai text already says.
  The calculation row, which is compared with the highest value, is unchanged.
- The Remote Compute membership hint (`RemoteCompute.error.vipHint`, all six languages,
  simplified Chinese included) sent the user to advanced settings, which the **Remote Compute**
  (远程算力) page does not have; it points to **Connection mode** (连接方式), in each language's
  words for it. English `Switch to On-demand 1x in advanced settings, or check the Zhizi plan.`
  reads `Switch Connection mode to On-demand 1x, or check the Zhizi plan.`; simplified Chinese
  `请在高级设置中切换到“按量 1x”` reads `请在“连接方式”中切换到“按量 1x”`.
- The **Capture Tsumego** **Settings** (参数设置) labels for the black and white shares
  (`CaptureTsumeGoSettings.lblBlackPercent`, `lblWhitePercent`) in simplified and traditional
  Chinese gave `(0-100)`, while the values are checked from 1; they read `(1-100)`, as the
  English, Japanese, Korean and Thai labels already do. The Korean labels called both minimum
  shares a maximum (`최대 비율`) and read `최소 비율`; the Thai black label said the share of black
  people (`ของคนดำ`) and reads `เปอร์เซ็นต์ต่ำสุดสีดำ`, as the white one does.
- The **Contribute** (跑谱贡献) settings' simultaneous-games tip is two strings that the window
  joins on systems other than Windows (`ContributeSettings.gamesTip` and `gamesTip2`), and the
  English and Thai sentences ran together. English
  `Set simultaneous games,best equal to your optimal numSearchThreads in normal gtp config file.`
  and `By the end,unfinished games will not be saved.` read
  `Number of games played at the same time; best set to the numSearchThreads that works best in your normal GTP config file. `
  and `Unfinished games are not saved when it stops.`; the Thai first sentence ends with a space,
  as the Korean one already did.
- The Korean toolbar **Params** (参数) button (`Menu.paramsBtn`) and the **PDA** (激进度) and
  **Breadth** (广度) tooltips that name it (`Menu.chkPDA.toolTopText`, `Menu.chkWRN.toolTopText`)
  wrote `변수` ("variable"); they write `매개변수` ("parameter"), as the term table's game
  parameters do. The **Parameter** (参数) check item that shows or hides that group on the top
  toolbar (`Menu.showParamMenu`) wrote `변수` too and now also reads `매개변수`,
  so the button and its check item have one name; function search still finds it by the old
  word.
- On a Gomoku record, an engine game's draw in Japanese, in the batch end message, the saved
  summary and the file name, reads `引き分け`. Java has no Gomoku records; this client's earlier
  Gomoku support wrote `持碁` there, Java's Go result word (`ScoreResult.draw`), which Go results
  keep. The other languages are unchanged, and the SGF result stays `RE[0]`.
- Java text that called an engine list row an engine profile follows the term table's engine
  entry, in all six languages: the TensorRT button tooltips, screen reader descriptions and
  repair confirmation on the NVIDIA speed page (`AutoSetup.enableTensorRtTooltip`,
  `AutoSetup.enableTensorRtAccessibleDescription`, `AutoSetup.repairTensorRtTooltip`,
  `AutoSetup.repairTensorRtAccessibleDescription`, `AutoSetup.tensorRtRepairConfirmMessage`):
  English `Create or select the TensorRT engine profile.` reads
  `Create or select the TensorRT engine entry.`, `without changing engine profiles` reads
  `without changing engine entries` and `It will not change your current engine profile.` reads
  `It will not change your current engine entry.`; simplified Chinese `引擎 profile` reads
  `引擎条目`. Function search's description of **Engine settings** (引擎设置)
  (`FunctionSearch.description.engine.configuration`) said it opens engine profiles: English
  `Open engine profiles to configure available engines.` reads
  `Open engine settings to configure available engines.`, simplified Chinese
  `打开引擎配置档案，配置可用引擎。` reads `打开引擎设置，配置可用引擎。`.
- The thread policy hint shown when a benchmark has no engine entry to belong to
  (`EngineThreadPolicy.selectTarget`) did not use the term table's engine entry in Japanese and
  Thai. Japanese `測定前に対象エンジンを保存または選択してください。` reads
  `測定前に対象のエンジン項目を保存または選択してください。`, and Thai
  `โปรดบันทึกหรือเลือกรายการเอนจินเป้าหมายให้ชัดเจนก่อนทดสอบ` reads
  `โปรดบันทึกหรือเลือกเอนจินในรายการเป้าหมายให้ชัดเจนก่อนทดสอบ`.
- The **Deep analysis settings** dialog's title (`AnalysisSettings.title`, all six languages,
  simplified Chinese included) matches the **Analyze** (分析) menu item (`Menu.flashAnalyzeSettings`)
  and the automatic quick-analysis notices instead of Java's flash-analysis wording: simplified
  Chinese `闪电分析设置` reads `精析设置`, traditional Chinese `閃電分析設定` reads `精析設定`,
  English `Flash Analyze Settings` reads `Deep analysis settings`, Japanese `フラッシュ分析の設定`
  reads `詳細解析の設定`, Korean `플래시 분석 설정` reads `정밀 분석 설정`, and Thai
  `การตั้งค่าการวิเคราะห์แฟลช` reads `การตั้งค่าการวิเคราะห์แบบละเอียด`.

The new Japanese, Korean and Thai wording of these corrections has not been reviewed by native
speakers either.

When the foreground engine fails after it was ready (a local process ends, or a remote engine's
command ends or its connection is lost), the title of the window that reports the end reads
`Engine stopped unexpectedly`, in all six languages, and so does the status area when
**Automatically check that engines are alive** (自动检测引擎是否存活) is off. When that setting is
on (the default), the engine is normally started again (the exceptions are listed in the engine
docs linked below) and the status area shows `Engine is loading...`, then
`Engine failed to load` if the new start fails before it is ready. An established Zhizi session
that drops never opens that window, whatever the setting. The foreground Zhizi engine is
reconnected, at most three times in a row (see above), also while a background analysis such as
automatic quick analysis uses it
(`Engine is loading...`, then `Engine failed to load` if the new connection fails before it is
ready). It is not reconnected while a **Web Viewer** trial, board synchronization's GMA or
**Fox AI direct connection** (野狐 AI 直连) has it to itself, while it was left unrestored, or while
a starting position is being set up; the engine keeps the failure, `Engine stopped unexpectedly`,
and the status area shows it (while a **Fox AI direct connection** game's history is being
browsed, the status area first shows the browsing notice and `Return to live`).
A Zhizi engine playing in an engine game ends the game and starts again once it is over, back in
the foreground seat if it held it (`Engine is loading...`); one that was playing itself is
replaced by its other session instead. Java's status area said that the
engine failed to load and that window's title that the engine failed to start, although the
window's own text already said the engine had ended. A failure before the engine is
ready keeps `Engine failed to load` and the failed-start dialog keeps `Failed to start the engine`.
See [engine list and engine options](engines.md#engine-list-and-engine-options).

The main window's status line, side to move and win-rate bar names differ from
Java as described [there](interface.md#main-window-status).
