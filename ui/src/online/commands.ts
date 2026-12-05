// 同步 menu's 弈客 entries and live options (Menu.java:4180-4352), 文件 > 打开在线链接(Q), the
// bottom toolbar's 弈客 popup (BottomToolbar.java:1182-1213), Shift+O / Q (Input.java:548-558,
// 717-724), and the relays to the 在线棋谱 window's 链接 and 弈客直播 tabs and the 弈客 web window's
// toolbar. The core owns the follow, the live list and both options (WorkbenchView.online); this
// module follows it, opens the windows and turns their input into commands.
import { invoke } from "@tauri-apps/api/core";
import { emitTo, listen } from "@tauri-apps/api/event";
import { registerViewHandler, run, state } from "../app";
import { COMMANDS, type CommandEntry } from "../commands";
import type { OnlineCommand, WorkbenchView } from "../contract/generated";
import type { MenuNode } from "../chrome/javaMenus";
import { message } from "../dialogs";
import { language, product, t } from "../i18n";
import {
  BAR_DATA_EVENT,
  BAR_INPUT_EVENT,
  BAR_LABEL,
  LINK_DATA_EVENT,
  LINK_INPUT_EVENT,
  LIVE_DATA_EVENT,
  LIVE_INPUT_EVENT,
  ONLINE_LABEL,
  ONLINE_REPORT_EVENT,
  YIKE_GAME_URL,
  YIKE_LIVE_URL,
  type BarFrameReport,
  type BarInput,
  type BarPayload,
  type LinkInput,
  type LinkPayload,
  type LinkReport,
  type LiveInput,
  type LivePayload,
  type LiveReport,
  type OnlineWindowReport,
} from "./model";
import { openOnlineWindow } from "./open";
import { onlineText } from "./text";
import { refuseUnavailable } from "../availability";

const online = (op: OnlineCommand) => run({ type: "Online", op });

/** The follow was started from 链接 (OnlineDialog.fromBrowser false): a rejected link shows the
 *  tab again with 无效的链接. 弈客直播 and the web window start theirs through applyChangeWeb
 *  (fromBrowser true), whose errors leave 链接 alone. */
let fromLink = false;

// ------------------------------------------------------------------ 弈客 web window

/** BrowserFrame.baseTitle: the title the window was last opened with ("" before the first open). */
let baseTitle = "";
/** BrowserFrame.lastSyncStatus: the status the title shows. */
let lastBrowserStatus = "";
let browserAddress = "";
/** The toolbar's window bar as it last reported itself (acceptance probe). */
let browserFrame: BarFrameReport | null = null;

/** reportSyncStatus's text; a blank one is none (Utils.isBlank). */
function browserStatus(v: WorkbenchView | null): string {
  const text = v?.online.browser_status ? onlineText(v.online.browser_status) : "";
  return text.trim() ? text : "";
}

/** The window's title now: the base title, or after a status change the base title and status. */
let shownTitle = "";

/** Tells the toolbar the interface language and `title`, which its window bar shows and gives the
 *  system as the window's title. */
function relayBar(title: string): void {
  shownTitle = title;
  const payload: BarPayload = { language: language(), title };
  void emitTo(BAR_LABEL, BAR_DATA_EVENT, payload);
}

/** LizzieFrame.bowser(url, title, true): the web window opens (or is reused) at `url` titled
 *  `title` (openURL, BrowserFrame.java:653-669); a later status change extends the title. */
function openBrowser(url: string, title: string): void {
  baseTitle = title;
  lastBrowserStatus = browserStatus(state.view);
  void invoke("open_yike_browser", { url, title });
  relayBar(title);
}

/** BrowserFrame.setSyncStatus (BrowserFrame.java:1072-1084): base title, then "  —  " + status. */
function browserTitle(v: WorkbenchView): void {
  const status = browserStatus(v);
  if (status === lastBrowserStatus) return;
  lastBrowserStatus = status;
  if (baseTitle) relayBar(status ? `${baseTitle}  —  ${status}` : baseTitle);
}

function barInput(i: BarInput): void {
  switch (i.type) {
    case "ready":
      relayBar(shownTitle);
      return;
    case "back":
      void invoke("yike_browser_back");
      return;
    case "load":
      browserAddress = i.url;
      fromLink = false;
      // 加载: startYikeSync then loadURL; Enter: loadURL then startYikeSync (BrowserFrame.java:289-308, 412-421).
      if (i.enter) {
        void invoke("yike_browser_navigate", { url: i.url });
        void online({ type: "BrowserLoad", url: i.url });
      } else {
        void online({ type: "BrowserLoad", url: i.url });
        void invoke("yike_browser_navigate", { url: i.url });
      }
      return;
    case "stop":
      void online({ type: "BrowserStopSync" });
      return;
    case "report":
      browserAddress = i.address;
      return;
    case "frame":
      browserFrame = i.frame;
      return;
  }
}

