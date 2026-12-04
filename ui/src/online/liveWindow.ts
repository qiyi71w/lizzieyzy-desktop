// 弈客直播 tab of the 在线棋谱 window (YikeLiveDialog.java): 分类 / 筛选, 刷新 / 更多 / 同步 and, at
// the strip's end, 打开弈客网页版 / 弈客大厅, the eight-column live table (sortable by its header,
// single selection) and the status line. The core owns the list and its loading; this page keeps
// the interaction state the Swing dialog keeps (filter, sort, selection, the room it asked to
// follow, the status line) and reports every request to the main window.
import { emitTo } from "@tauri-apps/api/event";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import type { LiveCategory, LiveGameView, LiveWinrate } from "../contract/generated";
import { icon } from "../design/icons";
import { setLanguage, t } from "../i18n";
import { LIVE_DATA_EVENT, LIVE_INPUT_EVENT, type LiveInput, type LivePayload, type LiveReport } from "./model";
import type { OnlinePage, PageHost } from "./page";
import { liveStatusText, onlineText } from "./text";
import "./live.css";

/** The combo's entries in Java order (推荐 official=1, 地方 0, 个人 4). */
const CATEGORIES: [LiveCategory, () => string][] = [
  ["Recommend", () => t("YikeLiveDialog.category.recommend")],
  ["Local", () => t("YikeLiveDialog.category.local")],
  ["Personal", () => t("YikeLiveDialog.category.personal")],
];

/** LiveTableModel's columns. */
const COLUMNS: (() => string)[] = [
  () => t("YikeLiveDialog.column.status"),
  () => t("YikeLiveDialog.column.time"),
  () => t("YikeLiveDialog.column.game"),
  () => t("YikeLiveDialog.column.black"),
  () => t("YikeLiveDialog.column.white"),
  () => t("YikeLiveDialog.column.hands"),
  () => t("YikeLiveDialog.column.rate"),
  () => t("YikeLiveDialog.column.attention"),
];

/** YikeApiClient.RATE_FORMAT, DecimalFormat("0.#"): at most one decimal, half-even, no trailing
 *  zero, and no "-0". */
function oneDecimal(value: number): string {
  const scaled = value * 10;
  const floor = Math.floor(scaled);
  const tenths = Math.abs(scaled - floor - 0.5) < 1e-9 ? (floor % 2 === 0 ? floor : floor + 1) : Math.round(scaled);
  const text = (tenths / 10).toFixed(1).replace(/\.0$/, "");
  return text === "-0" ? "0" : text;
}

/** winrateText in the interface language (Java wrote 黑 / 白 / 目 in every language). */
function winrateText(r: LiveWinrate | null): string {
  if (!r) return "";
  const text = `${t("Movelistframe.black")} ${oneDecimal(r.black)}% / ${t("Movelistframe.white")} ${oneDecimal(r.white)}%`;
  return r.score === null ? text : `${text} / ${oneDecimal(r.score)}${t("Movelistframe.pts")}`;
}

/** LiveTableModel.getValueAt as text. */
function cells(g: LiveGameView): string[] {
  return [liveStatusText(g), g.time, g.game, g.black, g.white, String(g.hands), winrateText(g.rate), g.attention];
}

/** 状态, 时间, 手数, 胜率 and 关注: the columns sized to their widest cell, never cut. 对局, 黑方 and
 *  白方 share the rest; the players keep their own width while it is under a third of the rest,
 *  对局 takes what is left and ellipsises first (every cell carries its full text as a tooltip).
 *  A window too narrow for that scrolls sideways rather than cut a name below its least width. */
const DATA_COLUMNS = [0, 1, 5, 6, 7];
const PLAYER_COLUMNS = [3, 4];
const GAME_COLUMN = 2;
/** A shared column's least width: four characters and the ellipsis, enough to tell players and
 *  events apart. */
const MIN_TEXT = 80;

function el<K extends keyof HTMLElementTagNameMap>(tag: K, id = "", text = ""): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (id) e.id = id;
  if (text) e.textContent = text;
  return e;
}

