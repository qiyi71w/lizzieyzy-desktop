#!/usr/bin/env python3
"""Regenerate ui/src/i18n/javaStrings.json from the fixed Java resource bundles.

The UI shows Java's own wording. This script collects every resource key the UI uses (`t("Key")`
calls, `"key"` entries in ui/src/chrome/javaMenus.ts, and any other string literal in ui/src that
names a bundle key, as the tables that pass keys to t() through a helper do) and copies those
entries from the Java DisplayStrings bundles, per locale, falling back to the base bundle like
Java's ResourceBundle. A key the UI still uses that the fixed commit deleted keeps its entry at
PREVIOUS_SHA, the commit the table was taken from before, until the feature using it follows the
fixed commit; the script lists these keys. CORRECTIONS replaces the few Java entries that are
wrong, per locale, and holds the entries whose newer wording describes behaviour this product
does not have yet.

Usage: tools/extract_java_strings.py <java-checkout>
The Java checkout must be wimi321/lizzieyzy-next at 6a5c8d1524f8bdfd9163162a38dcf64c23402a1b
(tag next-2026-11-19.1), with cb53acc55eda42c6c671b5f668cd3b597456bf07 in its history.
"""
from __future__ import annotations

import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
FIXED_SHA = "6a5c8d1524f8bdfd9163162a38dcf64c23402a1b"
PREVIOUS_SHA = "cb53acc55eda42c6c671b5f668cd3b597456bf07"
L10N = "src/main/resources/l10n"
LOCALES = {
    "ZhCn": "DisplayStrings_zh_CN.properties",
    "EnUs": "DisplayStrings_en_US.properties",
    "ZhTw": "DisplayStrings_zh_TW.properties",
    "JaJp": "DisplayStrings_ja_JP.properties",
    "KoKr": "DisplayStrings_ko.properties",
    "ThTh": "DisplayStrings_th_TH.properties",
}

