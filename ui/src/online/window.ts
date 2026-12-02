// 在线棋谱 window (online.html): the program's own window bar as the title bar (as the main window
// has it), the tab row 链接 · 弈客直播 · 野狐 · 腾讯 · OGS, and each tab's page under it. Every entry
// opens the window at its tab, or brings it forward and switches there (ONLINE_TAB_EVENT). Escape
// and the close box close the window: it hides, keeping the tabs for the next opening, and each
// page hears of it (ONLINE_CLOSED_EVENT; OGS starts empty).
import { invoke } from "@tauri-apps/api/core";
import { emitTo, listen } from "@tauri-apps/api/event";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { mountWindowBar, setWindowTitle } from "../chrome/windowBar";
import { dialogOpen } from "../dialogs";
import { mountFoxKifu } from "../foxkifu/window";
import { setLanguage, t } from "../i18n";
import { mountOgsKifu } from "../ogskifu/window";
import { mountTencentKifu } from "../tencentkifu/window";
import { mountLink } from "./linkPage";
import { mountYikeLive } from "./liveWindow";
import { ONLINE_REPORT_EVENT, ONLINE_TAB_EVENT, ONLINE_TABS, type OnlineRequest, type OnlineTab, type OnlineWindowReport, type ReportTarget } from "./model";
import { rememberKifuTab } from "./lastKifu";
import type { OnlinePage, PageHost } from "./page";
import "../design/window";
import "../design/stage.css";
import "./window.css";

const MOUNT: Record<OnlineTab, (host: PageHost) => OnlinePage> = {
  link: mountLink,
  live: mountYikeLive,
  fox: mountFoxKifu,
  tencent: mountTencentKifu,
  ogs: mountOgsKifu,
};

/** platform → window: the window was closed (online_kifu.rs `closing`). */
const ONLINE_CLOSED_EVENT = "online-kifu-closed";

function el<K extends keyof HTMLElementTagNameMap>(tag: K, className = ""): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (className) e.className = className;
  return e;
}

