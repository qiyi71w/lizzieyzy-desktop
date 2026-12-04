# Differences from LizzieYzy Next

Besides the reference commit, this client follows the changes of the newer LizzieYzy Next release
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

Two additions that are not part of the newer release's changes:

- Engine games show the game's own rules in the rules caption and in **Match rule details**
  (本局规则详情). Java has had them since the reference commit (Java `MatchRulesDetailsDialog`) and
  the newer release left them as they were; this client adds them. See
  [Engine games](play-and-training.md#engine-games).
- An engine game's **Match rules** (本局规则) choices start with the rules panel's three Chinese
  rule sets (2027, its draw-to-first-pass variant, and 2002); Java's list has a single Chinese
  entry (Java `MatchRuleOption.CHINESE`). See [Engine games](play-and-training.md#engine-games).

Text that Java showed in Chinese whatever the interface language follows the interface language
here: the Yike follow statuses in the Yike web window's title, including the sync-stopped status;
the **Yike live** (弈客直播) list's **Status** (状态) column; the network proxy warning's title; the
**Board synchronization tool** (棋盘同步工具)'s KataGo-only notice for GMA; and the **Web Viewer**
(Web 旁观) page. See [online records and board sync](online-and-sync.md).

The English interface corrects Java's English text: misspellings (`Crtl+Shift+S`, `Suggetion`),
words run together (`DoubleEngine mode`, `StopGame`), labels that named something else (**New
board** (新建) was `New File`, **Main time (min)** (保留时间(分)) was `Save time(min)`) and controls or terms
written several ways (**GTP console** (GTP 控制台), **Hawk Eye** (超级鹰眼)), following the
[term table](localization.md#terms). Controls that shared an English name now have their own: the
toolbar's **Save and load** (存档) button and **File > Save** (文件 > 保存), the board context
menu's **Insert black** (插入黑子) and the **Add black** (添加黑子) mode, and **Match rule details**
and the **Match rules** choice. The lead after komi and the board difference are told apart:
exported comments' win-rate summaries write `Lead:` or `Board lead:`, and the title bar's
analysis tooltip names `Black lead` or `Board lead` by the score display mode, as the status bar
already did (`Black leads by 3.0` / `Board lead:10.5`); Java's English showed `lead:` for both. The score
result reads `Black wins by 4 points` instead of `Black win4 points`.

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
[score lead labels](localization.md#score-lead-labels)). This is not a full retranslation, and the
Japanese, Korean and Thai wording has not been reviewed by native speakers.

The main window's status line, side to move and win-rate bar names differ from
Java as described [there](interface.md#main-window-status).