# Java entries this product corrects. 目数显示's items read as the opposite score in English,
# Korean and Thai (Menu.leadWithKomi shows KataGo's lead after komi, Menu.leadJustScore the board
# difference); they follow the Japanese and the Chinese, with the search aliases naming them. The
# Japanese update button was a request, the Yike sync failure was slang in three locales, the
# proxy subtitle named Java, and the Thai score lead labels said "lead" the metal (ตะกั่ว). The
# English and Thai settings title said "Shif+X". Some entries escape a character twice (\\: \\=
# \\! \\" \\uXXXX and a leading "\\ "), which Java reads as a backslash before the character and
# shows; they carry the once-escaped text, the leading one as the space the English entry starts with.
# AI 陪练's 认输 button read as resigning from an office in Japanese and Korean (辞任, 사임); it
# takes the words of the game's own resign button (Menu.resignBtn: 投了, 기권), as Thai already does.
# AI 解说's address note adds that a system or manual 网络代理 receives HTTP requests and the key
# unencrypted, which Java does not say. The Japanese restart hint (Lizzie.hint.restart) dropped
# the 変 of 変更内容, reading 「Lizzieyzyを再起動すると更内容が反映されます。」.
# 野狐棋谱 drops Java's bracketed "(输入野狐昵称获取)" in every locale: its tab already asks for the
# nickname.
#
# The English groups make the English interface say what each control does, the same way in every
# place (docs/localization.md):
# - Typos: misspelt words and the Crtl of two shortcuts.
# - One term, one spelling: a term or control written several ways (Gtp panel, Hawk eye, winRate,
#   tool bar, Flash_Analyze, ...) takes the term table's spelling. A label changed for this or any
#   group below takes sentence case.
# - Grammar: labels that were not English phrases; the score result read "Black win4 points".
# - Compounds and abbreviations: code-style compounds (GenmoveMode, MoreSettings), abbreviations
#   (Init Cmds, THR, CR/TR/SL/NO) and Title Case that set a label apart from its siblings.
# - Names that said something else: labels that named another action (New File clears the board,
#   Save time is the main time) or gave two controls one name (存档 and 保存 were both Save).
# - Score lead labels: 领先 and 盘面 were both lead:; they read Lead: / Board lead: in analysis
#   comments and Black lead: / Board lead: in the status bar.
# - Strings quoting a corrected label: messages, search aliases and descriptions that name a
#   control by its label follow the new label.
#
# The entries marked "held" keep PREVIOUS_SHA's wording where the fixed commit rewrote it for
# behaviour this product does not have yet; each goes when its feature follows the fixed commit.
# 评估此点 keeps naming the reason itself when it is unavailable (Java now keeps the item's name
# and adds the reason in brackets) and its tooltip keeps the conditions this product checks.
CORRECTIONS: dict[str, dict[str, str]] = {
    "ZhCn": {
        "ConfigDialog2.modern.proxy.subtitle": "控制程序自身网络请求使用的代理策略",
        "Menu.foxKifu": "野狐棋谱",
        "SetLeelaEngines.lblResign": "放弃胜利率(%,default -1,范围-1到30):",
        "Teacher.settings.apiHint": "填写服务地址和密钥，再选择解说模型。HTTP 不加密，仅用于本机服务或可信局域网。网络代理为手动配置，或系统设置让该地址走代理时，代理能读到 HTTP 请求内容和密钥。",
        # Held (see above).
        "RightClickMenu.trackPoint.requiresCapability": "选点重点研究不可用（需要本地 KataGo 支持）",
        "RightClickMenu.trackPoint.unavailableTooltip": "需要稳定局面，以及当前前台本地 KataGo 已支持选点重点研究",
        "RightClickMenu.trackPoint.upgradeRequired": "选点评估需要升级引擎",
    },
    "ZhTw": {
        "ConfigDialog2.modern.proxy.subtitle": "選擇來自應用程式的網路請求如何使用代理",
        "Menu.foxKifu": "野狐棋譜",
        "SetLeelaEngines.lblResign": "放棄勝利率(%,default -1,範圍-1到30):",
        "Teacher.settings.apiHint": "填寫服務網址與金鑰，再選擇解說模型。HTTP 不加密，僅用於本機服務或可信區域網路。網路代理為手動配置，或系統設定讓該網址經過代理時，代理能讀到 HTTP 請求內容和金鑰。",
        "YikeLiveDialog.syncFailed": "弈客同步失敗",
        # Held (see above).
        "RightClickMenu.trackPoint.requiresCapability": "選點重點研究不可用（需要本地 KataGo 支援）",
        "RightClickMenu.trackPoint.unavailableTooltip": "需要穩定局面，以及目前前台本地 KataGo 已支援選點重點研究",
        "RightClickMenu.trackPoint.upgradeRequired": "選點評估需要升級引擎",
    },
    "EnUs": {
        "ConfigDialog2.modern.proxy.subtitle": "Choose how network requests from the app use a proxy",
        "FunctionSearch.aliases.menu.kataScolreLead": "Show score lead|Including komi|Excluding komi",
        "FunctionSearch.aliases.settings.general": "comprehensive settings|application preferences|Config (Shift+X)",
        "Menu.comprehensiveSettings": "Config (Shift+X)",
        "Menu.foxKifu": "Fox kifu",
        "Menu.leadJustScore": "Excluding komi",
        "Menu.leadWithKomi": "Including komi",
        "Teacher.settings.apiHint": "Enter the service address and key, then choose a commentary model. HTTP is unencrypted; use it only for local services or trusted private networks. If Network proxy is set to a manual proxy, or to system settings that send this address through a proxy, the proxy can read HTTP requests and the key.",
        # Typos (see above).
        "AdvanceTimeSettings.describe": "<html>Advance time settings allow user to control engine's time settings by command,if use this settings other time settings will be disabled.<br />Currently two kind commands is supported:<br />1.time_settings<br />&nbsp;&nbsp;&nbsp;&nbsp;Standard GTP command,Format: time_settings a b c,a is keep time(seconds),b is byoyomi time(seconds),c is the number of moves in each byoyomi should be played.<br />2.kata-time_settings<br />&nbsp;&nbsp;&nbsp;&nbsp;KataGo's command,Reference:<a color=\"blue\" href=\"https://github.com/lightvector/KataGo/blob/master/docs/GTP_Extensions.md\">&nbsp;here</a></html>",
        "BottomToolbar.genmoveStopHint": "In genmove mode,need wait a move after paused.",
        "Contribute.pauseResumeTooFrequently": "Already sent request,do not Pause/Resume too frequently!",
        "Contribute.version.outOfDate": "<html>Current engine version is out of date",
        "Contribute.version.outOfDate2": "Please update to newest official version<br /><a color=\"blue\" href=\"https://github.com/lightvector/KataGo/releases\">Official Releases</a></html></html>",
        "EngineGameInfo.otherSettings": "Other settings:",
        "FunctionSearch.aliases.menu.saveBranchRaw": "Save raw branch|Save raw branch (Ctrl+Alt+S)",
        "FunctionSearch.aliases.menu.saveRaw": "Save raw game record|Save raw game record (Ctrl+Shift+S)",
        "Menu.saveBranchRaw": "Save raw branch (Ctrl+Alt+S)",
        "Menu.saveRaw": "Save raw game record (Ctrl+Shift+S)",
        "NewGameDialog.kataVisits": "Visits:",
        "RemoteEngineSettings.okButton": "Confirm",
        "SuggestionInfoOrderSettings.title": "Set candidate info display order",
        # One term, one spelling (see above).
        "AnalysisEngine.flashAnalyze": "Flash analysis",
        "AnalysisEngineCommandHelper.noAnalysisConfig": "The KataGo analysis config (analysis.cfg) was not found. KataGo auto setup can repair it.",
        "AnalysisEngineCommandHelper.noWeight": "No KataGo weights were found. KataGo auto setup can download them.",
        "AnalysisFrame.column4": "Winrate (%)",
        "AnalysisPartGame.title": "Flash analysis",
        "AnalysisSettings.title": "Flash analysis settings",
        "AnalysisTable.column1": "Index",
        "AnalysisTable.title": "Batch analysis progress table",
        "AutoPlay.chkAutoPlaySubbord": "Sub board (milliseconds)",
        "AutoSetup.title": "KataGo auto setup",
        "BottomToolbar.badMoves": "Hawk Eye",
        "ConfigDialog2.modern.display.quickLinks": "Show quick links",
        "EngineFailedMessage.openTensorRtRepairAccessibleDescription": "Open KataGo auto setup and repair the TensorRT engine that failed to start.",
        "EngineGameInfo.resignThreshold3": " moves,winrate below",
        "EngineGameInfo.titleWinRate": "winrate",
        "EngineGameParameters.invalidPda": "PDA must be a number from -3 to 3.",
        "EngineGameParameters.pda": "PDA",
        "EngineGameParameters.title": "Game parameters",
        "EnginePkConfig.lblresignSetting3": "winrate below",
        "FirstUseSettings.chkWinrate": "Winrate",
        "FirstUseSettings.lblMouseOverSubboard": "When mouse over sub board,sub board",
        "FirstUseSettings.lblWinratePerspective": "Winrate (score) perspective",
        "FoxKifuDownload.recentSearches": "Recent searches:",
        "FunctionSearch.aliases.analysis.bad-moves": "Hawk Eye|Hawk Eye (Y)",
        "FunctionSearch.aliases.menu.EnableEnterYikeGame": "Enable Yike live/room enter game room",
        "FunctionSearch.aliases.menu.bottomToolBar": "Bottom toolbar|Visible|Invisible",
        "FunctionSearch.aliases.menu.copySubBoardScreen": "Copy sub board screenshot|Copy sub board screenshot (Alt+C)",
        "FunctionSearch.aliases.menu.frameFontSize": "Interface font size|Small|Middle|Big|Other",
        "FunctionSearch.aliases.menu.gtpPanel": "GTP console|GTP console (E)",
        "FunctionSearch.aliases.menu.largeWinrateGraph": "Large winrate graph|Large winrate graph (Ctrl+W)",
        "FunctionSearch.aliases.menu.nextMoveHint": "Next move hint|Next move hint (J)|None|Simple circle|Circle with winrate/score difference (not a candidate, or a candidate with few visits)",
        "FunctionSearch.aliases.menu.showMouseOverWinrateGraph": "Show hover info on the winrate graph|Show hover info on the winrate graph (Black's view only)",
        "FunctionSearch.aliases.menu.showWinRateOrScoreLeadLine": "Show winrate or score lead line|win rate|Score lead|Both",
        "FunctionSearch.aliases.menu.suggestion1": "Winrate",
        "FunctionSearch.aliases.menu.topToolBar": "Top toolbar|Separated|Combined in menu|Invisible",
        "FunctionSearch.aliases.menu.winrateGraph": "Winrate graph|Winrate graph (Alt+W)",
        "FunctionSearch.aliases.tools.quick-start": "quick launch|start external program|Quick links",
        "FunctionSearch.description.analysis.bad-moves": "Configure Hawk Eye, the bad-move and blunder analysis view.",
        "FunctionSearch.description.menu.largeWinrateGraph": "Choose whether the winrate graph is displayed at a larger size.",
        "FunctionSearch.description.menu.showBlunderBar": "Show the blunder bar on the winrate graph.",
        "FunctionSearch.description.menu.showMouseOverWinrateGraph": "Show extra winrate graph information on mouse-over in the black perspective.",
        "FunctionSearch.description.menu.showWinrateGraphFill": "Fill the area under a single winrate graph curve.",
        "FunctionSearch.description.menu.winrateGraph": "Choose whether the winrate graph panel is visible.",
        "FunctionSearch.description.tools.quick-start": "Locate Quick links to choose and launch an external program; complete the launch at the original control.",
        "GtpConsolePane.title": "GTP console",
        "HumanSlGame.error.tensorRtCompanionMissing": "AI Coach cannot start from TensorRT because its CUDA companion is missing. Reinstall TensorRT in KataGo auto setup, or configure a bundled CUDA engine and try again.",
        "LizzieConfig.title.winrateStrokeWidth": "Winrate stroke width",
        "LizzieFrame.analysisCommandMissing": "No flash analysis engine command is configured. Open flash analysis settings now?",
        "LizzieFrame.commands.keyCtrlW": "ctrl-w|toggle large winrate graph",
        "LizzieFrame.commands.keyW": "alt+w|toggle winrate display",
        "LizzieFrame.commands.keyY": "y|show Hawk Eye",
        "LizzieFrame.commands.mousePointSub": "mouse on sub board|right/left click switch variation,wheel control moves",
        "LizzieFrame.quickAnalysis.retrying": "Quick winrate graph is retrying in the background...",
        "LizzieFrame.status.previousMove": "Previous move",
        "LizzieFrame.winrate": "winrate:",
        "Menu.EnableEnterYikeGame": "Enable Yike live/room enter game room",
        "Menu.alwaysShowBlackWinrate": "Always show Black's winrate/score",
        "Menu.batchAnalyzeTable": "Batch analysis progress table",
        "Menu.bottomToolBar": "Bottom toolbar",
        "Menu.btnAnalyze.btnFlashAnalyze": "Flash analysis",
        "Menu.btnHawkeye.toolTipText": "Hawk Eye (Y)",
        "Menu.copySubBoardScreen": "Copy sub board screenshot (Alt+C)",
        "Menu.editProgram": "Settings",
        "Menu.gtpPanel": "GTP console (E)",
        "Menu.hawkEye": "Hawk Eye (Y)",
        "Menu.largeWinrateGraph": "Large winrate graph (Ctrl+W)",
        "Menu.nextMoveHintInformation": "Circle with winrate/score difference (not a candidate, or a candidate with few visits)",
        "Menu.quickLinks": "Quick links",
        "Menu.showDoubleMenuBtn": "Combine/separate toolbar buttons",
        "Menu.showMouseOverWinrateGraph": "Show hover info on the winrate graph (Black's view only)",
        "Menu.showWinRateOrScoreLeadLine": "Show winrate or score lead line",
        "Menu.toolbar": "Toolbar",
        "Menu.topToolBar": "Top toolbar",
        "Menu.winrate": "Winrate",
        "Menu.winrateGraph": "Winrate graph (Alt+W)",
        "Menu.winrateGraphSettings": "Winrate graph settings",
        "MoreEngines.chkRemoteEngine": "Remote engine",
        "Movelistframe.allWinrate": " All(winrate",
        "Movelistframe.endAndWinrate": ") End(winrate",
        "Movelistframe.keyPanel.accuracy.tip": "Based on visits,stand for the difference between actual game and AI candidates,see details in [help-manual-Hawk Eye].",
        "Movelistframe.lblDiffConfig1": "Winrate loss threshold: First:",
        "Movelistframe.lblDropWinrate": "Winrate difference",
        "Movelistframe.middleAndWinrate": ") Middle(winrate",
        "Movelistframe.openAndWinrate": ") Opening(winrate",
        "Movelistframe.tableColumnThisWin": "Winrate",
        "Movelistframe.title": "Hawk Eye",
        "Movelistframe.winLoss": "Winrate loss",
        "NewAnaGameDialog.chkUsePlayMode": "Enter play mode (no winrate, variations etc.)",
        "NewAnaGameDialog.ponder": "AI ponder (at my turn)",
        "NewGameDialog.chkPonder": "AI ponder",
        "NewGameDialog.chkUsePlayMode": "Enter play mode",
        "NewGameDialog.chkUsePlayModeDescribe": "(No winrate, variations etc.)",
        "OtherPrograms.title": "Quick links settings",
        "RemoteEngineSettings.title": "Remote engine settings",
        "SGFParse.wrn": "Breadth:",
        "SetAnaGameRandomStart.lblWinrate.text": "Winrate not lower than best move -",
        "SetCustomMode.bigSubBoard": "Show large sub board",
        "SetCustomMode.bigWinrate": "Show large winrate",
        "SetCustomMode.floatSubBoard": "Independent sub board",
        "SetDiffAnalyze.lblWinThreshold": "Winrate threshold",
        "SetDiffAnalyze.noWinScore": "Wrong settings! Please choose at least one of winrate threshold/score threshold.",
        "SetKataEngines.lblAutoLoad": "Auto load",
        "SetLeelaEngines.lblResign": "Resign winrate  (%,default -1,range -1 to 30):",
        "StartAnaDialog.analyzeAllBranch": "Analyze all branches",
        "StatisticsThreshold.lblWinLoss": "Winrate",
        "SuggestionInfoOrderSettings.rdoWinrate": "Winrate",
        "TencentKifuDownload.recentSearches": "Recent searches:",
        "TsumeGoFrame.title": "Tsumego frame",
        "WaitForAnalysis.btnGtpConsole": "GTP console",
        "menu.frameFontSize": "Interface font size",
        # Grammar (see above).
        "AnalysisSettings.chkAlwaysOverride": "Always overwrite existing analysis results",
        "ContributeSettings.btnStart": "Start contributing!",
        "FoxKifuDownload.lblAfterGet": "After opening a game, this window:",
        "FunctionSearch.aliases.menu.alwaysGoToLastMove": "Always go to the last move when a new move is played",
        "FunctionSearch.aliases.menu.ignoreOutOfWidth": "Keep the scroll bar when too wide|Keep the scroll bar when too wide (the overflow is not shown)",
        "FunctionSearch.aliases.menu.notPlaySoundInSync": "Do not play sounds during sync",
        "FunctionSearch.aliases.menu.readBoardGetFocus": "Take focus when the mouse wheel is used on candidates",
        "FunctionSearch.aliases.menu.showReplaceFileConfirmDialog": "Confirm before overwriting a file when saving",
        "Menu.alwaysGoToLastMove": "Always go to the last move when a new move is played",
        "Menu.ignoreOutOfWidth": "Keep the scroll bar when too wide (the overflow is not shown)",
        "Menu.notPlaySoundInSync": "Do not play sounds during sync",
        "Menu.readBoardGetFocus": "Take focus when the mouse wheel is used on candidates",
        "Menu.saveMore": "More save options",
        "Menu.selectAvoidToolTipText": "Set a region to exclude from analysis",
        "Menu.showReplaceFileConfirmDialog": "Confirm before overwriting a file when saving",
        "NewEngineGameDialog.lblContinue": "Continue from the current position",
        "NewGameDialog.ContinuePlay": "Continue from the current position",
        "ScoreResult.blackWin": "Black wins by ",
        "ScoreResult.blackWinsDraw": "Black wins (a draw, and Black passed first)",
        "ScoreResult.whiteWin": "White wins by ",
        "ScoreResult.whiteWinsDraw": "White wins (a draw, and White passed first)",
        "SetKataPDA.chkAutoPDA": "Auto load these PDA settings (every PDA engine)",
        "TencentKifuDownload.lblAfterGet": "After opening a game, this window:",
        # Compounds and abbreviations (see above).
        "AnalysisFrame.checkUseMouseMove": "Mouse hover",
        "AnalysisFrame.maxVisits": "Max visits:",
        "AnalysisFrame.totalVisits": "Total visits:",
        "AnalysisSettings.btnConfirmAndRedo": "Reanalyze",
        "Byoyomi.newGame.byoyomi": "Byoyomi (sec)",
        "Byoyomi.newGame.byoyomiTimes": "Times",
        "ConfigDialog2.circle": "Circle",
        "ConfigDialog2.empty": "None",
        "ConfigDialog2.solid": "Solid",
        "ConfigDialog2.triangle": "Triangle",
        "ContributeView.btnSlowShutdown": "Normal stop (delayed)",
        "EngineGameInfo.analyzeMode": "Analyze mode",
        "EngineGameInfo.genmoveMode": "Genmove mode",
        "EnginePkConfig.chkSaveWinrate": "Auto save winrate graph",
        "EnginePkConfig.lblGameMAX": "Max moves",
        "EnginePkConfig.rdoAna": "Analyze mode",
        "EnginePkConfig.rdoGenmove": "Genmove mode",
        "EnginePkConfig.textAreaHint": "Tip:\r\nIf out of moves or both passed,game will be saved but will not be recorded in score.\r\nIn genmove mode,engine will use genmove command,Please add --noponder(leela),disable ponder(katago).\r\nIn analyze mode,engine will use lz-analyze or kata-analyze command,and Place the best move.",
        "FunctionSearch.aliases.menu.clearAllLizzieBestmoves": "Clear analysis|Clear analysis (all moves)",
        "FunctionSearch.aliases.menu.continueGameAgainstAi": "Continue game against AI|Continue game(AI plays black)(Genmove)(Enter)|Continue game(AI plays white)(Genmove)(Enter)|Continue game(AI plays black)(analyze mode)(Alt+Enter)|Continue game(AI plays white)(analyze mode)(Alt+Enter)",
        "FunctionSearch.aliases.menu.copyBoardScreen": "Copy board screenshot|Copy board screenshot (Shift+C)",
        "FunctionSearch.aliases.menu.customTopToolBar": "Custom items|Combine/separate toolbar buttons|Basic buttons(Separated only)|Play move tools|Allow/avoid region tools|Game controller|Max analyze per move(Time)(Seconds)|Max analyze per move(Playout)|Candidate analysis controller|Candidate display controller|Candidate info controller|Rule|Tsumego|Parameter|Goban|Save and load",
        "FunctionSearch.aliases.menu.deletePersistFile": "Reset window positions",
        "FunctionSearch.aliases.menu.redoDelete": "Redo delete (also in the right-click menu)",
        "FunctionSearch.aliases.menu.saveWinrate": "Save winrate graph screenshot|Save winrate graph screenshot (Shift+Alt+S)",
        "FunctionSearch.aliases.menu.undoDelete": "Undo delete (also in the right-click menu)",
        "FunctionSearch.aliases.menu.useKataEstimateShortcut": "Use shortcut (.)",
        "FunctionSearch.aliases.toolbar.game-stop": "Stop game",
        "FunctionSearch.description.menu.clearAllLizzieBestmoves": "Locate Clear analysis (all moves) to remove analysis results for every move; complete the clearing at the original control.",
        "FunctionSearch.description.menu.deletePersistFile": "Locate Reset window positions to restore the saved window positions; complete the reset at the original control.",
        "FunctionSearch.description.menu.saveWinrate": "Open Save winrate graph screenshot to export an image of the win-rate pane.",
        "LizzieFrame.currentRules.chn-ancient": "Ancient Chinese",
        "LizzieFrame.mainEngine": "Main engine:",
        "LizzieFrame.prompt.showControlsHint": "Hold X to view shortcuts",
        "LizzieFrame.saveAndLoad.chkZoomImage": "Enlarge thumbnails on hover",
        "LizzieFrame.saveAndLoad.del": "Delete",
        "LizzieFrame.subEngine": "Sub engine:",
        "Mannul.blackResign": "Black resigns",
        "Mannul.manualOne.enable": "Allow manual moves",
        "Mannul.whiteResign": "White resigns",
        "Menu.clearAllLizzieBestmoves": "Clear analysis (all moves)",
        "Menu.continueAnalyzeGameAsBlack": "Continue game(AI plays white)(analyze mode)(Alt+Enter)",
        "Menu.continueAnalyzeGameAsWhite": "Continue game(AI plays black)(analyze mode)(Alt+Enter)",
        "Menu.copyBoardScreen": "Copy board screenshot (Shift+C)",
        "Menu.deletePersistFile": "Reset window positions",
        "Menu.endGameBtn": "Stop game",
        "Menu.engineRules": "Set engine rules (KataGo) (Shift+D)",
        "Menu.extraMode2": "Double engine mode (Alt+6)",
        "Menu.redoDelete": "Redo delete (also in the right-click menu)",
        "Menu.saveWinrate": "Save winrate graph screenshot (Shift+Alt+S)",
        "Menu.showAnalyzeController": "Candidate analysis controller",
        "Menu.showCandidateController": "Candidate display controller",
        "Menu.showCandidateInfoController": "Candidate info controller",
        "Menu.stopAutoAnalyze": "Stop auto (batch) analysis",
        "Menu.undoDelete": "Undo delete (also in the right-click menu)",
        "Menu.useKataEstimateShortcut": "Use shortcut (.)",
        "MoreEngines.lblInitialCommand": "Initial commands:",
        "Movelistframe.btnSetStatisticsThresold": "Statistics threshold",
        "NewAnaGameDialog.title": "New game (analyze mode)",
        "NewEngineGameDialog.btnConfig": "More settings",
        "NewGameDialog.title": "New game (genmove mode)",
        "NewGameDialog.useFreeHandicap": "Enable free handicap (KataGo only)",
        "OnlineDialog.lblError.text": "Invalid URL.",
        "SetAiTimes.analyzeMode": "Analyze mode",
        "SetAiTimes.lblGenmoveMode": "Genmove mode",
        "SetKataRules.btnChnOldRule": "Ancient Chinese rules",
        "SetKataRules.btnChnRule": "Chinese rules",
        "SetKataRules.btnJpnRule": "Japanese rules",
        "SetKataRules.btnTTRule": "Tromp-Taylor rules",
        "SetKataRules.lblClassicRules": "Classic rules:",
        "SetKataRules.title": "KataGo rule settings (KataGo v1.3 or later)",
        "SetLeelaEngines.lblRam": "Max RAM limit  (MiB,default 2048,range 128 to 131072):",
        "TsumeGoFrame.rdoAutoDetect": "Auto detect",
        "TsumeGoFrame.rdoKeepOn": "Keep on",
        # Names that said something else (see above).
        "Byoyomi.newGame.saveTime": "Main time (min)",
        "ContributeView.btnSaveGameRecords": "Save all games",
        "FunctionSearch.aliases.files.new": "New board",
        "FunctionSearch.aliases.menu.checkUpdate": "Check for updates",
        "FunctionSearch.aliases.menu.shutdownAllEngine": "Shut down all engines",
        "FunctionSearch.aliases.menu.shutdownCurrentEngine": "Shut down current engine",
        "FunctionSearch.aliases.menu.shutdownCurrentEngine2": "Shut down current engine",
        "FunctionSearch.aliases.menu.shutdownOtherEngine": "Shut down other engines",
        "FunctionSearch.description.files.new": "Locate New board to create a new game record; complete creation at the original control.",
        "FunctionSearch.description.menu.shutdownAllEngine": "Locate Shut down all engines to stop every running engine; complete the shutdown at the original control.",
        "FunctionSearch.description.menu.shutdownCurrentEngine": "Locate Shut down current engine to stop the selected primary engine; complete the shutdown at the original control.",
        "FunctionSearch.description.menu.shutdownCurrentEngine2": "Locate Shut down current engine to stop the selected comparison engine; complete the shutdown at the original control.",
        "FunctionSearch.description.menu.shutdownOtherEngine": "Locate Shut down other engines to stop engines other than the selected primary engine; complete the shutdown at the original control.",
        "LizzieFrame.display.down": "Engine failed to load",
        "LizzieFrame.noNoticeAgain": "Do not show again",
        "LizzieFrame.saveAndLoad.btnDeleteAll": "Delete all",
        "MatchRules.details.title": "Match rule details",
        "Menu.checkUpdate": "Check for updates",
        "Menu.newBoard": "New board",
        "Menu.saveBtn": "Save and load",
        "Menu.showSaveLoadMenu": "Save and load",
        "Menu.shutdownAllEngine": "Shut down all engines",
        "Menu.shutdownCurrentEngine": "Shut down current engine",
        "Menu.shutdownEngine": "Shut down engine",
        "Menu.shutdownOtherEngine": "Shut down other engines",
        "RightClickMenu.addblack": "Insert black",
        "RightClickMenu.addwhite": "Insert white",
        "SetKataRules.lblHasButton": "Button:",
        "WindowsUpdate.btnCheck": "Check for updates",
        "WindowsUpdate.page.title": "Check for updates",
        "YikeLiveDialog.category.recommend": "Recommended",
        # Score lead labels (see above).
        "LizzieFrame.scoreLeadJustScore": "Black lead:",
        "LizzieFrame.scoreLeadWithKomi": "Board lead:",
        "SGFParse.leadJustScore": "Lead:",
        "SGFParse.leadWithKomi": "Board lead:",
        # Strings quoting a corrected label (see above).
        "Config.deletePersistFile": "Window positions reset. Please restart Lizzie!",
        "FunctionSearch.aliases.batch-progress": "batch analysis progress|analysis queue|Batch analysis progress table",
        "FunctionSearch.aliases.engine.rules": "engine rules|KataGo rules|scoring rules|Set engine rules (KataGo) (Shift+D)",
        "FunctionSearch.aliases.lightning-analysis-settings": "configure lightning analysis|quick analysis settings|Deep analysis settings|Flash analysis settings",
        "FunctionSearch.aliases.menu.customInfoOrdr": "Custom display order|Set candidate info display order",
        "FunctionSearch.aliases.stop-analysis": "stop automatic analysis|stop batch analysis|Stop auto (batch) analysis",
        "FunctionSearch.aliases.toolbar.force-avoid": "Set a region to exclude from analysis",
        "FunctionSearch.description.toolbar.force-avoid": "Locate Set a region to exclude from analysis; select the region at the original control.",
        # Held (see above).
        "RightClickMenu.trackPoint.requiresCapability": "Move focus unavailable (local KataGo capability required)",
        "RightClickMenu.trackPoint.unavailableTooltip": "Requires a stable position and the current foreground local KataGo with move-focus capability",
        "RightClickMenu.trackPoint.upgradeRequired": "Point evaluation requires an engine upgrade",
    },
    "JaJp": {
        "ConfigDialog2.modern.proxy.subtitle": "アプリからのネットワーク リクエストでプロキシを使用する方法を選択します",
        "HumanSlGame.btn.resign": "投了",
        "Lizzie.hint.restart": "Lizzieyzyを再起動すると変更内容が反映されます。",
        "LizzieChangeMove.txtMoveNumber.error": "無効な番号です!",
        "LizzieFrame.saveFileFailed": "保存に失敗しました!",
        "Menu.foxKifu": "野狐棋譜",
        "SetLeelaEngines.lblResign": "winRate を辞任 (%,default -1、範囲 -1 ～ 30):",
        "Teacher.settings.apiHint": "サービス URL とキーを入力し、解説モデルを選んでください。HTTP は暗号化されないため、ローカルサービスまたは信頼できるプライベートネットワークでのみ使用してください。ネットワークプロキシが手動構成の場合、またはシステム設定でこのアドレスにプロキシが使われる場合、プロキシは HTTP のリクエストとキーを読み取れます。",
        "WindowsUpdate.btnUpdate": "今すぐ更新",
        "YikeLiveDialog.syncFailed": "弈客の同期に失敗しました",
        # Held (see above).
        "RightClickMenu.trackPoint.requiresCapability": "move focus は利用不可（ローカル KataGo の対応が必要）",
        "RightClickMenu.trackPoint.unavailableTooltip": "安定した局面と、move focus 対応の現在のフォアグラウンドローカル KataGo が必要です",
        "RightClickMenu.trackPoint.upgradeRequired": "選点評価にはエンジンの更新が必要です",
    },
    "KoKr": {
        "AnalysisFrame.concentration": "집중:",
        "AnalysisFrame.maxVisits": "최대 방문수:",
        "Byoyomi.emptyTimeHint": "시간과 뵤요미는 동시에 없을 수 없습니다!",
        "ConfigDialog2.modern.proxy.subtitle": "앱의 네트워크 요청이 프록시를 사용하는 방법을 선택하세요.",
        "EngineGameInfo.backgroundPonder": " 배경고려:",
        "EngineGameInfo.finishedByDoublePass": " 더블 패스 게임",
        "EngineGameInfo.finishedByMoves": " 이동 횟수 없음",
        "EngineGameInfo.finishedWin": " 승리",
        "EngineGameInfo.firstVisits": " BestMove 방문수:",
        "EngineGameInfo.gameScore": " 점수:",
        "EngineGameInfo.gameWinrate": " 승률:",
        "EngineGameInfo.sgfStartBlackWin": " 검은색 승리",
        "EngineGameInfo.sgfStartWhiteWin": " 흰색 승리",
        "EngineGameInfo.totalVisits": " 총 방문수:",
        "FoxKifuDownload.points": " 포인트",
        "FoxKifuDownload.stones": " 돌",
        "FunctionSearch.aliases.menu.kataScolreLead": "우세 집수 표시|점수 리드 보기|덤 포함|덤 제외",
        "HumanSlGame.btn.resign": "기권",
        "Leelaz.autoAnalyzeComplete": "자동 분석 완료,SGF 저장 위치:",
        "Leelaz.autoAnalyzeStoppedSaved": "자동 분석을 중지했습니다. 현재 SGF 저장 위치:",
        "LizzieChangeMove.txtMoveNumber.error": "잘못된 번호!",
        "LizzieFrame.display.space": " 단축키=Space",
        "LizzieFrame.ifReplaceFile": "파일 바꾸기 \"",
        "LizzieFrame.prompt.showControlsHint": "x = 보기 컨트롤을 누르세요.",
        "LizzieFrame.saveFileFailed": "저장 실패!",
        "LizzieFrame.visits": "방문수:",
        "Menu.foxKifu": "Fox 기보",
        "Menu.leadJustScore": "덤 제외",
        "Menu.leadWithKomi": "덤 포함",
        "Movelistframe.AIscore": " 정확성",
        "Movelistframe.allWinrate": " 전체(승률",
        "Movelistframe.allmoves": " 모든 동작",
        "Movelistframe.analyzed": " 분석됨",
        "Movelistframe.avgDifference": " AvgLoss 승리/점수",
        "Movelistframe.movedAndAverage": " 이동 평균",
        "Movelistframe.movesAnd>": " 이동,>",
        "Movelistframe.movesAndEnd": " 이동) End(<",
        "Movelistframe.movesAndMiddle": " 이동) 중간(<",
        "Movelistframe.movesAndRightBrackets": " 이동)",
        "Movelistframe.scoreAndStdev": " 점수 표준편차",
        "Movelistframe.stdev": " 표준편차",
        "NewAnaGameDialog.noEngineHint": "엔진을 선택해주세요!",
        "ScoreResult.points": " 포인트",
        "SetKataPDA.lblTip": "팁: 동적 비율이 변경된 후 PDA는 핸디캡에 의해 재설정됩니다.",
        "SetKataRules.lblHasButton": "HasButton:",
        "SetKataRules.lblMultiStoneSuicide": "MultiStoneSuicide:",
        "SetKataRules.lblTaxRule": "세금 규칙:",
        "SetKataRules.lblWhiteHandicapBonus": "화이트핸디캡보너스:",
        "SetLeelaEngines.lblLagbuffer": "GTP 지연 버퍼(기본값 1, 범위 0~3000):",
        "SetLeelaEngines.lblRam": "최대 RAM 제한(MiB, 기본값 2048, 범위 128~131072):",
        "SetLeelaEngines.lblResign": "winRate 사임(%,default -1, 범위 -1 ~ 30):",
        "SetMatchAiPara.lblCalculation": "공식:",
        "Teacher.settings.apiHint": "서비스 주소와 키를 입력한 뒤 해설 모델을 선택하세요. HTTP는 암호화되지 않으므로 로컬 서비스나 신뢰할 수 있는 사설망에서만 사용하세요. 네트워크 프록시를 수동으로 구성했거나 시스템 설정이 이 주소에 프록시를 사용하면, 프록시가 HTTP 요청과 키를 읽을 수 있습니다.",
        "TencentKifuDownload.points": " 포인트",
        "TencentKifuDownload.stones": " 돌",
        "YikeLiveDialog.syncFailed": "Yike 동기화 실패",
        # Held (see above).
        "RightClickMenu.trackPoint.requiresCapability": "move focus 사용 불가 (로컬 KataGo 지원 필요)",
        "RightClickMenu.trackPoint.unavailableTooltip": "안정된 국면과 move focus를 지원하는 현재 포그라운드 로컬 KataGo가 필요합니다",
        "RightClickMenu.trackPoint.upgradeRequired": "착점 평가에는 엔진 업데이트가 필요합니다",
    },
    "ThTh": {
        "AnalysisFrame.concentration": "ความเข้มข้น:",
        "AnalysisFrame.maxVisits": "การเข้าชมสูงสุด:",
        "AnalysisFrame.totalVisits": "จำนวนการเข้าชมทั้งหมด:",
        "BoardRenderer.pureNetWhiteWinrate": "RawNet: WhiteWinRate",
        "BoardRenderer.pureNetWinrate": "อัตราการชนะของ RawNet:",
        "Byoyomi.emptyTimeHint": "เวลาและเบียโยมิไม่สามารถเป็นได้ในเวลาเดียวกัน!",
        "ChooseMoreEngine.lblchooseStart": "โหลดอัตโนมัติ:",
        "ChooseMoreEngine.title": "เลือกเครื่องยนต์(ดับเบิ้ลคลิก=สวิตช์)",
        "ConfigDialog2.modern.proxy.subtitle": "เลือกวิธีที่คำขอเครือข่ายจากแอปใช้พร็อกซี",
        "ContributeView.lblGameInfos.games": " เกม",
        "EngineGameInfo.backgroundPonder": " พื้นหลังไตร่ตรอง:",
        "EngineGameInfo.continueGame": " เล่นเกมต่อ:",
        "EngineGameInfo.exchange": " แลกเปลี่ยน สีดำ/ขาว:",
        "EngineGameInfo.finishedByDoublePass": " เกมผ่านสองครั้ง",
        "EngineGameInfo.finishedByMoves": " หมดการเคลื่อนไหว",
        "EngineGameInfo.finishedWin": " ชนะ",
        "EngineGameInfo.firstVisits": " BestMove การเข้าชม:",
        "EngineGameInfo.gameScore": " คะแนน:",
        "EngineGameInfo.gameWinrate": " อัตราการชนะ:",
        "EngineGameInfo.komi": " โคมิ:",
        "EngineGameInfo.maxMoves": " การเคลื่อนไหวสูงสุด:",
        "EngineGameInfo.randomPlay1": " สุ่มเล่น: ก่อน",
        "EngineGameInfo.randomPlay2": " การเคลื่อนไหว อัตราการชนะไม่ต่ำกว่าการเคลื่อนไหวที่ดีที่สุด",
        "EngineGameInfo.resignThreshold3": " ย้ายชนะอัตราด้านล่าง",
        "EngineGameInfo.result.totalVisits": " การเข้าชมทั้งหมด:",
        "EngineGameInfo.sgfStartBlackWin": " สีดำชนะ",
        "EngineGameInfo.sgfStartWhiteWin": " ไวท์ ชนะ",
        "EngineGameInfo.totalGames": " เกมแม็กซ์:",
        "EngineGameInfo.totalTime": " เวลาทั้งหมด:",
        "EngineGameInfo.totalVisits": " การเข้าชมทั้งหมด:",
        "EnginePkConfig.chkRandomMove": "สุ่ม:อันดับแรก",
        "EnginePkConfig.chkSatartNum": "StartNum(ค่าเริ่มต้น:1)",
        "EnginePkConfig.lblnameSetting": "ชื่อโฟลเดอร์เกมเป็นกลุ่ม (ครั้งเดียว):",
        "EnginePkConfig.lblresignSettingBlack": "เกณฑ์การลาออกของคนผิวดำ:",
        "EnginePkConfig.lblresignSettingWhite": "เกณฑ์การลาออกสีขาว:",
        "EnginePkConfig.textAreaHint": "เคล็ดลับ:\r\nหากไม่เคลื่อนไหวหรือผ่านทั้งสองอย่าง เกมจะถูกบันทึกไว้ แต่จะไม่ถูกบันทึกเป็นคะแนน\r\nใน GenmoveMode เอ็นจิ้นจะใช้คำสั่ง genmove โปรดเพิ่ม --noponder(leela) ปิดการใช้งานไตร่ตรอง (katago)\r\nใน AnalyzeMode เครื่องยนต์จะใช้คำสั่ง lz-analyze หรือ kata-analyze และวางตำแหน่งที่ดีที่สุด",
        "FirstUseSettings.lblHint": "คำแนะนำ:ใช้ล้อเลื่อนของเมาส์เพื่อควบคุมเกมและรูปแบบไปข้างหน้า/ข้างหลัง",
        "FirstUseSettings.lblNotice": "Noitce:0 หมายถึงไม่จำกัด คุณสามารถเปลี่ยนการตั้งค่าเหล่านี้ได้ในการตั้งค่า Menu-Settings-Initialize",
        "FoxKifuDownload.points": " แต้ม",
        "FoxKifuDownload.stones": " หมาก",
        "FunctionSearch.aliases.menu.kataScolreLead": "แสดงคะแนนนำ|รวมโคมิ|ไม่รวมโคมิ",
        "FunctionSearch.aliases.menu.newHumanSlGame": "โค้ช AI|โค้ช AI",
        "FunctionSearch.aliases.menu.setupBlackToPlay": "ฝ่ายดำเดิน|ดำเดิน",
        "FunctionSearch.aliases.menu.setupClearAll": "ล้างหมากจัดวางทั้งหมด|ล้างหมากตั้งค่าทั้งหมด",
        "FunctionSearch.aliases.menu.setupModeToggle": "โหมดจัดวางหมาก|โหมดตั้งค่าตำแหน่งเริ่มต้น",
        "FunctionSearch.aliases.menu.setupWhiteToPlay": "ฝ่ายขาวเดิน|ขาวเดิน",
        "FunctionSearch.aliases.settings.general": "การตั้งค่าทั้งหมด|การตั้งค่าแอปพลิเคชัน|กำหนดค่า (Shift+X)",
        "Leelaz.autoAnalyzeComplete": "วิเคราะห์อัตโนมัติเสร็จสมบูรณ์ SGF บันทึกใน:",
        "Leelaz.autoAnalyzeStoppedSaved": "หยุดการวิเคราะห์อัตโนมัติแล้ว บันทึก SGF ปัจจุบันไว้ที่:",
        "Leelaz.resign": "ลาออก!",
        "LizzieChangeMove.txtMoveNumber.error": "หมายเลขไม่ถูกต้อง!",
        "LizzieFrame.AIscore": "ความแม่นยำ:",
        "LizzieFrame.captures": "จับกิน:",
        "LizzieFrame.display.space": " ปุ่มลัด=ช่องว่าง",
        "LizzieFrame.ifReplaceFile": "แทนที่ไฟล์ \"",
        "LizzieFrame.mainEngine": "เครื่องยนต์หลัก:",
        "LizzieFrame.prompt.showControlsHint": "กด x = ควบคุมมุมมองค้างไว้",
        "LizzieFrame.replaceFileNotice": "เคล็ดลับ: หากคุณไม่ต้องการแทนที่ไฟล์ ให้ใช้ \"Menu-File-Save as\"",
        "LizzieFrame.saveFileFailed": "บันทึกล้มเหลว!",
        "LizzieFrame.scoreLeadJustScore": "คะแนนนำ:",
        "LizzieFrame.scoreLeadWithKomi": "คะแนนนำ:",
        "LizzieFrame.subEngine": "เครื่องยนต์ย่อย:",
        "LizzieFrame.visits": "การเข้าชม:",
        "LizzieFrame.winrate": "ชนะอัตรา:",
        "Menu.comprehensiveSettings": "กำหนดค่า (Shift+X)",
        "Menu.foxKifu": "บันทึกเกม Fox",
        "Menu.leadJustScore": "ไม่รวมโคมิ",
        "Menu.leadWithKomi": "รวมโคมิ",
        "MoreEngines.lblName": "ชื่อ:",
        "Movelistframe.AIscore": " ความแม่นยำ",
        "Movelistframe.allWinrate": " ทั้งหมด(winRate",
        "Movelistframe.allmoves": " ทุกการเคลื่อนไหว",
        "Movelistframe.analyzed": " วิเคราะห์แล้ว",
        "Movelistframe.avgDifference": " AvgLoss ชนะ/คะแนน",
        "Movelistframe.movedAndAverage": " เคลื่อนที่โดยเฉลี่ย",
        "Movelistframe.movesAnd>": " ย้าย,>",
        "Movelistframe.movesAndEnd": " ย้าย) สิ้นสุด (<",
        "Movelistframe.movesAndMiddle": " ย้าย) กลาง (<",
        "Movelistframe.movesAndRightBrackets": " ย้าย)",
        "Movelistframe.scoreAndStdev": " คะแนน stdev",
        "Movelistframe.stdev": " stdev",
        "MovenumberDialog.lblChangeTo": "แสดงครั้งสุดท้าย:",
        "NewAnaGameDialog.noEngineHint": "กรุณาเลือกเครื่องยนต์!",
        # Java's Thai bundle names both 差手 and 恶手 ความผิดพลาด; 恶手 reads ตาพลาด, the word Java's
        # coach panel uses for it, and 差手 keeps Java's word.
        "PlayerStrengthEstimate.moveRank.blunder": "ตาพลาด",
        "SGFParse.leadJustScore": "คะแนนนำ:",
        "SGFParse.leadWithKomi": "คะแนนนำ:",
        "SGFParse.seconds": " วินาที",
        "ScoreResult.points": " คะแนน",
        "SetAiTimes.lblAdvTime": "เวลาล่วงหน้า:",
        "SetAiTimes.lblFirstPo": "การเข้าชมครั้งแรก(ไม่บังคับ):",
        "SetAiTimes.lblGenmoveTime": "เวลา:",
        "SetAiTimes.lblKataTime": "KataGo เวลา:",
        "SetAiTimes.lblPo": "การเข้าชม(ไม่บังคับ):",
        "SetAiTimes.lblTime": "เวลา:",
        "SetKataEngines.Hint2": "<html>การแก้ไขอาจ <font color=\"red\">ส่งผลต่อความแข็งแกร่ง</font> คลิก <b><a href=\"https://github.com/lightvector/KataGo/blob/20d34784703c5b4000643d3ccc43bb37d418f3b5/cpp/configs/gtp_example.cfg#L76\"><font color=\"blue\">ที่นี่</font></a></b> เพื่อรับข้อมูลเพิ่มเติม</html>",
        "SetKataEngines.lblHint": "เคล็ดลับ: ต้องใช้ KataGo v1.4 หรือใหม่กว่า",
        "SetKataEngines.lblPDA": "playoutการได้เปรียบสองเท่า (ค่าเริ่มต้น 0.0, ช่วง -3.0 ถึง 3.0):",
        "SetKataEngines.lblWRN": "การวิเคราะห์WideRootNoise (ค่าเริ่มต้น 0.04, ช่วง 0.0 ถึง 2.0):",
        "SetKataPDA.lblTip": "เคล็ดลับ: PDA จะถูกรีเซ็ตโดยแต้มต่อหลังจากการเปลี่ยนแปลงอัตราส่วนไดนามิก",
        "SetKataRules.lblClassicRules": "กฎคลาสสิก:",
        "SetKataRules.lblHasButton": "มีปุ่ม:",
        "SetKataRules.lblKoRule": "โครูลส์:",
        "SetKataRules.lblMultiStoneSuicide": "มัลติสโตนฆ่าตัวตาย:",
        "SetKataRules.lblScoringRule": "การให้คะแนน:",
        "SetKataRules.lblTaxRule": "กฎภาษี:",
        "SetKataRules.lblWhiteHandicapBonus": "ไวท์แฮนดิแคปโบนัส:",
        "SetLeelaEngines.lblHint": "เคล็ดลับ: ต้องใช้เครื่องยนต์ Leela/Sai",
        "SetLeelaEngines.lblLagbuffer": "GTP lagbuffer (ค่าเริ่มต้น 1 ช่วง 0 ถึง 3000):",
        "SetLeelaEngines.lblRam": "ขีดจำกัด RAM สูงสุด (MiB ค่าเริ่มต้น 2048 ช่วง 128 ถึง 131072):",
        "SetLeelaEngines.lblResign": "ลาออก winRate (%,default -1,ช่วง -1 ถึง 30):",
        "SetLeelaEngines.lblVisits": "ขีดจำกัดการเข้าชมสูงสุด (ช่วง 0 ถึง 1000000000,0 หมายถึงไม่จำกัด):",
        "SetMatchAiPara.lblCalculation": "สูตร:",
        "Teacher.settings.apiHint": "กรอกที่อยู่บริการและคีย์ แล้วเลือกโมเดลอธิบาย HTTP ไม่เข้ารหัส จึงควรใช้กับบริการในเครื่องหรือเครือข่ายส่วนตัวที่เชื่อถือได้เท่านั้น หากพร็อกซีเครือข่ายกำหนดค่าด้วยตนเอง หรือการตั้งค่าระบบให้ที่อยู่นี้ผ่านพร็อกซี พร็อกซีจะอ่านคำขอ HTTP และคีย์ได้",
        "TencentKifuDownload.points": " คะแนน",
        "TencentKifuDownload.stones": " หิน",
        "menu.setFrameSizeRestart": "ตั้งค่าสำเร็จ โปรดรีสตาร์ท Lizzie!",
        # Held (see above).
        "RightClickMenu.trackPoint.requiresCapability": "ใช้ move focus ไม่ได้ (ต้องใช้ KataGo ภายในเครื่องที่รองรับ)",
        "RightClickMenu.trackPoint.unavailableTooltip": "ต้องมีตำแหน่งที่เสถียรและ KataGo ภายในเครื่องที่อยู่เบื้องหน้าและรองรับ move focus",
        "RightClickMenu.trackPoint.upgradeRequired": "การประเมินจุดต้องอัปเกรดเอนจิน",
    },
}