// ------------------------------------------------------------------ 链接

/** The latest 打开在线链接 opening: its number and the clipboard's text. */
let fill = { id: 0, url: "" };
/** How many links followed from 链接 the core rejected. */
let rejected = 0;
let linkReport: LinkReport | null = null;
let lastLink = "";

function relayLink(): void {
  const payload: LinkPayload = { language: language(), fill, rejected };
  const text = JSON.stringify(payload);
  if (text === lastLink) return;
  lastLink = text;
  void emitTo(ONLINE_LABEL, LINK_DATA_EVENT, payload);
}

/** LizzieFrame.openOnlineDialog: the follow stops, the clipboard's text fills the link field and
 *  the window shows 链接. Text-less clipboard contents read as "" (paste, OnlineDialog.java:402-419). */
async function openLink(): Promise<void> {
  void online({ type: "Stop" });
  const url = await invoke<string>("read_clipboard_text").catch(() => "");
  fill = { id: fill.id + 1, url };
  relayLink();
  await openOnlineWindow("link");
}

function linkInput(i: LinkInput): void {
  switch (i.type) {
    case "ready":
      lastLink = "";
      relayLink();
      return;
    case "open":
      // applyChange: the window steps aside for the board and the core reads the link; a rejected
      // one comes back as dialog_error. The core reads 0 (blank) as 10 seconds.
      fromLink = true;
      void invoke("online_kifu_opened", { minimize: false, close: true });
      void online({ type: "Open", url: i.url, refresh_seconds: i.refresh });
      return;
    case "interrupt":
      // stopSync (OnlineDialog.java:4460-4504): the follow stops and the window steps aside.
      void invoke("online_kifu_opened", { minimize: false, close: true });
      void online({ type: "Stop" });
      return;
    case "report":
      linkReport = i.report;
      return;
  }
}

// ------------------------------------------------------------------ 弈客直播

/** The tab was opened in this session, by its entries or by choosing it (LizzieFrame.yikeLiveDialog
 *  != null). */
let liveOpened = false;
let liveReport: LiveReport | null = null;
let lastLive = "";
let lastReveal: number | null = null;

/** LizzieFrame.openYikeLiveDialog: shown and focused, then refreshIfEmpty. */
function openLive(): void {
  liveOpened = true;
  void openOnlineWindow("live");
  const live = state.view?.online.live;
  if (live && live.games.length === 0) void online({ type: "LoadLiveList", category: live.category, more: false });
}

function relayLive(v: WorkbenchView): void {
  const payload: LivePayload = { language: language(), live: v.online.live, status: v.online.status };
  const text = JSON.stringify(payload);
  if (text === lastLive) return;
  lastLive = text;
  void emitTo(ONLINE_LABEL, LIVE_DATA_EVENT, payload);
}

function liveInput(i: LiveInput): void {
  switch (i.type) {
    case "ready":
      lastLive = "";
      if (state.view) relayLive(state.view);
      return;
    case "load":
      liveOpened = true;
      void online({ type: "LoadLiveList", category: i.category, more: i.more });
      return;
    case "follow":
      fromLink = false;
      void online({ type: "FollowLive", url: i.url });
      return;
    case "web":
      COMMANDS["menu.yikeLiveWeb"].run();
      return;
    case "room":
      COMMANDS["menu.yikeRoom"].run();
      return;
    case "report":
      liveReport = i.report;
      return;
  }
}

let windowReport: OnlineWindowReport | null = null;

// ------------------------------------------------------------------ entries

Object.assign(COMMANDS, {
  // Menu.openUrl (Menu.java:276-285).
  "files.url": { run: () => void openLink() },
  "menu.yikeLive": { run: openLive },
  // openYikeLiveWeb: the live page titled 弈客直播.
  "menu.yikeLiveWeb": { run: () => openBrowser(YIKE_LIVE_URL, t("BottomToolbar.yikeLive")) },
  "menu.yikeRoom": { run: () => openBrowser(YIKE_GAME_URL, t("BottomToolbar.yikeRoom")) },
  // The check items show the saved options (the menu listener at Menu.java:4381-4390).
  "menu.EnableEnterYikeGame": {
    run: () => void online({ type: "SetOpenHtmlOnLive", enabled: !state.view?.online.open_html_on_live }),
    checked: () => state.view?.online.open_html_on_live ?? true,
  },
  "menu.alwaysGoToLastMove": {
    run: () => void online({ type: "SetAlwaysGotoLast", enabled: !state.view?.online.always_goto_last }),
    checked: () => state.view?.online.always_goto_last ?? false,
  },
} satisfies Record<string, CommandEntry>);

