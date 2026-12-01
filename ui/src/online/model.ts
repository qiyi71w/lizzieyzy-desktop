// The 在线棋谱 window (label `online-kifu`, online.html) and the relays between the main window and
// its 链接 and 弈客直播 tabs, and the 弈客 web window's toolbar. The main window owns the only
// workbench subscription: it sends each tab its part of every view and turns the tabs' and the
// toolbar's input into commands and window calls. The 弈客 web window's toolbar is the local
// webview `yike-bar` (yikebrowser.html) above the remote 弈客 page.
import type { Language, LiveCategory, LiveListView, OnlineStatusView } from "../contract/generated";

export const ONLINE_LABEL = "online-kifu";
/** The window's tabs in their order. */
export const ONLINE_TABS = ["link", "live", "fox", "tencent", "ogs"] as const;
export type OnlineTab = (typeof ONLINE_TABS)[number];
/** An entry's request to the platform (`open_online_kifu`), which hands it to the window as
 *  ONLINE_TAB_EVENT, or as `online_kifu_request`'s answer once the window has just loaded. */
export interface OnlineRequest {
  tab: OnlineTab;
  language: Language;
  /** The window's title in `language`, which the system shows before the page has loaded. */
  title: string;
}
/** platform → window: OnlineRequest. */
export const ONLINE_TAB_EVENT = "online-kifu-tab";
/** window → main: the window's own report (OnlineWindowReport). */
export const ONLINE_REPORT_EVENT = "online-kifu-report";

/** A control as the acceptance probe reports it, with its client-area centre so automation
 *  clicks the real control. */
export interface ReportTarget {
  key: string;
  text: string;
  enabled: boolean;
  x: number;
  y: number;
}

/** What the acceptance probe reports for the window itself: the tab shown, the tabs and the window
 *  bar's controls, the title and what of them is cut off. */
export interface OnlineWindowReport {
  tab: OnlineTab;
  title: string;
  tabs: ReportTarget[];
  bar: ReportTarget[];
  focus: string;
  clipped: string[];
}

/** main → 链接: LinkPayload. */
export const LINK_DATA_EVENT = "online-link-data";
/** 链接 → main: LinkInput. */
export const LINK_INPUT_EVENT = "online-link-input";

export interface LinkPayload {
  language: Language;
  /** The latest opening by 打开在线链接 (Q): its number and the clipboard's text, which replaces the
   *  link (LizzieFrame.openOnlineDialog). */
  fill: { id: number; url: string };
  /** How many links followed from this tab were rejected (the core's dialog_error); a newer one
   *  marks the link 无效的链接. */
  rejected: number;
}

/** What the acceptance probe reports for 链接. */
export interface LinkReport {
  url: string;
  refresh: string;
  /** 无效的链接 shows. */
  error: boolean;
  focus: string;
  clipped: string[];
  targets: ReportTarget[];
}

export type LinkInput =
  | { type: "ready" }
  /** 打开 (applyChange): follow `url`, rereading it every `refresh` seconds (0: the default). */
  | { type: "open"; url: string; refresh: number }
  /** 中断 (stopSync). */
  | { type: "interrupt" }
  | { type: "report"; report: LinkReport };

/** main → 弈客直播: LivePayload. */
export const LIVE_DATA_EVENT = "yike-live-data";
/** 弈客直播 → main: LiveInput. */
export const LIVE_INPUT_EVENT = "yike-live-input";

export const BAR_LABEL = "yike-bar";
/** main → toolbar: BarPayload, the answer to its `ready` and again whenever the title changes. */
export const BAR_DATA_EVENT = "yike-bar-data";
/** toolbar → main: BarInput. */
export const BAR_INPUT_EVENT = "yike-bar-input";
/** platform → toolbar: `{ url }` whenever the page address changes (CefDisplayHandler.onAddressChange). */
export const BAR_ADDRESS_EVENT = "yike-browser-address";

/** YikeApiClient.YIKE_LIVE_URL / YIKE_GAME_URL. */
export const YIKE_LIVE_URL = "https://home.yikeweiqi.com/#/live";
export const YIKE_GAME_URL = "https://home.yikeweiqi.com/#/game";

export interface LivePayload {
  language: Language;
  live: LiveListView;
  /** The follow's status (updateYikeLiveSyncStatus); shown when the tab's active room is its
   *  url or the tab follows nothing (YikeLiveDialog.updateSyncStatus). */
  status: OnlineStatusView | null;
}

/** What the acceptance probe reports for 弈客直播, as the tab drew it. */
export interface LiveReport {
  category: LiveCategory;
  filter: string;
  /** Refresh / 更多 / 同步 / 打开网页 and the category are disabled while loading. */
  loading: boolean;
  status: string;
  /** Visible rows in view order (after sorting and filtering), each the eight cells. */
  rows: string[][];
  /** View index of the selected row. */
  selected: number | null;
  sort: { column: number; ascending: boolean } | null;
  activeUrl: string;
  /** Controls with their client-area centres, so automation clicks the real controls. */
  targets: ReportTarget[];
}

export type LiveInput =
  | { type: "ready" }
  /** 刷新 / 分类 (more false) and 更多 (loadGames). */
  | { type: "load"; category: LiveCategory; more: boolean }
  /** 同步 / double-click / Enter on a row with a room (syncSelectedGame → syncOnline). */
  | { type: "follow"; url: string }
  /** 打开弈客网页版 (openYikeLiveWeb). */
  | { type: "web" }
  /** 弈客大厅 (the 弈客 web window on the game hall). */
  | { type: "room" }
  | { type: "report"; report: LiveReport };

/** main → toolbar: the interface language and the window's title (BrowserFrame.setSyncStatus:
 *  the base title, then "  —  " and the follow's status), which the toolbar's window bar shows and
 *  gives the system. */
export interface BarPayload {
  language: Language;
  title: string;
}

export type BarInput =
  | { type: "ready" }
  /** 后退 (browser_.goBack when it can). */
  | { type: "back" }
  /** 加载 or Enter in the address field: load `url` and follow page addresses from now on. */
  | { type: "load"; url: string; enter: boolean }
  /** 停止同步 (stopYikeBrowserSync(true)). */
  | { type: "stop" }
  | { type: "report"; address: string }
  /** Acceptance probe: the window bar's state as the toolbar drew it. */
  | { type: "frame"; frame: BarFrameReport };

/** What the acceptance probe reports for the toolbar's window bar: whether it shows the window
 *  maximized (`data-maximized`) and its window buttons with their names and client-area centres. */
export interface BarFrameReport {
  maximized: boolean;
  buttons: { key: string; title: string; x: number; y: number }[];
}