def parse_properties(text: str) -> dict[str, str]:
    """java.util.Properties text format: continuation lines, escapes, \\uXXXX."""
    lines = text.replace("\r\n", "\n").split("\n")
    logical: list[str] = []
    buf = ""
    for line in lines:
        if buf:
            line = buf + line.lstrip()
            buf = ""
        trailing = len(line) - len(line.rstrip("\\"))
        if trailing % 2 == 1:
            buf = line[:-1]
            continue
        logical.append(line)
    out: dict[str, str] = {}
    for line in logical:
        s = line.lstrip()
        if not s or s[0] in "#!":
            continue
        m = re.match(r"((?:[^=:\s\\]|\\.)+)\s*[=:]?\s*(.*)$", s)
        if not m:
            continue
        out[unescape(m.group(1))] = unescape(m.group(2))
    return out


def unescape(s: str) -> str:
    def rep(m: re.Match) -> str:
        c = m.group(1)
        if c.startswith("u"):
            return chr(int(c[1:], 16))
        return {"n": "\n", "t": "\t", "r": "\r", "f": "\f"}.get(c, c)

    return re.sub(r"\\(u[0-9a-fA-F]{4}|.)", rep, s)


def used_keys() -> tuple[set[str], set[str]]:
    """Keys passed to t("...") literally, plus `key: "..."` fields of the UI's data tables
    (menus, toolbars), which reach t() through the table, keys the Rust core writes into records
    through `java_text("...")` and the function catalogue's keys; then the UI's other dotted
    string literals, wanted where they name a bundle key."""
    keys: set[str] = set()
    literals: set[str] = set()
    for ts in (ROOT / "ui/src").rglob("*.ts"):
        text = ts.read_text(encoding="utf-8")
        keys.update(re.findall(r"\bt\(\s*\"([^\"]+)\"", text))
        keys.update(re.findall(r"\"?\bkey\"?:\s*\"([^\"]+)\"", text))
        literals.update(re.findall(r"\"([A-Za-z][\w-]*(?:\.[\w-]+)+)\"", text))
    for rs in (ROOT / "crates").rglob("*.rs"):
        keys.update(re.findall(r"\bjava_text\(\s*[^,()]+,\s*\"([^\"]+)\"", rs.read_text(encoding="utf-8")))
    catalog = json.loads((ROOT / "crates/lizzie-core/src/function_search/catalog.json").read_text(encoding="utf-8"))
    keys.update(catalog["categories"])
    for entry in catalog["entries"]:
        keys.update(entry[field] for field in ("title", "description", "category", "aliases", "weakAliases") if entry[field])
        keys.update(entry["path"])
    return keys, literals