/** The bottom toolbar's 同步 popup (`yike`, BottomToolbar.java:1182-1273). Entries other features
 *  own resolve through the catalog like the menu bar's. */
export const LIVE_MENU: MenuNode[] = [
  { t: "item", key: "BottomToolbar.yikeLive", id: "menu.yikeLive" },
  { t: "item", key: "Menu.yikeLiveWeb", id: "menu.yikeLiveWeb" },
  { t: "item", key: "BottomToolbar.yikeRoom", id: "menu.yikeRoom" },
  { t: "item", key: "Menu.foxKifu", id: "menu.foxKifu" },
  { t: "item", key: "BottomToolbar.syncBoard", id: "sync.board", when: "windows" },
  { t: "item", key: "Menu.webBoardStart", id: "menu.webBoardToggle" },
  { t: "item", key: "Menu.webBoardForceExitTrial", id: "sync.exit-web-trial" },
];

/** Shift+O 弈客直播 (Input.java:553-554, InputIndependentMainBoard.java:331-332; Ctrl+O and Alt+O
 *  come first) and plain Q 打开在线链接 (Input.java:717-724; Ctrl+Q 点目 and Alt+Q 浮动主棋盘 are
 *  handled before this). */
export function handleOnlineKey(e: KeyboardEvent): boolean {
  if (e.ctrlKey || e.altKey || e.metaKey) return false;
  // 弈客直播 on a record whose 棋类 cannot use it says why instead (功能可用性表).
  if (e.code === "KeyO" && e.shiftKey) {
    if (!refuseUnavailable("menu.yikeLive")) COMMANDS["menu.yikeLive"].run();
  } else if (e.code === "KeyQ") COMMANDS["files.url"].run();
  else return false;
  return true;
}

/** dialog_error / proxy_warning of the previous view; the first view only sets them. */
let lastError: number | null = null;
let lastProxy: number | null = null;

registerViewHandler((v) => {
  const o = v.online;
  // error(true) (OnlineDialog.java:474-481): a link followed from 链接 that the core rejected shows
  // the tab again, marked 无效的链接.
  if (lastError !== null && o.dialog_error !== lastError && fromLink) {
    rejected++;
    relayLink();
    void openOnlineWindow("link");
  }
  lastError = o.dialog_error;
  // showNetworkProxyConfigWarning (OnlineDialog.java:483-492): JOptionPane WARNING; Java's title is
  // a hard-coded Chinese literal.
  const proxy = o.proxy_warning;
  if (proxy && lastProxy !== null && proxy.seq !== lastProxy) void message(product("Online.proxyWarningTitle"), proxy.message, "warning");
  lastProxy = proxy?.seq ?? (lastProxy ?? 0);
  // revealYikeLiveSyncStatus: an opened 弈客直播 comes to the front.
  if (lastReveal !== null && o.reveal !== lastReveal && liveOpened) void openOnlineWindow("live");
  lastReveal = o.reveal;
  relayLive(v);
  browserTitle(v);
});

/** Listens to the 在线棋谱 window's 链接 and 弈客直播 tabs, its own report and the web window's
 *  toolbar. */
export async function startOnline(): Promise<void> {
  await listen<LinkInput>(LINK_INPUT_EVENT, (e) => linkInput(e.payload));
  await listen<LiveInput>(LIVE_INPUT_EVENT, (e) => liveInput(e.payload));
  await listen<OnlineWindowReport>(ONLINE_REPORT_EVENT, (e) => (windowReport = e.payload));
  await listen<BarInput>(BAR_INPUT_EVENT, (e) => barInput(e.payload));
}

/** What the acceptance probe reports: the 在线棋谱 window and its 链接 and 弈客直播 tabs as they drew
 *  themselves, the web window's title and address and its window bar's state. */
export function onlineReport() {
  return {
    window: windowReport,
    link: linkReport,
    live: liveOpened ? liveReport : null,
    browser: { baseTitle, status: lastBrowserStatus, address: browserAddress, bar: browserFrame },
  };
}
