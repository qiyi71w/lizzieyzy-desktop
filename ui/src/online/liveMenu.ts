// The bottom toolbar's 同步 popup (`yike`, BottomToolbar.java:1182-1273). Entries other features
// own resolve through the catalog like the menu bar's. 棋盘同步工具(简易版)
// (BottomToolbar.syncBoardJava) follows wimi321/lizzieyzy-next
// f718484e95d803247ea9a15b14e36de83595fa66 (BottomToolbar.java:1143-1152, before 棋盘同步工具);
// the two show as the platform's tool (readboard/tool.ts).
import type { MenuNode } from "../chrome/javaMenus.ts";

export const LIVE_MENU: MenuNode[] = [
  { t: "item", key: "BottomToolbar.yikeLive", id: "menu.yikeLive" },
  { t: "item", key: "Menu.yikeLiveWeb", id: "menu.yikeLiveWeb" },
  { t: "item", key: "BottomToolbar.yikeRoom", id: "menu.yikeRoom" },
  { t: "item", key: "Menu.foxKifu", id: "menu.foxKifu" },
  { t: "item", key: "BottomToolbar.syncBoardJava", id: "menu.readBoardJava", when: "readBoardJava" },
  { t: "item", key: "BottomToolbar.syncBoard", id: "sync.board", when: "readBoard" },
  { t: "item", key: "Menu.webBoardStart", id: "menu.webBoardToggle" },
  { t: "item", key: "Menu.webBoardForceExitTrial", id: "sync.exit-web-trial" },
];
