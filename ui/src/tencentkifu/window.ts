// 腾讯棋谱 tab of the 在线棋谱 window (TencentKifuDownload.java): the nickname / UID row, 当前腾讯查询,
// 近期搜索, the game table with its 打开 buttons (or, while it has no rows, what the search came
// to), the page buttons and the progress overlay. The layout is 野狐棋谱's (same Java frame and
// measures) without its 查询方式, with the grey input hint. The core owns the search, the list and
// every busy state; this page keeps only the field draft.
import { invoke } from "@tauri-apps/api/core";
import { emitTo } from "@tauri-apps/api/event";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { isApiError } from "../contract/client";
import { dispatchLeavingTsumego } from "../tsumego/exitGuard";
import { tsumegoExitIo } from "../tsumego/confirm";
import { errorText } from "../errorText";
import type { Command, KifuAfterGet, KifuPage, TencentKifuCommand, TencentKifuRow, TencentKifuView } from "../contract/generated";
import { confirm, message } from "../dialogs";
import { isChinese, setLanguage, t } from "../i18n";
import {
  TENCENT_KIFU_DATA_EVENT,
  TENCENT_KIFU_INPUT_EVENT,
  type TencentKifuInput,
  type TencentKifuPayload,
  type TencentKifuReport,
} from "./model";
import { icon } from "../design/icons";
import { applyTypeSizes } from "../design/theme";
import {
  type PlayerResult,
  fitHeaderColumns,
  kifuEmpty,
  kifuLocator,
  kifuProbe,
  playerResultCell,
  playerResultHeader,
  playerResultShown,
  probeGate,
  type KifuOutcome,
} from "../foxkifu/window";
import type { OnlinePage, PageHost } from "../online/page";
import "../foxkifu/foxkifu.css";
import "./tencentkifu.css";

/** The table's fixed columns in type sizes; 0 marks the two player columns, which share the rest. */
const COLUMN_WIDTHS = [4.5, 12, 0, 4.5, 0, 4.5, 10, 3.5, 4.5, 5];
const AFTER_GET: KifuAfterGet[] = ["Minimize", "Close", "Keep"];

function el<K extends keyof HTMLElementTagNameMap>(tag: K, className = "", text = ""): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (className) e.className = className;
  if (text) e.textContent = text;
  return e;
}

/** formatTencentUser: the name (未知昵称 when empty) with a different UID in brackets. */
function tencentUser(name: string, uid: string): string {
  const shown = name.trim() || t("TencentKifuDownload.unknownNick");
  const id = uid.trim();
  if (!id || shown === id) return shown;
  return `${shown} (${id})`;
}

/** formatTencentRank: no rank for 0; 100.. are professional P1.. dan, apart from the online
 *  ranks around 17 (1 级 / 1 段). */
function tencentRank(raw: number): string {
  if (raw <= 0) return "";
  if (raw >= 100) return `P${raw - 99}${t("TencentKifuDownload.rank.dan")}`;
  const rank = raw - 17;
  return rank > 0 ? rank + t("TencentKifuDownload.rank.dan") : Math.abs(rank) + 1 + t("TencentKifuDownload.rank.kyu");
}

/** buildResultText; the score is `DecimalFormat("0.##")` of hundredths. */
function tencentResult(r: TencentKifuRow): string {
  if (r.winner !== 1 && r.winner !== 2) return t("TencentKifuDownload.other");
  const text = r.winner === 1 ? t("TencentKifuDownload.black") : t("TencentKifuDownload.white");
  if (r.point < 0) {
    if (r.point === -1) return text + t("TencentKifuDownload.winByRes");
    if (r.point === -2) return text + t("TencentKifuDownload.winByTime");
    return text + t("TencentKifuDownload.win");
  }
  const unit = r.rule === 1 ? t("TencentKifuDownload.stones") : t("TencentKifuDownload.points");
  const score = String(Number((r.point / 100).toFixed(2)));
  return text + (isChinese() ? t("TencentKifuDownload.win") + score + unit : ` +${score}${unit}`);
}

