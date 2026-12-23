// The main-window menu bar: the items of Java's Menu.java (fixed Java
// wimi321/lizzieyzy-next cb53acc55eda42c6c671b5f668cd3b597456bf07, src/main/java/featurecat/lizzie/gui/Menu.java,
// with 同步 > OGS棋谱 after 腾讯棋谱 as in the newer 6a5c8d1524f8bdfd9163162a38dcf64c23402a1b), grouped as
// this product groups them. Each item keeps Java's text, check state and action; the menus they sit
// in are this product's:
// - the engine menu holds everything about engines: after Java's engine list, restart and close,
//   设置's 引擎规则 / 引擎参数, 显示 > 面板's Gtp控制台, 设置's 引擎设置 (Java's 引擎(Alt+X), renamed),
//   and the 跑谱贡献 menu as its last submenu (shown as 设置 > 显示跑谱贡献菜单 says). Java's
//   引擎一键设置 and 远程算力 items are left out: the toolbar's 引擎设置, the bottom bar's 远程算力 and
//   function search open those pages of the 引擎设置 window;
// - 窗口 (this product's menu, after 显示) holds 显示's 面板, 工具栏, 布局模式 (renamed 布局, see
//   below), 浮动棋盘模式, 主棋盘/界面位置, 黑白胜率大字 and 重置界面位置, and 主界面设置's 放大小棋盘,
//   放大胜率图, 显示评论/问题手面板顶部控制条 and 总在最前; 显示 keeps what the board and graphs show,
//   with 主界面设置's 棋盘下方显示黑白名字 and 记录选点信息到评论中; 主界面设置's two confirmation
//   switches are in 设置, followed by this product's 达到分析限制时提示 (Java had no switch to turn the
//   analysis limit notice back on once its 不再提示 was ticked);
// - 起始局面设置 is in 编辑, after 交替落子; 编辑棋局信息 and 设置棋盘大小 are in 棋局, before 修改AI用时.
// 文件 > 新建 (Java's item, which made an empty board of the current kind) is this product's
// submenu of new records (NEW_RECORD_MENU): a Go record, a Gomoku record of each rule and
// 其他棋盘大小… (设置棋盘大小 with its 棋类 and 五子棋规则); it keeps Java's id, so function search
// still leads to it.
// 显示 > 外观主题 > 外观模式 is this product's own submenu;
// 窗口 > 面板 > 编辑面板布局… is this product's own item (the panel arrangement's edit mode);
// 分析 > 局部研究 (after 死活题) is this product's own item (死活分析's 局部研究), and so are 打开图片
// and 粘贴图片识图 (after 抓取死活题: a problem picture from a file or the clipboard);
// 窗口 > 布局 is this product's list of layouts (GLOSSARY.md 布局, ADR 0002) in place of Java's
// 布局模式 and the two 自定义布局 items: the seven built-in layouts with Java's item texts and ids
// made from their keys (浮动双棋盘(Alt+7) joins them from 浮动棋盘模式), the custom layouts (a
// dynamic list), then this product's 恢复初始设置, 另存为新布局…, 编辑面板布局… (面板's item again)
// and 布局设置…;
// 黑白胜率大字 follows wimi321/lizzieyzy-next 6a5c8d1524f8bdfd9163162a38dcf64c23402a1b
// (Menu.java:652-655), with this product's id; 棋局 > 对局参数 follows the same
// commit (Menu.java:3125, EngineGameParameterControls.addMenuEntry, after 暂停/继续引擎对局),
// with this product's id;
// 顶部工具栏 > 自定义内容's 激进度 / 广度 (ToolbarParameterToggles) and 候选点上限
// (SuggestionLimitField), and 同步 > Web 旁观 > 强制结束试下, follow wimi321/lizzieyzy-next
// 6a5c8d1524f8bdfd9163162a38dcf64c23402a1b (Menu.java:4095-4098, 4506-4541); 顶部工具栏 >
// 自定义内容's AI 陪练, AI 解说, 贴目, 在线棋谱, 棋力评估 and 引擎设置 and 底部工具栏 > 自定义内容's
// 远程算力 and 更新官方权重 are this product's own items, each titled by its control's text;
// 同步 > 棋盘同步工具(简易版) (Menu.readBoardJava) follows wimi321/lizzieyzy-next
// f718484e95d803247ea9a15b14e36de83595fa66 (Menu.java:4119-4128, before 棋盘同步工具), with this
// product's id, and it and 棋盘同步工具 show as the platform's tool (readboard/tool.ts); and
// this product leaves out 底部工具栏's 详细工具栏(过时的)(仅中文) submenu. `key` is the DisplayStrings resource key,
// this product's resource key (i18n/productStrings.json), or literal text where Java uses literal
// text; `id` the Java action id (AutoAnalyzeMenu.ACTION_PROPERTY / FunctionCatalog), or a product
// id for an item Java gave none (自定义内容's later and own items) or whose key another item shares
// (工具栏's 显示 / 不显示). 强制结束试下 takes the id of the bottom bar's 同步 item it shares its action
// with. Which entries are available is decided by the command catalog (commands.ts), not here.

export type MenuNode =
  | { t: "sep" }
  | { t: "item" | "check" | "radio" | "dynamic" | "submenu"; key: string; id?: string; when?: string; suffix?: string; items?: MenuNode[] };

export interface TopMenu {
  key: string;
  when?: string;
  items: MenuNode[];
}