export function mountYikeLive(host: PageHost): OnlinePage {
  const send = (input: LiveInput) => void emitTo("main", LIVE_INPUT_EVENT, input);
  const self = getCurrentWebviewWindow();

  // ------------------------------------------------------------- top row
  const top = el("div", "yl-top");
  // The category's name is no label, so a click on it does not open the list.
  const categoryLabel = el("span", "yl-category-label");
  const category = el("select");
  category.dataset.key = "yikeLive.category";
  category.id = "yl-category"; category.setAttribute("aria-labelledby", categoryLabel.id);
  const filterLabel = el("label");
  const filter = el("input");
  filter.type = "text";
  filter.dataset.key = "yikeLive.filter";
  filterLabel.htmlFor = filter.id = "yl-filter";
  const button = (key: string) => {
    const b = el("button");
    b.type = "button";
    b.dataset.key = `yikeLive.${key}`;
    return b;
  };
  const refresh = button("refresh");
  const more = button("more");
  const sync = button("sync");
  sync.className = "primary";
  const web = button("openWeb");
  const room = button("room");
  const pair = (className: string, ...items: HTMLElement[]) => {
    const span = document.createElement("span");
    span.className = className;
    span.append(...items);
    return span;
  };
  top.append(
    pair("yl-pair", categoryLabel, category),
    pair("yl-pair", filterLabel, filter),
    pair("yl-pair", refresh, more, sync),
    pair("yl-pair yl-end", web, room),
  );

  // ------------------------------------------------------------- table
  const scroll = el("div", "yl-scroll");
  const table = el("table");
  table.tabIndex = 0;
  table.dataset.key = "yikeLive.table";
  const colgroup = el("colgroup");
  const cols = COLUMNS.map(() => el("col"));
  colgroup.append(...cols);
  const head = el("thead");
  const body = el("tbody");
  table.append(colgroup, head, body);
  scroll.append(table);

  const bottom = el("div", "yl-bottom");
  const status = el("div", "yl-status");
  status.dataset.key = "yikeLive.status";
  status.textContent = " ";
  bottom.append(status);
  const root = el("div", "yl-root");
  root.append(top, scroll, bottom);
  host.root.append(root);

  // ------------------------------------------------------------- state
  let payload: LivePayload | null = null;
  let generation = -1;
  let lastListStatus = "";
  let lastStatusSeq: number | null = null;
  let activeUrl = "";
  /** Model index of the selected game. */
  let selected: number | null = null;
  let sort: { column: number; ascending: boolean } | null = null;
  /** View order: model indexes after the row filter and the sort. */
  let order: number[] = [];
  const collator = new Intl.Collator(undefined);

  const games = () => payload?.live.games ?? [];

  /** TableRowSorter with RowFilter.regexFilter("(?i)" + quote(filter)): a row stays when any cell
   *  contains the trimmed text, ignoring case; the comparator is the Collator over toString
   *  (the model's column class is Object), ties in model order. */
  const computeOrder = () => {
    const needle = filter.value.trim().toLowerCase();
    const rows = games().map(cells);
    order = rows.map((_, i) => i).filter((i) => !needle || rows[i].some((c) => c.toLowerCase().includes(needle)));
    if (sort) {
      const { column, ascending } = sort;
      // DefaultRowSorter.compare: the sort key's order, then the model order in either direction.
      order.sort((a, b) => collator.compare(rows[a][column], rows[b][column]) * (ascending ? 1 : -1) || a - b);
    }
    if (selected !== null && !order.includes(selected)) selected = null;
  };

  let lastReport = "";
  const report = () => {
    const targets = [...root.querySelectorAll<HTMLElement>("[data-key]")].map((e) => {
      const r = e.getBoundingClientRect();
      return {
        key: e.dataset.key!,
        text: e instanceof HTMLInputElement || e instanceof HTMLSelectElement ? e.value : (e.textContent ?? ""),
        enabled: !((e instanceof HTMLButtonElement || e instanceof HTMLSelectElement) && e.disabled),
        x: Math.round(r.left + r.width / 2),
        y: Math.round(r.top + r.height / 2),
      };
    });
    const rows = order.map((i) => cells(games()[i]));
    const r: LiveReport = {
      category: category.value as LiveCategory,
      filter: filter.value,
      loading: payload?.live.loading ?? false,
      status: status.textContent ?? "",
      rows,
      selected: selected === null ? null : order.indexOf(selected),
      sort,
      activeUrl,
      targets,
    };
    const text = JSON.stringify(r);
    if (text === lastReport) return;
    lastReport = text;
    send({ type: "report", report: r });
  };

  /** The header that holds the header row's Tab stop. */
  let headCursor = 0;
  /** Header clicks and Enter / Space on a header toggle the column ascending / descending
   *  (DefaultRowSorter.toggleSortOrder); another column starts ascending. */
  const sortBy = (column: number) => {
    sort = sort?.column === column ? { column, ascending: !sort.ascending } : { column, ascending: true };
    drawRows();
  };

  const drawHeader = () => {
    // A redraw keeps the focus on the header that had it.
    const refocus = head.contains(document.activeElement);
    const tr = el("tr");
    COLUMNS.forEach((text, column) => {
      const th = el("th");
      const label = el("span", "", text());
      th.append(label);
      th.dataset.key = `yikeLive.column.${column}`;
      th.tabIndex = column === headCursor ? 0 : -1;
      if (sort?.column === column) {
        th.classList.add(sort.ascending ? "asc" : "desc");
        th.setAttribute("aria-sort", sort.ascending ? "ascending" : "descending");
        label.append(icon(sort.ascending ? "chevron-up" : "chevron-down"));
      }
      // A press focuses the table, as it does on a row: the header takes the focus from Tab only.
      th.onmousedown = (e) => {
        e.preventDefault();
        table.focus({ preventScroll: true });
      };
      th.onclick = () => sortBy(column);
      th.onfocus = () => {
        headCursor = column;
        for (const cell of tr.cells) cell.tabIndex = cell === th ? 0 : -1;
      };
      tr.append(th);
    });
    head.replaceChildren(tr);
    if (refocus) tr.cells[headCursor].focus({ preventScroll: true });
  };
  // The header row is one Tab stop: ←/→ and Home/End move between the columns, Enter or Space
  // sorts the focused one as a click does.
  head.addEventListener("keydown", (e) => {
    const cells = head.rows[0].cells;
    const n = cells.length;
    const k = headCursor;
    let to: number;
    if (e.key === "ArrowRight") to = Math.min(k + 1, n - 1);
    else if (e.key === "ArrowLeft") to = Math.max(k - 1, 0);
    else if (e.key === "Home") to = 0;
    else if (e.key === "End") to = n - 1;
    else if (e.key === "Enter" || e.key === " ") to = -1;
    else return;
    e.preventDefault();
    e.stopPropagation();
    if (to < 0) sortBy(k);
    else cells[to].focus();
  });

  /** Each column's content width (the widest of its header and cells, padding included), taken
   *  with the table laid out at its content size. */
  let natural: number[] = [];
  const fitColumns = () => {
    const rest = scroll.clientWidth - DATA_COLUMNS.reduce((s, k) => s + natural[k], 0);
    const widths = [...natural];
    for (const k of PLAYER_COLUMNS) widths[k] = Math.min(natural[k], Math.max(MIN_TEXT, Math.floor(rest / 3)));
    widths[GAME_COLUMN] = Math.max(Math.min(natural[GAME_COLUMN], MIN_TEXT), rest - PLAYER_COLUMNS.reduce((s, k) => s + widths[k], 0));
    cols.forEach((col, k) => (col.style.width = `${widths[k]}px`));
    table.style.width = `${widths.reduce((s, w) => s + w, 0)}px`;
  };
  const measureColumns = () => {
    for (const col of cols) col.style.width = "";
    table.style.width = "";
    table.classList.add("measure");
    natural = [...head.rows[0].cells].map((th) => Math.ceil(th.getBoundingClientRect().width));
    table.classList.remove("measure");
    fitColumns();
  };

  const drawRows = () => {
    computeOrder();
    drawHeader();
    const list = games();
    body.replaceChildren(
      ...order.map((index) => {
        const tr = el("tr");
        tr.dataset.index = String(index);
        for (const text of cells(list[index])) {
          const td = el("td", "", text);
          td.title = text;
          tr.append(td);
        }
        // Selecting repaints the rows in place, so a double click lands on the same row.
        tr.onmousedown = () => {
          selected = index;
          table.focus();
          showSelection();
        };
        tr.ondblclick = () => syncSelected();
        return tr;
      }),
    );
    measureColumns();
    showSelection();
  };

  const showSelection = () => {
    for (const tr of body.rows) tr.classList.toggle("selected", tr.dataset.index === String(selected));
    body.querySelector("tr.selected")?.scrollIntoView({ block: "nearest" });
    report();
  };

  const setStatus = (text: string) => {
    status.textContent = text || " ";
    report();
  };

  /** syncSelectedGame (YikeLiveDialog.java:284-301). */
  const syncSelected = () => {
    const game = selected === null ? undefined : games()[selected];
    if (!game) {
      setStatus(t("YikeLiveDialog.noSelection"));
      return;
    }
    if (!game.room_url) {
      activeUrl = "";
      setStatus(`${t("YikeLiveDialog.syncNoSgf")} ${game.game}`);
      return;
    }
    activeUrl = game.room_url;
    setStatus(`${t("YikeLiveDialog.syncing")}: ${game.game}`);
    send({ type: "follow", url: activeUrl });
  };

  const load = (more: boolean) => send({ type: "load", category: category.value as LiveCategory, more });

  refresh.onclick = () => load(false);
  more.onclick = () => load(true);
  sync.onclick = syncSelected;
  web.onclick = () => send({ type: "web" });
  category.onchange = () => load(false);
  filter.oninput = () => drawRows();

  // The row keys act on the table itself, not on a focused header.
  table.addEventListener("keydown", (e) => {
    if (e.target !== table) return;
    if (e.key === "Enter") {
      e.preventDefault();
      syncSelected();
    } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      if (order.length === 0) return;
      const at = selected === null ? -1 : order.indexOf(selected);
      const next = e.key === "ArrowDown" ? Math.min(order.length - 1, at + 1) : Math.max(0, at - 1);
      selected = order[next];
      drawRows();
    }
  });

  window.addEventListener("resize", () => {
    if (natural.length) fitColumns();
  });

  const render = (p: LivePayload) => {
    const first = payload === null;
    payload = p;
    setLanguage(p.language);
    categoryLabel.textContent = t("YikeLiveDialog.category");
    filterLabel.textContent = t("YikeLiveDialog.filter");
    refresh.textContent = t("YikeLiveDialog.refresh");
    more.textContent = t("YikeLiveDialog.more");
    sync.textContent = t("YikeLiveDialog.sync");
    web.textContent = t("Menu.yikeLiveWeb");
    room.textContent = t("BottomToolbar.yikeRoom");
    if (category.options.length === 0) {
      for (const [value, text] of CATEGORIES) category.append(new Option(text(), value));
    }
    if (category.value !== p.live.category) category.value = p.live.category;
    // setLoading: everything but the filter and the table waits for the list.
    for (const control of [refresh, more, sync, web, category]) control.disabled = p.live.loading;

    // fireTableDataChanged: a new list clears the selection; the sort and the filter stay.
    if (p.live.generation !== generation) {
      generation = p.live.generation;
      selected = null;
    }
    // The list's own status (setLoading), then the follow's (updateSyncStatus), whichever moved.
    const listStatus = p.live.status ? JSON.stringify(p.live.status) : "";
    let text: string | null = null;
    if (listStatus !== lastListStatus) {
      lastListStatus = listStatus;
      if (p.live.status) text = onlineText(p.live.status);
    }
    const s = p.status;
    if (first) {
      // A status from before the window existed is not shown (the dialog starts with " ").
      lastStatusSeq = s?.seq ?? null;
    } else if (s && s.seq !== lastStatusSeq) {
      lastStatusSeq = s.seq;
      if (activeUrl === "" || s.url === activeUrl) text = onlineText(s.text);
    }
    if (text !== null) status.textContent = text || " ";
    drawRows();
  };

  room.onclick = () => send({ type: "room" });

  void self.listen<LivePayload>(LIVE_DATA_EVENT, (e) => render(e.payload)).then(() => send({ type: "ready" }));

  return {
    shown(focus) {
      // The columns have their widths only once the tab shows.
      if (payload) measureColumns();
      report();
      if (focus) category.focus();
      // Choosing the tab opens the live list as an entry does (refreshIfEmpty); an entry has
      // asked for the list itself.
      else if (payload && payload.live.games.length === 0 && !payload.live.loading) load(false);
    },
  };
}