def main() -> None:
    java = Path(sys.argv[1])
    sha = subprocess.run(["git", "-C", str(java), "rev-parse", "HEAD"], capture_output=True, text=True).stdout.strip()
    if sha != FIXED_SHA:
        raise SystemExit(f"{java} is at {sha or '?'}, expected {FIXED_SHA}")

    def fixed(file: str) -> dict[str, str]:
        return parse_properties((java / L10N / file).read_text(encoding="utf-8"))

    def previous(file: str) -> dict[str, str]:
        shown = subprocess.run(["git", "-C", str(java), "show", f"{PREVIOUS_SHA}:{L10N}/{file}"],
                               capture_output=True, encoding="utf-8")
        if shown.returncode != 0:
            raise SystemExit(f"{java} cannot show {PREVIOUS_SHA}:{L10N}/{file}: {shown.stderr.strip()}")
        return parse_properties(shown.stdout)

    base = fixed("DisplayStrings.properties")
    keys, literals = used_keys()
    # A function's aliases and description are wanted only while the catalogue lists the function.
    per_function = ("FunctionSearch.aliases.", "FunctionSearch.description.")
    keys.update(key for key in base if key.startswith("FunctionSearch.") and not key.startswith(per_function))
    # Match summaries and notices select Java keys dynamically by side/outcome; AI 解说 statuses,
    # failures and ChatGPT messages arrive from the core and the adapter as Teacher.* keys; Fox
    # direct-connection statuses and failures arrive from the core as Fox.* keys.
    keys.update(key for key in base if key.startswith(("EngineGameInfo.", "EnginePkConfig.",
        "NewEngineGameDialog.", "Mannul.", "Teacher.", "Fox.")))
    keys.add("GtpConsolePane.isEngineGame")
    bundles = {locale: fixed(file) for locale, file in LOCALES.items()}
    for bundle in bundles.values():
        keys.update(key for key in bundle if key.startswith("FunctionSearch.") and not key.startswith(per_function))
    keys.update(key for key in literals if key in base or any(key in bundle for bundle in bundles.values()))
    previous_base = previous("DisplayStrings.properties")
    previous_bundles = {locale: previous(file) for locale, file in LOCALES.items()}
    result: dict[str, dict[str, str]] = {}
    missing: set[str] = set()
    held: set[str] = set()
    for locale, bundle in bundles.items():
        table = {}
        for k in sorted(keys):
            if k in bundle:
                table[k] = bundle[k]
            elif k in base:
                table[k] = base[k]
            elif k in previous_bundles[locale] or k in previous_base:
                table[k] = previous_bundles[locale].get(k, previous_base.get(k))
                held.add(k)
            else:
                missing.add(k)
        table.update(CORRECTIONS.get(locale, {}))
        result[locale] = table
    out = ROOT / "ui/src/i18n/javaStrings.json"
    out.parent.mkdir(parents=True, exist_ok=True)
    source = f"wimi321/lizzieyzy-next {FIXED_SHA} {L10N}; keys deleted there from {PREVIOUS_SHA}"
    out.write_text(json.dumps({"source": source, "strings": result},
                              ensure_ascii=False, indent=1, sort_keys=True) + "\n", encoding="utf-8")
    print(f"{len(keys)} keys, {len(held)} deleted at {FIXED_SHA[:8]} and taken from {PREVIOUS_SHA[:8]}:")
    for k in sorted(held):
        print("  ", k)
    # Keys that are literal Java text (language names, Chinese-only items) are expected here.
    print(f"{len(missing)} without a bundle entry (shown literally):")
    for k in sorted(missing):
        print("  ", k)


if __name__ == "__main__":
    main()