export const JAVA_MENUS: TopMenu[] = [
 {
  "key": "Menu.fileMenu",
  "items": [
   {
    "t": "submenu",
    "key": "Menu.newBoard",
    "id": "files.new",
    "items": [
     {
      "t": "item",
      "key": "product.newGoRecord",
      "id": "files.new-go"
     },
     {
      "t": "sep"
     },
     {
      "t": "item",
      "key": "product.newGomokuRenju",
      "id": "files.new-gomoku-renju"
     },
     {
      "t": "item",
      "key": "product.newGomokuFreestyle",
      "id": "files.new-gomoku-freestyle"
     },
     {
      "t": "item",
      "key": "product.newGomokuStandard",
      "id": "files.new-gomoku-standard"
     },
     {
      "t": "item",
      "key": "product.newGomokuCaro",
      "id": "files.new-gomoku-caro"
     },
     {
      "t": "sep"
     },
     {
      "t": "item",
      "key": "product.newOtherSize",
      "id": "files.new-other-size"
     }
    ]
   },
   {
    "t": "item",
    "key": "Menu.open",
    "id": "files.open"
   },
   {
    "t": "dynamic",
    "key": "Menu.openRecent",
    "id": "files.recent"
   },
   {
    "t": "item",
    "key": "Menu.openUrl",
    "id": "files.url"
   },
   {
    "t": "sep"
   },
   {
    "t": "item",
    "key": "Menu.save",
    "id": "files.save"
   },
   {
    "t": "item",
    "key": "Menu.saveAs",
    "id": "files.save-as"
   },
   {
    "t": "submenu",
    "key": "Menu.saveMore",
    "items": [
     {
      "t": "item",
      "key": "Menu.saveRaw",
      "id": "menu.saveRaw"
     },
     {
      "t": "item",
      "key": "Menu.saveCommentRaw",
      "id": "menu.saveCommentRaw"
     },
     {
      "t": "item",
      "key": "Menu.saveBranchRaw",
      "id": "menu.saveBranchRaw"
     },
     {
      "t": "item",
      "key": "Menu.saveMainBoardScreen",
      "id": "menu.saveMainBoardScreen"
     },
     {
      "t": "item",
      "key": "Menu.saveSubBoardScreen",
      "id": "menu.saveSubBoardScreen"
     },
     {
      "t": "item",
      "key": "Menu.saveWinrate",
      "id": "menu.saveWinrate"
     }
    ]
   },
   {
    "t": "item",
    "key": "Menu.saveAndLoad",
    "id": "menu.saveAndLoad"
   },
   {
    "t": "sep"
   },
   {
    "t": "item",
    "key": "Menu.copyBoardScreen",
    "id": "menu.copyBoardScreen"
   },
   {
    "t": "item",
    "key": "Menu.copySubBoardScreen",
    "id": "menu.copySubBoardScreen"
   },
   {
    "t": "item",
    "key": "Menu.copySgf",
    "id": "menu.copySgf"
   },
   {
    "t": "item",
    "key": "Menu.pasteSgf",
    "id": "menu.pasteSgf"
   },
   {
    "t": "sep"
   },
   {
    "t": "check",
    "key": "Menu.loadKomi",
    "id": "menu.loadKomi"
   },
   {
    "t": "sep"
   },
   {
    "t": "item",
    "key": "Menu.forceExit",
    "id": "menu.forceExit"
   },
   {
    "t": "item",
    "key": "Menu.exit",
    "id": "menu.exit"
   }
  ]
 },
 {
  "key": "Menu.viewMenu",
  "items": [
   {
    "t": "check",
    "key": "Menu.coordsMenu",
    "id": "menu.coordsMenu"
   },
   {
    "t": "submenu",
    "key": "Menu.moveMenu",
    "id": "menu.moveMenu",
    "items": [
     {
      "t": "check",
      "key": "Menu.noMoveNum"
     },
     {
      "t": "check",
      "key": "Menu.lastOneMoveNum"
     },
     {
      "t": "check",
      "key": "Menu.lastFiveMoveNum"
     },
     {
      "t": "check",
      "key": "Menu.lastTenMoveNum"
     },
     {
      "t": "check",
      "key": "Menu.allMoveNum"
     },
     {
      "t": "check",
      "key": "Menu.anyMoveNum"
     },
     {
      "t": "check",
      "key": "Menu.moveNumberAlwaysFromOne",
      "id": "menu.moveNumberAlwaysFromOne"
     },
     {
      "t": "sep"
     },
     {
      "t": "check",
      "key": "Menu.moveNumberInBracnhFromOne",
      "id": "menu.moveNumberInBranchFromOne"
     },
     {
      "t": "check",
      "key": "Menu.moveNumberInBracnhFromOneContinue"
     },
     {
      "t": "sep"
     },
     {
      "t": "check",
      "key": "Menu.showAllMoveNumberInBranch",
      "id": "menu.showAllMoveNumberInBranch"
     },
     {
      "t": "sep"
     },
     {
      "t": "check",
      "key": "Menu.showMoveNumberOnVariationPane",
      "id": "menu.showMoveNumberOnVariationPane"
     }
    ]
   },
   {
    "t": "submenu",
    "key": "Menu.moveRankMenu",
    "id": "menu.moveRankMenu",
    "items": [
     {
      "t": "check",
      "key": "Menu.rankMenu.rankNoneMove"
     },
     {
      "t": "check",
      "key": "Menu.rankMenu.rankLastMove"
     },
     {
      "t": "check",
      "key": "Menu.rankMenu.lblCustomMove",
      "when": "javaLooks"
     },
     {
      "t": "check",
      "key": "Menu.rankMenu.setCustomMoves",
      "when": "windows",
      "suffix": "{display.moveRankCustom}"
     },
     {
      "t": "check",
      "key": "Menu.rankMenu.rankAllMove"
     },
     {
      "t": "sep"
     },
     {
      "t": "check",
      "key": "Menu.showMoveRankInOrigin"
     },
     {
      "t": "submenu",
      "key": "Menu.rankMenu.evaluationMode",
      "items": [
       {
        "t": "radio",
        "key": "Menu.rankMenu.evaluationMode.auto"
       },
       {
        "t": "radio",
        "key": "Menu.rankMenu.evaluationMode.score"
       },
       {
        "t": "radio",
        "key": "Menu.rankMenu.evaluationMode.winrate"
       },
       {
        "t": "sep"
       },
       {
        "t": "radio",
        "key": "Menu.rankMenu.evaluationMode.combined"
       }
      ]
     }
    ]
   },
   {
    "t": "submenu",
    "key": "Menu.Suggestions",
    "items": [
     {
      "t": "check",
      "key": "Menu.winrate",
      "id": "menu.suggestion1"
     },
     {
      "t": "check",
      "key": "Menu.visits",
      "id": "menu.suggestion2"
     },
     {
      "t": "check",
      "key": "Menu.scoreLead",
      "id": "menu.suggestion3"
     },
     {
      "t": "sep"
     },
     {
      "t": "check",
      "key": "Menu.showScoreAsDiff",
      "id": "menu.showScoreAsDiff"
     },
     {
      "t": "item",
      "key": "Menu.customInfoOrdr",
      "id": "menu.customInfoOrdr"
     },
     {
      "t": "check",
      "key": "Menu.setCandidatesDelay",
      "id": "menu.setCandidatesDelay"
     },
     {
      "t": "sep"
     },
     {
      "t": "check",
      "key": "Menu.showSuggestionOrder",
      "id": "menu.showSuggestionOrder"
     },
     {
      "t": "check",
      "key": "Menu.showMaxValueReverse",
      "id": "menu.showMaxValueReverse"
     },
     {
      "t": "check",
      "key": "Menu.showWhiteSuggestWhite",
      "id": "menu.showWhiteSuggestWhite"
     },
     {
      "t": "sep"
     },
     {
      "t": "check",
      "key": "Menu.alwaysShowBlackWinrate",
      "id": "settings.black-winrate"
     },
     {
      "t": "check",
      "key": "Menu.showVariationOnMouse",
      "id": "menu.showVariationOnMouse"
     },
     {
      "t": "check",
      "key": "Menu.noRefreshOnMouse",
      "id": "menu.noRefreshOnMouse"
     },
     {
      "t": "item",
      "key": "Menu.setReplayInterval",
      "id": "menu.setReplayInterval"
     }
    ]
   },
   {
    "t": "submenu",
    "key": "Menu.nextMoveHint",
    "id": "menu.nextMoveHint",
    "items": [
     {
      "t": "check",
      "key": "Menu.nextMoveHintNone"
     },
     {
      "t": "check",
      "key": "Menu.nextMoveHintSimple"
     },
     {
      "t": "check",
      "key": "Menu.nextMoveHintInformation"
     },
     {
      "t": "item",
      "key": "Menu.minPlayoutsForNextMove",
      "id": "menu.minPlayoutsForNextMove",
      "suffix": "{display.nextMoveMinPlayouts})"
     }
    ]
   },
   {
    "t": "submenu",
    "key": "Menu.kataSettings",
    "items": [
     {
      "t": "submenu",
      "key": "Menu.kataScolreLead",
      "id": "menu.kataScolreLead",
      "items": [
       {
        "t": "check",
        "key": "Menu.leadWithKomi"
       },
       {
        "t": "check",
        "key": "Menu.leadJustScore"
       }
      ]
     },
     {
      "t": "submenu",
      "key": "Menu.kataEstimate",
      "id": "menu.kataEstimate",
      "items": [
       {
        "t": "check",
        "key": "Menu.kataEstimateClose",
        "id": "kataEstimate.Close"
       },
       {
        "t": "check",
        "key": "Menu.kataEstimateCloseView",
        "id": "kataEstimate.Hide"
       },
       {
        "t": "check",
        "key": "Menu.kataEstimateOnMainBoard",
        "id": "kataEstimate.Main"
       },
       {
        "t": "check",
        "key": "Menu.kataEstimateOnSubBoard",
        "id": "kataEstimate.Sub"
       },
       {
        "t": "check",
        "key": "Menu.kataEstimateOnBothBoard",
        "id": "kataEstimate.Both"
       },
       {
        "t": "check",
        "key": "Menu.kataEstimateSaveState",
        "id": "menu.kataEstimateSaveState"
       },
       {
        "t": "sep"
       },
       {
        "t": "check",
        "key": "Menu.kataEstimateByTransparentSmall",
        "id": "menu.kataEstimateByTransparentSmall"
       },
       {
        "t": "check",
        "key": "Menu.kataEstimateByTransparent",
        "id": "kataEstimate.Transparent"
       },
       {
        "t": "check",
        "key": "Menu.kataEstimateByTransparentNotOnLive",
        "id": "kataEstimate.TransparentNotOnLive"
       },
       {
        "t": "check",
        "key": "Menu.kataEstimateByBigSquare",
        "id": "kataEstimate.BigBelow"
       },
       {
        "t": "check",
        "key": "Menu.kataEstimateBySize",
        "id": "kataEstimate.BySize"
       },
       {
        "t": "submenu",
        "key": "Menu.kataEstimateInPureNet",
        "id": "menu.kataEstimateInPureNet",
        "items": [
         {
          "t": "check",
          "key": "Menu.kataEstimateByTransparentSmall",
          "id": "pureEstimate.Small"
         },
         {
          "t": "check",
          "key": "Menu.kataEstimateByTransparent",
          "id": "pureEstimate.Transparent"
         },
         {
          "t": "check",
          "key": "Menu.kataEstimateByTransparentNotOnLive",
          "id": "pureEstimate.TransparentNotOnLive"
         },
         {
          "t": "check",
          "key": "Menu.kataEstimateByBigSquare",
          "id": "pureEstimate.BigBelow"
         },
         {
          "t": "check",
          "key": "Menu.kataEstimateBySize",
          "id": "pureEstimate.BySize"
         }
        ]
       },
       {
        "t": "sep"
       },
       {
        "t": "check",
        "key": "Menu.useMovesOwnership",
        "id": "menu.useMovesOwnership"
       },
       {
        "t": "check",
        "key": "Menu.useKataEstimateShortcut",
        "id": "menu.useKataEstimateShortcut"
       }
      ]
     }
    ]
   },
   {
    "t": "sep"
   },
   {
    "t": "submenu",
    "key": "Menu.winrateGraphSettings",
    "items": [
     {
      "t": "submenu",
      "key": "Menu.showWinRateOrScoreLeadLine",
      "id": "menu.showWinRateOrScoreLeadLine",
      "items": [
       {
        "t": "check",
        "key": "Menu.showWinRateOrScoreLeadLine.winrate"
       },
       {
        "t": "check",
        "key": "Menu.showWinRateOrScoreLeadLine.scoreLead"
       },
       {
        "t": "check",
        "key": "Menu.showWinRateOrScoreLeadLine.both"
       }
      ]
     },
     {
      "t": "check",
      "key": "Menu.showWinrateGraphFill",
      "id": "menu.showWinrateGraphFill"
     },
     {
      "t": "check",
      "key": "Menu.showBlunderBar",
      "id": "menu.showBlunderBar"
     },
     {
      "t": "check",
      "key": "Menu.showMouseOverWinrateGraph",
      "id": "menu.showMouseOverWinrateGraph"
     },
     {
      "t": "item",
      "key": "Menu.initialMaxScoreLead",
      "id": "menu.initialMaxScoreLead"
     }
    ]
   },
   {
    "t": "submenu",
    "key": "Menu.subBoardSettings",
    "items": [
     {
      "t": "submenu",
      "key": "Menu.heatMapSettings",
      "id": "menu.heatMapSettings",
      "items": [
       {
        "t": "check",
        "key": "Menu.showHeat"
       },
       {
        "t": "check",
        "key": "Menu.showHeatAfterCalc"
       },
       {
        "t": "check",
        "key": "Menu.notShowHeat"
       }
      ]
     },
     {
      "t": "check",
      "key": "Menu.subBoardShowVar",
      "id": "menu.subBoardShowVar"
     },
     {
      "t": "check",
      "key": "Menu.subBoardShowRaw"
     }
    ]
   },
   {
    "t": "sep"
   },
   {
    "t": "check",
    "key": "Menu.showNameInBoard",
    "id": "menu.showNameInBoard"
   },
   {
    "t": "check",
    "key": "Menu.appendWinrateToComment",
    "id": "menu.appendWinrateToComment"
   },
   {
    "t": "sep"
   },
   {
    "t": "submenu",
    "key": "Menu.appearanceTheme",
    "items": [
     {
      "t": "submenu",
      "key": "Menu.boardStyle",
      "id": "menu.boardStyleMenu",
      "items": [
       {
        "t": "check",
        "key": "Menu.boardStyleJapanese"
       },
       {
        "t": "check",
        "key": "Menu.boardStyleChineseClassic"
       }
      ]
     },
     {
      "t": "submenu",
      "key": "Menu.appearanceMode",
      "items": [
       {
        "t": "check",
        "key": "Menu.appearanceModeSystem",
        "id": "menu.appearanceModeSystem"
       },
       {
        "t": "check",
        "key": "Menu.appearanceModeLight",
        "id": "menu.appearanceModeLight"
       },
       {
        "t": "check",
        "key": "Menu.appearanceModeDark",
        "id": "menu.appearanceModeDark"
       }
      ]
     },
     {
      "t": "sep"
     },
     {
      "t": "item",
      "key": "Menu.setCustomBoardBackground",
      "id": "menu.setCustomBoard"
     },
     {
      "t": "item",
      "key": "Menu.clearCustomBoardBackground",
      "id": "menu.clearCustomBoard"
     }
    ]
   },
   {
    "t": "sep"
   },
   {
    "t": "item",
    "key": "Menu.makeAutoPlay",
    "id": "menu.makeAutoPlay"
   }
  ]
 },
 {
  "key": "Menu.window",
  "items": [
   {
    "t": "submenu",
    "key": "Menu.panel",
    "items": [
     {
      "t": "check",
      "key": "Menu.subBoard",
      "id": "menu.subboard"
     },
     {
      "t": "check",
      "key": "Menu.winrateGraph",
      "id": "menu.winrateGraph"
     },
     {
      "t": "check",
      "key": "Menu.commitPane",
      "id": "menu.commitPane"
     },
     {
      "t": "check",
      "key": "Menu.variationPane",
      "id": "menu.variationPane"
     },
     {
      "t": "submenu",
      "key": "Menu.variationPaneSettings",
      "items": [
       {
        "t": "check",
        "key": "Menu.showScrollVariation",
        "id": "menu.showScrollVariation"
       },
       {
        "t": "item",
        "key": "Menu.maxTreeWidth",
        "id": "menu.maxTreeWidth"
       },
       {
        "t": "check",
        "key": "Menu.ignoreOutOfWidth",
        "id": "menu.ignoreOutOfWidth"
       }
      ]
     },
     {
      "t": "check",
      "key": "Menu.listPane",
      "id": "menu.listPane"
     },
     {
      "t": "check",
      "key": "Menu.informationPane",
      "id": "menu.informationPane"
     },
     {
      "t": "check",
      "key": "Menu.statusPanel",
      "id": "menu.statusPanel"
     },
     {
      "t": "check",
      "key": "Menu.ctrlPanel",
      "id": "menu.ctrlPanel"
     },
     {
      "t": "item",
      "key": "Menu.visualizedPanelSettings",
      "id": "menu.visualizedPanelSettings"
     },
     {
      "t": "sep"
     },
     {
      "t": "check",
      "key": "Menu.independentMainBoard",
      "id": "menu.independentMainBoard"
     },
     {
      "t": "check",
      "key": "Menu.independentMainBoard2",
      "id": "menu.independentMainBoard2"
     },
     {
      "t": "check",
      "key": "Menu.independentSubBoard",
      "id": "menu.independentSubBoard"
     },
     {
      "t": "check",
      "key": "Menu.hawkEye",
      "id": "analysis.bad-moves"
     },
     {
      "t": "check",
      "key": "Menu.SuggestionList",
      "id": "menu.SuggestionList"
     },
     {
      "t": "item",
      "key": "Menu.editPanelLayout",
      "id": "menu.editPanelLayout"
     },
     {
      "t": "item",
      "key": "Menu.restoreDefaultPanelSizes",
      "id": "menu.restoreDefaultPanelSizes"
     }
    ]
   },
   {
    "t": "submenu",
    "key": "Menu.toolbar",
    "items": [
     {
      "t": "submenu",
      "key": "Menu.topToolBar",
      "id": "menu.topToolBar",
      "items": [
       {
        "t": "check",
        "key": "Menu.topToolBarSeparated",
        "id": "menu.topToolBar.separated"
       },
       {
        "t": "check",
        "key": "Menu.topToolBarCombined",
        "id": "menu.topToolBar.combined"
       },
       {
        "t": "check",
        "key": "Menu.inVisible",
        "id": "menu.topToolBar.invisible"
       },
       {
        "t": "sep"
       },
       {
        "t": "check",
        "key": "Menu.autoWrap",
        "id": "menu.autoWrap"
       },
       {
        "t": "submenu",
        "key": "Menu.customToolbar",
        "id": "menu.customTopToolBar",
        "items": [
         {
          "t": "check",
          "key": "Menu.showDoubleMenuBtn",
          "id": "menu.showDoubleMenuBtn"
         },
         {
          "t": "check",
          "key": "Menu.showBasicBtn",
          "id": "menu.showBasicBtn"
         },
         {
          "t": "check",
          "key": "Menu.playMoveTools",
          "id": "menu.playMoveTools"
         },
         {
          "t": "check",
          "key": "Menu.allowAvoidTools",
          "id": "menu.allowAvoidTools"
         },
         {
          "t": "check",
          "key": "Menu.showGameController",
          "id": "menu.showGameController"
         },
         {
          "t": "check",
          "key": "Menu.aiCoach",
          "id": "menu.showAiCoachButton"
         },
         {
          "t": "check",
          "key": "Menu.aiCommentary",
          "id": "menu.showCommentaryButton"
         },
         {
          "t": "check",
          "key": "GameInfoDialog.komi",
          "id": "menu.showKomi"
         },
         {
          "t": "check",
          "key": "Menu.lblPDA",
          "id": "menu.showPDAInMenu"
         },
         {
          "t": "check",
          "key": "Menu.lblWRN",
          "id": "menu.showWRNInMenu"
         },
         {
          "t": "check",
          "key": "Menu.showTimeLimitController",
          "id": "menu.showTimeLimitController"
         },
         {
          "t": "check",
          "key": "Menu.showPlayoutLimitController",
          "id": "menu.showPlayoutLimitController"
         },
         {
          "t": "check",
          "key": "Menu.showSuggestionLimit",
          "id": "menu.showSuggestionLimit"
         },
         {
          "t": "check",
          "key": "Menu.showAnalyzeController",
          "id": "menu.showAnalyzeController"
         },
         {
          "t": "check",
          "key": "Menu.showCandidateController",
          "id": "menu.showCandidateController"
         },
         {
          "t": "check",
          "key": "Menu.showCandidateInfoController",
          "id": "menu.showCandidateInfoController"
         },
         {
          "t": "check",
          "key": "OnlineKifu.title",
          "id": "menu.showOnlineKifuButton"
         },
         {
          "t": "check",
          "key": "Menu.playerStrengthEstimateButton",
          "id": "menu.showStrengthButton"
         },
         {
          "t": "check",
          "key": "Menu.engineSettingsButton",
          "id": "menu.showAutoSetupButton"
         },
         {
          "t": "check",
          "key": "Menu.showRuleMenu",
          "id": "menu.showRuleMenu"
         },
         {
          "t": "check",
          "key": "Menu.showTsumeGoMenu",
          "id": "menu.showTsumeGoMenu"
         },
         {
          "t": "check",
          "key": "Menu.showParamMenu",
          "id": "menu.showParamMenu"
         },
         {
          "t": "check",
          "key": "Menu.showGobanMenu",
          "id": "menu.showGobanMenu"
         },
         {
          "t": "check",
          "key": "Menu.showSaveLoadMenu",
          "id": "menu.showSaveLoadMenu"
         }
        ]
       }
      ]
     },
     {
      "t": "submenu",
      "key": "Menu.bottomToolBar",
      "id": "menu.bottomToolBar",
      "items": [
       {
        "t": "check",
        "key": "Menu.visible",
        "id": "menu.bottomToolBar.visible"
       },
       {
        "t": "check",
        "key": "Menu.inVisible",
        "id": "menu.bottomToolBar.invisible"
       },
       {
        "t": "sep"
       },
       {
        "t": "submenu",
        "key": "Menu.customToolbar",
        "id": "menu.customToolbarItem",
        "items": [
         {
          "t": "check",
          "key": "BottomToolbar.liveButton",
          "id": "menu.customToolbar.liveButton"
         },
         {
          "t": "check",
          "key": "BottomToolbar.kataEstimate",
          "id": "menu.customToolbar.kataEstimate"
         },
         {
          "t": "check",
          "key": "BottomToolbar.batchOpen",
          "id": "menu.customToolbar.batchOpen"
         },
         {
          "t": "check",
          "key": "Menu.remoteCompute",
          "id": "menu.customToolbar.remoteCompute"
         },
         {
          "t": "check",
          "key": "BottomToolbar.downloadWeight",
          "id": "menu.customToolbar.downloadWeight"
         },
         {
          "t": "check",
          "key": "BottomToolbar.openfile",
          "id": "menu.customToolbar.openfile"
         },
         {
          "t": "check",
          "key": "BottomToolbar.savefile",
          "id": "menu.customToolbar.savefile"
         },
         {
          "t": "check",
          "key": "BottomToolbar.finalScore",
          "id": "menu.customToolbar.finalScore"
         },
         {
          "t": "check",
          "key": "BottomToolbar.heatMap",
          "id": "menu.customToolbar.heatMap"
         },
         {
          "t": "check",
          "key": "BottomToolbar.badMoves",
          "id": "menu.customToolbar.badMoves"
         },
         {
          "t": "check",
          "key": "BottomToolbar.analyzeList",
          "id": "menu.customToolbar.analyzeList"
         },
         {
          "t": "check",
          "key": "BottomToolbar.refresh",
          "id": "menu.customToolbar.refresh"
         },
         {
          "t": "check",
          "key": "BottomToolbar.analyse",
          "id": "menu.customToolbar.analyse"
         },
         {
          "t": "check",
          "key": "BottomToolbar.tryPlay",
          "id": "menu.customToolbar.tryPlay"
         },
         {
          "t": "check",
          "key": "BottomToolbar.setMain",
          "id": "menu.customToolbar.setMain"
         },
         {
          "t": "check",
          "key": "BottomToolbar.backMain",
          "id": "menu.customToolbar.backMain"
         },
         {
          "t": "check",
          "key": "BottomToolbar.clearButton",
          "id": "menu.customToolbar.clearButton"
         },
         {
          "t": "check",
          "key": "BottomToolbar.deleteMove",
          "id": "menu.customToolbar.deleteMove"
         },
         {
          "t": "check",
          "key": "BottomToolbar.moveRank",
          "id": "menu.customToolbar.moveRank"
         },
         {
          "t": "check",
          "key": "BottomToolbar.move",
          "id": "menu.customToolbar.move"
         },
         {
          "t": "check",
          "key": "BottomToolbar.coords",
          "id": "menu.customToolbar.coords"
         },
         {
          "t": "check",
          "key": "BottomToolbar.autoPlay",
          "id": "menu.customToolbar.autoPlay"
         }
        ]
       }
      ]
     }
    ]
   },
   {
    "t": "sep"
   },
   {
    "t": "submenu",
    "key": "Menu.layouts",
    "id": "menu.layoutModeMenu",
    "items": [
     {
      "t": "radio",
      "key": "Menu.defaultView",
      "id": "menu.defaultView"
     },
     {
      "t": "radio",
      "key": "Menu.classicView",
      "id": "menu.classicView"
     },
     {
      "t": "radio",
      "key": "Menu.minView",
      "id": "menu.minView"
     },
     {
      "t": "radio",
      "key": "Menu.extraMode3",
      "id": "menu.extraMode3"
     },
     {
      "t": "radio",
      "key": "Menu.extraMode1",
      "id": "menu.extraMode1"
     },
     {
      "t": "radio",
      "key": "Menu.extraMode2",
      "id": "menu.extraMode2"
     },
     {
      "t": "radio",
      "key": "Menu.indepBothBoard",
      "id": "menu.indepBothBoard"
     },
     {
      "t": "sep"
     },
     {
      "t": "dynamic",
      "key": "layouts.custom",
      "id": "menu.customLayouts"
     },
     {
      "t": "sep"
     },
     {
      "t": "item",
      "key": "Menu.restoreLayout",
      "id": "menu.restoreLayout"
     },
     {
      "t": "item",
      "key": "Menu.saveLayoutAs",
      "id": "menu.saveLayoutAs"
     },
     {
      "t": "item",
      "key": "Menu.editPanelLayout",
      "id": "menu.editPanelLayout"
     },
     {
      "t": "item",
      "key": "Menu.layoutSettings",
      "id": "menu.layoutSettings"
     }
    ]
   },
   {
    "t": "submenu",
    "key": "Menu.independentBoardMode",
    "id": "menu.independentBoardMode",
    "items": [
     {
      "t": "item",
      "key": "Menu.indepMainBoard"
     },
     {
      "t": "item",
      "key": "Menu.indepSubBoard"
     },
     {
      "t": "item",
      "key": "Menu.indepExtraBoard"
     }
    ]
   },
   {
    "t": "sep"
   },
   {
    "t": "check",
    "key": "Menu.largeSubBoard",
    "id": "menu.largeSubBoard"
   },
   {
    "t": "check",
    "key": "Menu.largeWinrateGraph",
    "id": "menu.largeWinrateGraph"
   },
   {
    "t": "check",
    "key": "Menu.showCommentConrolPane",
    "id": "menu.showCommentConrolPane"
   },
   {
    "t": "submenu",
    "key": "Menu.mainBoardPos",
    "id": "menu.mainBoardPos",
    "items": [
     {
      "t": "item",
      "key": "Menu.leftMove"
     },
     {
      "t": "item",
      "key": "Menu.rightMove"
     }
    ]
   },
   {
    "t": "sep"
   },
   {
    "t": "item",
    "key": "Menu.bigWinrateWindow",
    "id": "menu.bigWinrateWindow"
   },
   {
    "t": "check",
    "key": "Menu.alwaysOnTop",
    "id": "menu.alwaysOnTop"
   },
   {
    "t": "sep"
   },
   {
    "t": "item",
    "key": "Menu.deletePersistFile",
    "id": "menu.deletePersistFile"
   }
  ]
 },
 {
  "key": "Menu.game",
  "items": [
   {
    "t": "submenu",
    "key": "Menu.newGame",
    "items": [
     {
      "t": "item",
      "key": "Menu.newGenmoveGame",
      "id": "menu.newGenmoveGame"
     },
     {
      "t": "item",
      "key": "Menu.newAnalyzeModeGame",
      "id": "menu.newAnalyzeModeGame"
     },
     {
      "t": "item",
      "key": "Menu.newEngineGame",
      "id": "menu.newEngineGame"
     },
     {
      "t": "item",
      "key": "Menu.newHumanSlGame",
      "id": "menu.newHumanSlGame"
     }
    ]
   },
   {
    "t": "submenu",
    "key": "Menu.continueGameAgainstAi",
    "id": "menu.continueGameAgainstAi",
    "items": [
     {
      "t": "item",
      "key": "Menu.continueGenmoveGameAsWhite"
     },
     {
      "t": "item",
      "key": "Menu.continueGenmoveGameAsBlack"
     },
     {
      "t": "item",
      "key": "Menu.continueAnalyzeGameAsWhite"
     },
     {
      "t": "item",
      "key": "Menu.continueAnalyzeGameAsBlack"
     }
    ]
   },
   {
    "t": "check",
    "key": "Menu.scoreGame",
    "id": "menu.scoreGame"
   },
   {
    "t": "sep"
   },
   {
    "t": "item",
    "key": "Menu.setInfo",
    "id": "game.komi"
   },
   {
    "t": "item",
    "key": "Menu.setBoard",
    "id": "menu.setBoard"
   },
   {
    "t": "item",
    "key": "Menu.setAiTime",
    "id": "menu.setAiTime"
   },
   {
    "t": "sep"
   },
   {
    "t": "item",
    "key": "Menu.breakGame",
    "id": "game.stop-human"
   },
   {
    "t": "item",
    "key": "Menu.breakEngineGame",
    "id": "menu.breakEngineGame"
   },
   {
    "t": "item",
    "key": "Menu.pauseEngineGame",
    "id": "menu.pauseEngineGame"
   },
   {
    "t": "item",
    "key": "EngineGameParameters.entry",
    "id": "menu.engineGameParameters"
   },
   {
    "t": "item",
    "key": "Menu.changeEngineGameNumbers",
    "id": "menu.changeEngineGameNumbers"
   },
   {
    "t": "item",
    "key": "Menu.intervention",
    "id": "menu.intervention"
   },
   {
    "t": "sep"
   },
   {
    "t": "item",
    "key": "Menu.playBestMove",
    "id": "menu.playBestMove"
   },
   {
    "t": "item",
    "key": "Menu.playPassMove",
    "id": "menu.playPassMove"
   },
   {
    "t": "item",
    "key": "Menu.game.continueLadder",
    "id": "menu.continueLadder"
   }
  ]
 },
 {
  "key": "Menu.analyze",
  "items": [
   {
    "t": "item",
    "key": "Menu.togglePonder",
    "id": "analysis.toggle"
   },
   {
    "t": "item",
    "key": "Menu.aiCommentary",
    "id": "analysis.commentary"
   },
   {
    "t": "sep"
   },
   {
    "t": "item",
    "key": "Menu.hawkEye",
    "id": "analysis.bad-moves"
   },
   {
    "t": "item",
    "key": "Menu.tsumeGo",
    "id": "game.tsumego"
   },
   {
    "t": "item",
    "key": "Menu.localStudy",
    "id": "game.local-study"
   },
   {
    "t": "item",
    "key": "Menu.captureTsumeGo",
    "id": "menu.captureTsumeGo"
   },
   {
    "t": "item",
    "key": "Menu.openTsumegoImage",
    "id": "menu.openTsumegoImage"
   },
   {
    "t": "item",
    "key": "Menu.pasteTsumegoImage",
    "id": "menu.pasteTsumegoImage"
   },
   {
    "t": "item",
    "key": "Menu.previousTsumego",
    "id": "menu.previousTsumego"
   },
   {
    "t": "sep"
   },
   {
    "t": "item",
    "key": "Menu.autoAnalyze",
    "id": "auto-analysis"
   },
   {
    "t": "item",
    "key": "Menu.batchAnalyze",
    "id": "batch-analysis"
   },
   {
    "t": "item",
    "key": "Menu.batchAnalysisMode",
    "id": "batch-deep-analysis"
   },
   {
    "t": "sep"
   },
   {
    "t": "item",
    "key": "Menu.stopAutoAnalyze",
    "id": "stop-analysis"
   },
   {
    "t": "item",
    "key": "Menu.batchAnalyzeTable",
    "id": "batch-progress"
   },
   {
    "t": "sep"
   },
   {
    "t": "item",
    "key": "Menu.wholeGameDeepAnalysis",
    "id": "whole-game-deep-analysis"
   },
   {
    "t": "sep"
   },
   {
    "t": "item",
    "key": "Menu.flashAnalyzeAllGame",
    "id": "whole-game-lightning-overview"
   },
   {
    "t": "item",
    "key": "Menu.flashAnalyzePartGame",
    "id": "partial-lightning-analysis"
   },
   {
    "t": "item",
    "key": "Menu.flashAnalyzeAllBranches",
    "id": "all-branches-lightning-analysis"
   },
   {
    "t": "item",
    "key": "Menu.flashAnalyzeSettings",
    "id": "lightning-analysis-settings"
   },
   {
    "t": "item",
    "key": "Menu.playerStrengthEstimate",
    "id": "menu.playerStrengthEstimate"
   },
   {
    "t": "sep"
   },
   {
    "t": "item",
    "key": "Menu.showHeatmap",
    "id": "menu.showHeatmap"
   },
   {
    "t": "check",
    "key": "Menu.showPolicy",
    "id": "menu.showPolicy"
   },
   {
    "t": "sep"
   },
   {
    "t": "item",
    "key": "Menu.clearAllLizzieCache",
    "id": "menu.clearAllLizzieCache"
   },
   {
    "t": "item",
    "key": "Menu.clearThisLizzieCache",
    "id": "menu.clearThisLizzieCache"
   },
   {
    "t": "item",
    "key": "Menu.clearAllLizzieBestmoves",
    "id": "menu.clearAllLizzieBestmoves"
   },
   {
    "t": "item",
    "key": "Menu.clearThisLizzieBestmoves",
    "id": "menu.clearThisLizzieBestmoves"
   }
  ]
 },
 {
  "key": "Menu.edit",
  "items": [
   {
    "t": "item",
    "key": "Menu.addBlack",
    "id": "menu.addBlack"
   },
   {
    "t": "item",
    "key": "Menu.addWhite",
    "id": "menu.addWhite"
   },
   {
    "t": "item",
    "key": "Menu.alternatelyMoves",
    "id": "menu.alternatelyMoves"
   },
   {
    "t": "submenu",
    "key": "Menu.startingPositionSetup",
    "items": [
     {
      "t": "check",
      "key": "Menu.setupModeToggle",
      "id": "menu.setupModeToggle"
     },
     {
      "t": "radio",
      "key": "Menu.setupToolBlack",
      "id": "menu.setupToolBlack"
     },
     {
      "t": "radio",
      "key": "Menu.setupToolWhite",
      "id": "menu.setupToolWhite"
     },
     {
      "t": "radio",
      "key": "Menu.setupToolErase",
      "id": "menu.setupToolErase"
     },
     {
      "t": "sep"
     },
     {
      "t": "item",
      "key": "Menu.setupClearAll",
      "id": "menu.setupClearAll"
     },
     {
      "t": "sep"
     },
     {
      "t": "item",
      "key": "Menu.setupBlackToPlay",
      "id": "menu.setupBlackToPlay"
     },
     {
      "t": "item",
      "key": "Menu.setupWhiteToPlay",
      "id": "menu.setupWhiteToPlay"
     },
     {
      "t": "sep"
     },
     {
      "t": "item",
      "key": "Menu.convertCurrentPositionToStartingPosition",
      "id": "menu.convertCurrentPosition"
     }
    ]
   },
   {
    "t": "check",
    "key": "Menu.allowDoubleClick",
    "id": "menu.allowDoubleClick"
   },
   {
    "t": "check",
    "key": "Menu.allowDrag",
    "id": "menu.allowDrag"
   },
   {
    "t": "check",
    "key": "Menu.allowClickReview",
    "id": "menu.allowClickReview"
   },
   {
    "t": "sep"
   },
   {
    "t": "check",
    "key": "Menu.insertBlack",
    "id": "menu.insertBlack"
   },
   {
    "t": "check",
    "key": "Menu.insertWhite",
    "id": "menu.insertWhite"
   },
   {
    "t": "sep"
   },
   {
    "t": "item",
    "key": "Menu.clearBoard",
    "id": "menu.clearBoard"
   },
   {
    "t": "item",
    "key": "Menu.backToMainBranch",
    "id": "menu.backToMainBranch"
   },
   {
    "t": "item",
    "key": "Menu.setAsMain",
    "id": "menu.setAsMain"
   },
   {
    "t": "sep"
   },
   {
    "t": "item",
    "key": "Menu.jumpToFirst",
    "id": "menu.jumpToFirst"
   },
   {
    "t": "item",
    "key": "Menu.jumpToLast",
    "id": "menu.jumpToLast"
   },
   {
    "t": "item",
    "key": "Menu.jumpToLeft",
    "id": "menu.jumpToLeft"
   },
   {
    "t": "item",
    "key": "Menu.jumpToRight",
    "id": "menu.jumpToRight"
   },
   {
    "t": "sep"
   },
   {
    "t": "item",
    "key": "Menu.delete",
    "id": "menu.delete"
   },
   {
    "t": "item",
    "key": "Menu.deleteBranch",
    "id": "menu.deleteBranch"
   },
   {
    "t": "item",
    "key": "Menu.undoDelete",
    "id": "menu.undoDelete"
   },
   {
    "t": "item",
    "key": "Menu.redoDelete",
    "id": "menu.redoDelete"
   },
   {
    "t": "sep"
   },
   {
    "t": "item",
    "key": "Menu.exchange",
    "id": "menu.exchange"
   },
   {
    "t": "item",
    "key": "Menu.spinRight",
    "id": "menu.spinRight"
   },
   {
    "t": "item",
    "key": "Menu.spinLeft",
    "id": "menu.spinLeft"
   },
   {
    "t": "item",
    "key": "Menu.mirrorVertical",
    "id": "menu.mirrorVertical"
   },
   {
    "t": "item",
    "key": "Menu.mirrorHorizon",
    "id": "menu.mirrorHorizon"
   }
  ]
 },
 {
  "key": "Menu.sync",
  "items": [
   {
    "t": "item",
    "key": "Menu.yikeLive",
    "id": "menu.yikeLive"
   },
   {
    "t": "item",
    "key": "Menu.yikeLiveWeb",
    "id": "menu.yikeLiveWeb"
   },
   {
    "t": "item",
    "key": "Menu.yikeRoom",
    "id": "menu.yikeRoom"
   },
   {
    "t": "item",
    "key": "Fox.title"
   },
   {
    "t": "item",
    "key": "Menu.foxKifu",
    "id": "menu.foxKifu"
   },
   {
    "t": "item",
    "key": "Menu.tencentKifu",
    "id": "menu.tencentKifu"
   },
   {
    "t": "item",
    "key": "Menu.ogsKifu",
    "id": "menu.ogsKifu"
   },
   {
    "t": "item",
    "key": "Menu.readBoardJava",
    "id": "menu.readBoardJava",
    "when": "readBoardJava"
   },
   {
    "t": "item",
    "key": "Menu.readBoard",
    "id": "sync.board",
    "when": "readBoard"
   },
   {
    "t": "sep"
   },
   {
    "t": "submenu",
    "key": "Menu.webBoard",
    "items": [
     {
      "t": "item",
      "key": "Menu.webBoardStart",
      "id": "menu.webBoardToggle"
     },
     {
      "t": "item",
      "key": "Menu.webBoardCopyUrl",
      "id": "menu.webBoardCopyUrl"
     },
     {
      "t": "item",
      "key": "Menu.webBoardForceExitTrial",
      "id": "sync.exit-web-trial"
     }
    ]
   },
   {
    "t": "sep"
   },
   {
    "t": "check",
    "key": "Menu.EnableEnterYikeGame",
    "id": "menu.EnableEnterYikeGame"
   },
   {
    "t": "check",
    "key": "Menu.alwaysGoToLastMove",
    "id": "menu.alwaysGoToLastMove"
   },
   {
    "t": "submenu",
    "key": "Menu.readBoardSettings",
    "id": "sync.settings",
    "items": [
     {
      "t": "check",
      "key": "Menu.alwaysKeepBoardStatSync",
      "id": "menu.alwaysKeepBoardStatSync"
     },
     {
      "t": "check",
      "key": "Menu.readBoardGetFocus",
      "id": "menu.readBoardGetFocus"
     }
    ]
   }
  ]
 },
 {
  "key": "Menu.help",
  "items": [
   {
    "t": "item",
    "key": "Menu.diagnosticsAndLogs",
    "id": "menu.diagnosticsAndLogs"
   },
   {
    "t": "item",
    "key": "Menu.stopFullTrace",
    "id": "menu.stopFullTrace"
   },
   {
    "t": "sep"
   },
   {
    "t": "item",
    "key": "Menu.about",
    "id": "menu.about"
   },
   {
    "t": "item",
    "key": "Menu.checkUpdate",
    "id": "menu.checkUpdate"
   },
   {
    "t": "sep"
   },
   // Product entry (no Java counterpart): import of LizzieYzy Next settings, next to the other
   // user-data operation of this menu.
   {
    "t": "item",
    "key": "product.javaImport",
    "id": "product.javaImport"
   },
   {
    "t": "item",
    "key": "Menu.clearAllPersonalData",
    "id": "menu.clearUserData"
   }
  ]
 },
 {
  "key": "Menu.quickLinks",
  "items": [
   {
    "t": "dynamic",
    "key": "quickLinks.programs",
    "id": "tools.quick-start",
    "when": "quickLinks"
   },
   {
    "t": "item",
    "key": "Menu.editProgram",
    "when": "quickLinks"
   }
  ],
  "when": "quickLinks"
 },
 {
  "key": "Menu.settings",
  "items": [
   {
    "t": "item",
    "key": "Menu.comprehensiveSettings",
    "id": "settings.general"
   },
   {
    "t": "item",
    "key": "Menu.theme",
    "id": "menu.theme"
   },
   {
    "t": "item",
    "key": "Menu.initSettings",
    "id": "menu.initSettings"
   },
   {
    "t": "sep"
   },
   {
    "t": "submenu",
    "key": "menu.language",
    "id": "menu.language",
    "items": [
     {
      "t": "check",
      "key": "menu.language.default"
     },
     {
      "t": "check",
      "key": "简体中文"
     },
     {
      "t": "check",
      "key": "繁體中文"
     },
     {
      "t": "check",
      "key": "English"
     },
     {
      "t": "check",
      "key": "日本語"
     },
     {
      "t": "check",
      "key": "한국어"
     },
     {
      "t": "check",
      "key": "ไทย"
     }
    ]
   },
   {
    "t": "submenu",
    "key": "menu.frameFontSize",
    "id": "menu.frameFontSize",
    "items": [
     {
      "t": "check",
      "key": "menu.frameFontSizeSmall"
     },
     {
      "t": "check",
      "key": "menu.frameFontSizeMiddle"
     },
     {
      "t": "check",
      "key": "menu.frameFontSizeBig"
     },
     {
      "t": "check",
      "key": "menu.frameFontSizeOther"
     }
    ]
   },
   {
    "t": "sep"
   },
   {
    "t": "check",
    "key": "Menu.playSound",
    "id": "menu.playSound"
   },
   {
    "t": "check",
    "key": "Menu.notPlaySoundInSync",
    "id": "menu.notPlaySoundInSync"
   },
   {
    "t": "check",
    "key": "Menu.showNewBoardConfirmDialog",
    "id": "menu.showNewBoardConfirmDialog"
   },
   {
    "t": "check",
    "key": "Menu.showReplaceFileConfirmDialog",
    "id": "menu.showReplaceFileConfirmDialog"
   },
   {
    "t": "check",
    "key": "Menu.showPonderLimitTips",
    "id": "menu.showPonderLimitTips"
   },
   {
    "t": "sep"
   },
   {
    "t": "check",
    "key": "Menu.showContribute",
    "id": "menu.showContribute"
   }
  ]
 },
 {
  "key": "Menu.noEngine",
  "items": [
   {
    "t": "dynamic",
    "key": "engine.list",
    "id": "engine.select"
   },
   {
    "t": "sep"
   },
   {
    "t": "item",
    "key": "Menu.restartCurrentEngine",
    "id": "menu.restartCurrentEngine"
   },
   {
    "t": "submenu",
    "key": "Menu.shutdownEngine",
    "items": [
     {
      "t": "item",
      "key": "Menu.shutdownCurrentEngine",
      "id": "menu.shutdownCurrentEngine"
     },
     {
      "t": "item",
      "key": "Menu.shutdownOtherEngine",
      "id": "menu.shutdownOtherEngine"
     },
     {
      "t": "item",
      "key": "Menu.shutdownAllEngine",
      "id": "menu.shutdownAllEngine"
     }
    ]
   },
   {
    "t": "sep"
   },
   {
    "t": "item",
    "key": "Menu.engineRules",
    "id": "engine.rules"
   },
   {
    "t": "item",
    "key": "Menu.engineParameters",
    "id": "engine.parameters"
   },
   {
    "t": "check",
    "key": "Menu.gtpPanel",
    "id": "menu.gtpPanel"
   },
   {
    "t": "sep"
   },
   {
    "t": "item",
    "key": "Menu.engineSettings",
    "id": "engine.configuration"
   },
   {
    "t": "sep"
   },
   {
    "t": "submenu",
    "key": "Menu.contributeMenu",
    "when": "contribute",
    "items": [
     {
      "t": "item",
      "key": "Menu.kataGoDistributedTraining",
      "id": "menu.kataGoDistributedTraining"
     },
     {
      "t": "item",
      "key": "Menu.kataGoTrainingSettings",
      "id": "menu.kataGoTrainingSettings"
     },
     {
      "t": "item",
      "key": "Menu.kataGoOfficialWebsite",
      "id": "menu.kataGoOfficialWebsite"
     }
    ]
   }
  ]
 },
 {
  "key": "Menu.noEngine",
  "items": [
   {
    "t": "dynamic",
    "key": "engine.list",
    "id": "engine.select-secondary"
   },
   {
    "t": "sep"
   },
   {
    "t": "item",
    "key": "Menu.restartCurrentEngine",
    "id": "menu.restartCurrentEngine2"
   },
   {
    "t": "item",
    "key": "Menu.shutdownCurrentEngine",
    "id": "menu.shutdownCurrentEngine2"
   }
  ],
  "when": "doubleEngine"
 },
 {
  "key": "Menu.aiCoach",
  "items": [
   {
    "t": "item",
    "key": "Menu.aiCoach",
    "id": "game.ai-coach"
   }
  ]
 },
 {
  "key": "Menu.aiCommentary",
  "items": [
   {
    "t": "item",
    "key": "Menu.aiCommentary",
    "id": "analysis.commentary"
   }
  ]
 }
];

/** 文件 > 新建's items (editing/newRecord.ts NEW_RECORD_ITEMS, then 其他棋盘大小…), also the list of
 *  the toolbar's 新建 arrow. */
export const NEW_RECORD_MENU: MenuNode[] = JAVA_MENUS[0].items.flatMap((node) => (node.t === "submenu" && node.id === "files.new" ? (node.items ?? []) : []));