/** resolvePlayTime: `starttime`, else `gamestarttime` as yyyy-MM-dd HH:mm:ss local time. */
function playTime(r: TencentKifuRow): string {
  if (r.time) return r.time;
  if (r.start_seconds <= 0) return "";
  const d = new Date(r.start_seconds * 1000);
  const p = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}:${p(d.getSeconds())}`;
}

/** The refusals and notices the core sends (keys written out so the string table carries them). */
function coreText(key: string): string {
  const texts: Record<string, string> = {
    "TencentKifuDownload.noUser": t("TencentKifuDownload.noUser"),
    "TencentKifuDownload.waitLastSearch": t("TencentKifuDownload.waitLastSearch"),
    "TencentKifuDownload.noMoreKifu": t("TencentKifuDownload.noMoreKifu"),
    "TencentKifuDownload.noKifu": t("TencentKifuDownload.noKifu"),
    "TencentKifuDownload.getKifuFailed": t("TencentKifuDownload.getKifuFailed"),
    "KifuLoad.wait": t("KifuLoad.wait"),
  };
  return texts[key] ?? t(key);
}

function cells(r: TencentKifuRow): string[] {
  return [
    String(r.index),
    playTime(r),
    tencentUser(r.black_name ?? "", r.black_uid),
    tencentRank(r.black_rank),
    tencentUser(r.white_name ?? "", r.white_uid),
    tencentRank(r.white_rank),
    tencentResult(r),
    String(r.moves),
  ];
}

export function mountTencentKifu(host: PageHost): OnlinePage {
  const self = getCurrentWebviewWindow();
  const emit = (input: TencentKifuInput) => void emitTo("main", TENCENT_KIFU_INPUT_EVENT, input);

  let v: TencentKifuView | null = null;
  let search = -1;
  let notice = -1;
  let opened = -1;
  let shownMessage: string | null = null;
  let outcome: KifuOutcome = { kind: "idle" };

  // ---------------------------------------------------------------- layout
  const north = el("div", "fk-north");
  const searchRow = el("div", "fk-row");
  const queryLabel = el("label");
  const query = el("input", "fk-account");
  query.type = "text";
  query.id = "tk-query";
  queryLabel.htmlFor = query.id;
  const searchButton = el("button", "primary");
  searchButton.dataset.key = "tencent.search";
  const hint = el("span", "tk-hint");
  // The name is no label, so a click on it does not open the list.
  const afterLabel = el("span");
  afterLabel.id = "tk-after-label";
  const after = el("select", "fk-after");
  after.id = "tk-after";
  after.setAttribute("aria-labelledby", afterLabel.id);
  const afterOptions = AFTER_GET.map(() => el("option"));
  after.append(...afterOptions);
  const searchPair = el("span", "fk-pair");
  searchPair.append(queryLabel, query, searchButton);
  const afterPair = el("span", "fk-pair");
  afterPair.append(afterLabel, after);
  searchRow.append(searchPair, hint, afterPair);
  const currentUser = el("div", "fk-current");
  const recentRow = el("div", "fk-recent");
  const recentLabel = el("span", "fk-recent-label");
  const recentButtons = el("div", "fk-recent-list");
  const clearRecent = el("button", "fk-clear");
  clearRecent.dataset.key = "tencent.clearRecent";
  recentRow.append(recentLabel, recentButtons, clearRecent);
  north.append(searchRow, currentUser, recentRow);

  const scroll = el("div", "fk-scroll");
  const table = el("table", "fk-table");
  const columns = el("colgroup");
  for (let k = 0; k < COLUMN_WIDTHS.length; k++) columns.append(el("col"));
  const head = el("thead");
  const headRow = el("tr");
  /** Fixed columns in multiples of the type size, each at least as wide as its header; the two
   *  player columns share the rest, at least seven type sizes each (a narrower window scrolls the
   *  table sideways). */
  function fitColumns(): void {
    table.style.minWidth = `calc(var(--ds-size) * 14 + ${fitHeaderColumns(columns, headRow, COLUMN_WIDTHS)})`;
  }
  head.append(headRow);
  const body = el("tbody");
  table.append(columns, head, body);
  const empty = kifuEmpty();
  scroll.append(table, empty.el);

  const south = el("div", "fk-south");
  const pageButtons: [string, KifuPage, "step-first" | "step-back" | "step-forward" | "step-last"][] = [
    ["|<", "First", "step-first"],
    ["<", "Previous", "step-back"],
    [">", "Next", "step-forward"],
    [">|", "Last", "step-last"],
  ];
  for (const [text, to, glyph] of pageButtons) {
    // The icon shows; the Java text stays as the button's (unseen) text.
    const b = el("button", "fk-page");
    b.append(icon(glyph), el("span", "fk-unseen", text));
    b.dataset.key = `tencent.page.${to}`;
    b.onclick = () => void command({ type: "Page", to });
    south.append(b);
  }
  const pageLabel = el("span", "fk-page-label", "1/1");
  south.append(pageLabel);

  const overlay = el("div", "fk-overlay");
  overlay.hidden = true;
  const card = el("div", "fk-card");
  const overlayText = el("div", "fk-card-text");
  const bar = el("div", "fk-bar");
  bar.append(el("span", "fk-bar-run"));
  card.append(overlayText, bar);
  overlay.append(card);
  overlay.setAttribute("role", "progressbar");

  const root = el("div", "fk-root");
  root.append(north, scroll, south, overlay);
  host.root.append(root);

  // ---------------------------------------------------------------- commands
  const show = async (text: string) => {
    shownMessage = text;
    report();
    await message(t("Message.title"), text);
    shownMessage = null;
    report();
  };

  async function command(op: TencentKifuCommand): Promise<void> {
    const cmd: Command = { type: "TencentKifu", op };
    try {
      // Opening a game ends a 死活分析 session; unsaved 原题面 asks first.
      const result = await dispatchLeavingTsumego(cmd, null, tsumegoExitIo);
      if (result.type === "Refused") await show(coreText(result.message_key));
    } catch (e) {
      if (isApiError(e)) await show(errorText(e));
    }
  }

  const startSearch = (text: string) => void command({ type: "Search", text });
  searchButton.onclick = () => startSearch(query.value);
  query.addEventListener("keydown", (e) => {
    if (e.key === "Enter") {
      e.preventDefault();
      startSearch(query.value);
    }
  });
  after.onchange = () => void command({ type: "SetAfterGet", action: AFTER_GET[after.selectedIndex] });
  clearRecent.onclick = async () => {
    if (!v || v.recent.length === 0) return;
    if (await confirm(t("TencentKifuDownload.clearRecentTitle"), t("TencentKifuDownload.clearRecentConfirm"))) {
      void command({ type: "ClearRecent" });
    }
  };
  const openGame = (chessid: string) => {
    if (!v || v.loading) return;
    void command({ type: "OpenGame", chessid });
  };

  // ---------------------------------------------------------------- render
  function renderTexts(): void {
    queryLabel.textContent = t("TencentKifuDownload.lblUserName");
    searchButton.textContent = t("TencentKifuDownload.btnSearch");
    hint.textContent = t("TencentKifuDownload.uidOnlyHint");
    afterLabel.textContent = t("TencentKifuDownload.lblAfterGet");
    afterOptions[0].textContent = t("TencentKifuDownload.cbxAfterGet.min");
    afterOptions[1].textContent = t("TencentKifuDownload.cbxAfterGet.close");
    afterOptions[2].textContent = t("TencentKifuDownload.cbxAfterGet.none");
    recentLabel.textContent = t("TencentKifuDownload.recentSearches");
    clearRecent.textContent = t("TencentKifuDownload.clearRecent");
  }

  function renderHeader(): void {
    headRow.replaceChildren(
      ...[
        t("TencentKifuDownload.column.index"),
        t("TencentKifuDownload.column.time"),
        t("TencentKifuDownload.column.black"),
        t("TencentKifuDownload.column.rank"),
        t("TencentKifuDownload.column.white"),
        t("TencentKifuDownload.column.rank"),
        t("TencentKifuDownload.column.result"),
        playerResultHeader(),
        t("TencentKifuDownload.column.moves"),
        t("TencentKifuDownload.column.open"),
      ].map((text) => el("th", "", text)),
    );
  }

  let selected: string | null = null;
  function renderRows(view: TencentKifuView): void {
    body.replaceChildren();
    for (const r of view.rows) {
      // The searched player's result as the core tells it; the result text takes its colour.
      const result: PlayerResult = r.won ? "won" : r.lost ? "lost" : null;
      const tr = el("tr", result ?? "");
      if (r.chessid === selected) tr.classList.add("selected");
      cells(r).forEach((text, column) => {
        tr.append(el("td", column === 6 ? "fk-result" : "", text));
        if (column === 6) tr.append(playerResultCell(result));
      });
      const openCell = el("td", "fk-open-cell");
      const open = el("button", "fk-open", t("TencentKifuDownload.column.open"));
      open.dataset.key = `tencent.open.${r.chessid}`;
      open.onclick = (e) => {
        e.stopPropagation();
        openGame(r.chessid);
      };
      openCell.append(open);
      tr.append(openCell);
      tr.onclick = () => {
        if (view.loading) return;
        selected = r.chessid;
        for (const row of body.children) row.classList.toggle("selected", row === tr);
      };
      tr.ondblclick = () => openGame(r.chessid);
      body.append(tr);
    }
  }

  function overlayMessage(view: TencentKifuView): string | null {
    const busy = view.busy;
    if (!busy) return null;
    if (busy.type === "Searching") return t("TencentKifuDownload.searching").replace("%s", busy.text);
    if (busy.type === "LoadingMore") return t("TencentKifuDownload.loadingMore");
    if (busy.type === "Downloading") return t("KifuLoad.tencentDownloading");
    return t("KifuLoad.parsing");
  }

  function render(view: TencentKifuView): void {
    const previous = v;
    v = view;
    renderTexts();
    renderHeader();
    fitColumns();
    // A new search (and the first state) shows the remembered text.
    if (view.search !== search) {
      search = view.search;
      query.value = view.last_name;
    }
    after.selectedIndex = AFTER_GET.indexOf(view.after_get);
    // Java joins label and query directly; a half-width colon needs the space a full-width one includes.
    const userLabel = t("TencentKifuDownload.currentUser.label");
    currentUser.textContent =
      userLabel + (userLabel.endsWith(":") ? " " : "") + (view.query.trim() || t("TencentKifuDownload.currentUser.waiting"));
    recentButtons.replaceChildren();
    if (view.recent.length === 0) recentButtons.append(el("span", "fk-recent-empty", t("TencentKifuDownload.recentEmpty")));
    for (const r of view.recent) {
      const b = el("button", "fk-recent-btn", tencentUser(r.query, r.uid));
      const keyword = r.query.trim() || r.uid.trim();
      b.dataset.key = `tencent.recent.${keyword}`;
      b.onclick = () => {
        query.value = keyword;
        startSearch(keyword);
      };
      recentButtons.append(b);
    }
    renderRows(view);
    table.classList.toggle("disabled", view.loading);
    pageLabel.textContent = `${view.page}/${Math.max(1, view.pages)}${view.complete ? "" : "..."}`;
    const text = overlayMessage(view);
    overlay.hidden = text === null;
    overlayText.textContent = text ?? "";
    // showProgressNotice → presentWindow: progress brings the window back at this tab, even when
    // it was closed.
    if (text !== null && (!previous || overlayMessage(previous) !== text)) host.reveal();
    if (view.notice && view.notice.id !== notice) {
      const first = notice === -1 && !previous;
      notice = view.notice.id;
      const n = view.notice;
      const text = coreText(n.message_key) + (n.message_key === "TencentKifuDownload.getKifuFailed" ? n.detail : "");
      if (n.message_key === "TencentKifuDownload.noKifu") outcome = { kind: "none", query: view.last_name };
      else if (n.message_key === "TencentKifuDownload.getKifuFailed") outcome = { kind: "failed", reason: text };
      if (!first) void show(text);
    }
    empty.show(view.rows.length === 0 && !view.busy ? outcome : null, searchButton.textContent ?? "");
    if (opened !== -1 && view.opened > opened) {
      // completeTencentKifuLoad: 打开棋谱后此窗口, then the main window comes forward.
      void invoke("online_kifu_opened", { minimize: view.after_get === "Minimize", close: view.after_get === "Close" });
    }
    opened = view.opened;
    report();
  }

  // ---------------------------------------------------------------- report
  const probe = probeGate(() => report());
  let lastReport = "";
  let sent = 0;
  function report(): void {
    if (!v || !probe.on) return;
    const targets = [...root.querySelectorAll<HTMLElement>("button[data-key], select, input")].map((e) => {
      const r = e.getBoundingClientRect();
      return {
        key: e.dataset.key ?? e.id ?? e.className,
        text: e instanceof HTMLSelectElement ? e.value : e instanceof HTMLInputElement ? e.value : (e.textContent ?? ""),
        x: Math.round(r.left + r.width / 2),
        y: Math.round(r.top + r.height / 2),
        enabled: !(e as HTMLButtonElement).disabled && !e.closest(".disabled"),
      };
    });
    const r: Omit<TencentKifuReport, "sent"> = {
      query: query.value,
      afterGet: after.selectedIndex,
      currentUser: currentUser.textContent ?? "",
      recent: [...recentButtons.children].map((c) => c.textContent ?? ""),
      header: [...headRow.children].map((c) => c.textContent ?? ""),
      rows: v.rows.map((row, k) => ({ cells: cells(row), won: row.won, chessid: row.chessid, mark: playerResultShown(body.rows[k]?.cells[7]) })),
      page: pageLabel.textContent ?? "",
      overlay: overlay.hidden ? null : overlayText.textContent,
      tableEnabled: !v.loading,
      message: shownMessage,
      // 时间 and 结果 show in full.
      ...kifuProbe(root, [2, 7]),
      targets,
    };
    const text = JSON.stringify(r);
    if (text === lastReport) return;
    lastReport = text;
    emit({ type: "report", report: { ...r, sent: ++sent } });
  }
  query.addEventListener("input", () => report());
  window.addEventListener("resize", () => report());
  document.addEventListener("focusin", () => report());
  const locate = kifuLocator(after, afterPair, report, (request) => emit({ type: "located", request }));
  // A face that arrives after the first list changes the headers' widths.
  void document.fonts.ready.then(() => {
    if (!v) return;
    fitColumns();
    report();
  });

  void self
    .listen<TencentKifuPayload>(TENCENT_KIFU_DATA_EVENT, (e) => {
      applyTypeSizes(e.payload.frameFontSize);
      setLanguage(e.payload.language);
      render(e.payload.view);
      locate.payload(e.payload.locate);
    })
    .then(() => emit({ type: "ready" }));

  return {
    chosen() {
      void command({ type: "Open" });
    },
    shown(focus) {
      // The headers have their widths only once the tab shows.
      fitColumns();
      report();
      if (focus) query.focus();
      locate.shown();
    },
  };
}