export async function bootOnlineWindow(): Promise<void> {
  const self = getCurrentWebviewWindow();
  // The interface language comes with the opening request; the bar's button names need it.
  const first = await invoke<OnlineRequest | null>("online_kifu_request");
  if (first) setLanguage(first.language);

  const bar = el("div", "window-bar");
  const band = el("div", "online-tabs");
  const tabList = el("div", "rc-tabs");
  tabList.setAttribute("role", "tablist");
  band.append(tabList);
  const pages = el("div", "online-pages");
  const dialogHost = el("div");
  dialogHost.id = "dialog";
  dialogHost.hidden = true;
  document.body.append(bar, band, pages, dialogHost);

  // Acceptance builds only: the window's report is measured and sent once the channel asks.
  let probing = false;
  let lastReport = "";
  let title = "";
  let current: OnlineTab = first?.tab ?? "link";
  /** The tab whose page was last told it shows. */
  let shown: OnlineTab | null = null;
  const tabs = new Map<OnlineTab, { button: HTMLButtonElement; panel: HTMLElement; page: OnlinePage }>();

  /** Shows `tab`; `focus` puts the focus on the page's first field (an entry opened it there),
   *  otherwise a tab chosen from the row keeps it. */
  const select = (tab: OnlineTab, focus: boolean) => {
    current = tab;
    rememberKifuTab(tab);
    for (const [key, { button, panel }] of tabs) {
      const on = key === tab;
      button.classList.toggle("selected", on);
      button.setAttribute("aria-selected", String(on));
      button.tabIndex = on ? 0 : -1;
      panel.hidden = !on;
    }
    if (tab !== shown || focus) tabs.get(tab)!.page.shown(focus);
    shown = tab;
    report();
  };
  /** A tab chosen in the tab row: a page whose entry does more than show it (the 棋谱 tabs' core
   *  `Open`) does that first, as when its entry opens the window there. */
  const choose = (tab: OnlineTab) => {
    if (tab !== current) tabs.get(tab)!.page.chosen?.();
    select(tab, false);
  };

  for (const tab of ONLINE_TABS) {
    const button = el("button", "rc-tab");
    button.type = "button";
    button.id = `online-tab-${tab}`;
    button.dataset.key = `online.tab.${tab}`;
    button.setAttribute("role", "tab");
    const panel = el("div", "online-panel");
    panel.hidden = true;
    panel.id = `online-panel-${tab}`;
    panel.setAttribute("role", "tabpanel");
    panel.setAttribute("aria-labelledby", button.id);
    button.setAttribute("aria-controls", panel.id);
    button.onclick = () => choose(tab);
    tabList.append(button);
    pages.append(panel);
    const host: PageHost = {
      root: panel,
      reveal() {
        select(tab, false);
        void self.unminimize().then(() => self.show()).then(() => self.setFocus());
      },
    };
    tabs.set(tab, { button, panel, page: MOUNT[tab](host) });
  }

  // The tab row is one Tab stop: ←/→ and Home/End move to the next tab and show it.
  tabList.addEventListener("keydown", (e) => {
    const at = ONLINE_TABS.indexOf(current);
    const last = ONLINE_TABS.length - 1;
    const to = e.key === "ArrowRight" ? (at === last ? 0 : at + 1)
      : e.key === "ArrowLeft" ? (at === 0 ? last : at - 1)
      : e.key === "Home" ? 0
      : e.key === "End" ? last
      : -1;
    if (to < 0) return;
    e.preventDefault();
    choose(ONLINE_TABS[to]);
    tabs.get(ONLINE_TABS[to])!.button.focus();
  });

  /** An entry's request: the language and title it carries, then its tab, its page focused. */
  const apply = (request: OnlineRequest) => {
    setLanguage(request.language);
    title = t("OnlineKifu.title");
    setWindowTitle({ text: title, game: { players: [title], result: "", file: "", fileLeftOut: false }, detail: [] });
    tabList.setAttribute("aria-label", title);
    for (const [tab, { button }] of tabs) button.textContent = t(`OnlineKifu.tab.${tab}`);
    select(request.tab, true);
  };

  await mountWindowBar(bar);
  await self.listen<OnlineRequest>(ONLINE_TAB_EVENT, (e) => apply(e.payload));
  await self.listen(ONLINE_CLOSED_EVENT, () => {
    for (const { page } of tabs.values()) page.closed?.();
  });
  // An opening while the page loaded told the platform, not the page: ask for the latest one.
  const latest = await invoke<OnlineRequest | null>("online_kifu_request");
  if (latest) apply(latest);
  else select(current, false);

  document.addEventListener("keydown", (e) => {
    // installEscapeToClose: the window closes (it hides, keeping its tabs).
    if (e.key === "Escape" && !dialogOpen() && !e.defaultPrevented) {
      e.preventDefault();
      void self.close();
    }
  });
  document.addEventListener("contextmenu", (e) => e.preventDefault());

  // ---------------------------------------------------------------- report
  function report(): void {
    if (!probing) return;
    const target = (e: HTMLElement): ReportTarget => {
      const r = e.getBoundingClientRect();
      return {
        key: e.dataset.key ?? e.id,
        text: e.textContent ?? "",
        enabled: !(e instanceof HTMLButtonElement && e.disabled),
        x: Math.round(r.left + r.width / 2),
        y: Math.round(r.top + r.height / 2),
      };
    };
    const name = (e: Element) => (e instanceof HTMLElement && (e.dataset.key || e.id)) || e.tagName.toLowerCase();
    const clipped = [...document.querySelectorAll<HTMLElement>(".online-tabs .rc-tab, #windowTitle .title-game > span")]
      .filter((e) => {
        const r = e.getBoundingClientRect();
        // The text's line boxes (with marks above and below the line) inside the box, up and down.
        const text = document.createRange();
        text.selectNodeContents(e);
        const t = text.getBoundingClientRect();
        const tall = e.classList.contains("rc-tab") && t.height > 0 && (t.top < r.top - 0.5 || t.bottom > r.bottom + 0.5);
        return tall || e.scrollWidth > e.clientWidth + 1 || r.right > window.innerWidth + 0.5;
      })
      .map((e) => `${name(e)}:${e.textContent ?? ""}`);
    const r: OnlineWindowReport = {
      tab: current,
      title,
      tabs: [...tabs.values()].map(({ button }) => target(button)),
      bar: [...bar.querySelectorAll<HTMLElement>(".window-buttons button, #windowTitle")].map(target),
      focus: document.activeElement ? name(document.activeElement) : "",
      clipped,
    };
    const text = JSON.stringify(r);
    if (text === lastReport) return;
    lastReport = text;
    void emitTo("main", ONLINE_REPORT_EVENT, r);
  }
  void listen("acceptance-probe", () => {
    probing = true;
    report();
  });
  document.addEventListener("focusin", () => report());
  window.addEventListener("resize", () => report());
}
