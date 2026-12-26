// The window bar as the window's title bar on every platform: the LizzieYzy mark, the title in
// the bar's free space and the drag region; on Windows and Linux also the window buttons, and on
// Linux the resize edges (Windows resizes a frameless window itself). macOS draws its own buttons
// over the bar's left end.
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { os } from "../design/theme";
import { whileBlocked } from "../dialogs";
import { product, registerProduct } from "../i18n";
import { titleGameText, type TitleGame } from "../workbench/wording";
import "./windowBar.css";

registerProduct({
  ZhCn: { windowMinimize: "最小化", windowMaximize: "最大化", windowRestore: "还原", windowClose: "关闭" },
  ZhTw: { windowMinimize: "最小化", windowMaximize: "最大化", windowRestore: "還原", windowClose: "關閉" },
  EnUs: { windowMinimize: "Minimize", windowMaximize: "Maximize", windowRestore: "Restore", windowClose: "Close" },
  JaJp: { windowMinimize: "最小化", windowMaximize: "最大化", windowRestore: "元に戻す", windowClose: "閉じる" },
  KoKr: { windowMinimize: "최소화", windowMaximize: "최대화", windowRestore: "이전 크기로", windowClose: "닫기" },
  ThTh: { windowMinimize: "ย่อ", windowMaximize: "ขยาย", windowRestore: "คืนขนาด", windowClose: "ปิด" },
});

type WindowButton = "minimize" | "maximize" | "close";
/** The edge or corner a resize starts from, as the window API names it. */
type ResizeDirection = "East" | "North" | "NorthEast" | "NorthWest" | "South" | "SouthEast" | "SouthWest" | "West";
type Glyph = WindowButton | "restore";

const ICON: Record<Glyph, string> = {
  minimize: '<svg viewBox="0 0 10 10" aria-hidden="true"><path d="M1.5 5h7"/></svg>',
  maximize: '<svg viewBox="0 0 10 10" aria-hidden="true"><rect x="1.5" y="1.5" width="7" height="7"/></svg>',
  restore: '<svg viewBox="0 0 10 10" aria-hidden="true"><path d="M3.5 3.5V1.5h5v5h-2M1.5 3.5h5v5h-5z"/></svg>',
  close: '<svg viewBox="0 0 10 10" aria-hidden="true"><path d="M1.5 1.5l7 7M8.5 1.5l-7 7"/></svg>',
};
const LABEL: Record<Glyph, string> = { minimize: "windowMinimize", maximize: "windowMaximize", restore: "windowRestore", close: "windowClose" };

/** The workbench title in the window bar's two parts and the system's one line: `game` names the
 *  game (players, result, file), `detail` the analysis in parts, the most wanted first (values,
 *  engine with speed, notices), `detailTip` names the values for the pointer; `text` is the system
 *  title (task bar, window list). */
export interface WindowTitle {
  text: string;
  game: TitleGame;
  detail: string[];
  detailTip?: string;
}

/** Clearance between the title and the menus or window buttons beside it. */
const TITLE_PAD = 20;
/** Space between the game and the analysis when they come close. */
const TITLE_GAP = 24;
const DETAIL_SEPARATOR = " · ";
/** A file the bar has less room for than this many times the title's font size is left out
 *  rather than cut down to a stub. */
const FILE_MIN_EM = 5;
/** Once the names are cut, each player's side keeps at least this many times the title's font
 *  size, or its whole text when shorter: the result gives up its room first, and with less room
 *  than that even without it the bar shows no game (the menus come first). */
const SIDE_MIN_EM = 5;
/** The system title is rewritten at most this often: an analysing engine changes it ten times a
 *  second, which task bars and window lists then repaint. */
const SYSTEM_TITLE_INTERVAL_MS = 1000;
/** A press this close to the window's edge resizes it; along an edge, this close to its end
 *  resizes from the corner. */
const EDGE = 5;
const CORNER = 16;

let bar: HTMLElement | null = null;
let title: HTMLElement | null = null;
const titleGame = document.createElement("span");
/** Each side of the players ("[黑] X", "vs [白] Y"), or the one text standing in their place. */
const gameSides = [document.createElement("span"), document.createElement("span")];
const gameResult = document.createElement("span");
const gameFile = document.createElement("span");
const titleDetail = document.createElement("span");
/** Whether the bar shows less of the game than the whole of it. */
let gameCut = false;
const buttons = new Map<WindowButton, HTMLButtonElement>();

/** The title is one line beside the menus, and the bar keeps its height however long the title
 *  is. The game sits on the window's centre line, or as close to it as the menus and the analysis
 *  allow (moving continuously, so a changing analysis never makes it jump); the analysis stands at
 *  the bar's far end, quieter, with as many of its leading parts as fit beside the whole game,
 *  none when not even the first does. A game too long even without the analysis gives up room
 *  from its end: the file ends in "…", and is left out once only a stub of it would show; then
 *  the players' names end in "…", sharing the room the result leaves; then the result is left
 *  out; with too little room even then, the bar shows no game. Whenever the bar leaves part of
 *  the title out (also a file left out for repeating the players), its tooltip is the whole
 *  system title. The analysis's own tooltip names its values, under the whole title when the bar
 *  gives that. */
function layoutTitle(): void {
  if (!bar || !title) return;
  const game = wanted.game;
  gameSides.forEach((side, i) => {
    side.textContent = i && game.players[i] ? ` ${game.players[i]}` : game.players[i] ?? "";
    side.hidden = !game.players[i];
    side.style.maxWidth = "";
  });
  gameResult.textContent = game.players.length ? ` ${game.result}` : game.result;
  gameFile.textContent = game.players.length || game.result ? ` — ${game.file}` : game.file;
  gameResult.hidden = !game.result;
  gameFile.hidden = !game.file;
  gameFile.style.maxWidth = "";
  titleGame.hidden = false;
  title.style.paddingLeft = "";
  titleDetail.hidden = false;
  const frame = bar.getBoundingClientRect();
  const box = title.getBoundingClientRect();
  const room = box.width - TITLE_PAD * 2;
  // scrollWidth rounds a text's width (and is its whole width while it is cut); one pixel more
  // keeps a part that fits from ending in "…".
  const width = (part: HTMLElement): number => (part.hidden ? 0 : part.scrollWidth + 1);
  const players = width(gameSides[0]) + width(gameSides[1]) + width(gameResult);
  const whole = players + width(gameFile);
  let parts = wanted.detail.length;
  let detail = 0;
  for (; parts > 0; parts--) {
    titleDetail.textContent = wanted.detail.slice(0, parts).join(DETAIL_SEPARATOR);
    detail = titleDetail.scrollWidth + 1;
    if (whole + TITLE_GAP + detail <= room) break;
  }
  titleDetail.hidden = parts === 0;
  let shown = whole;
  gameCut = whole > room;
  if (gameCut) {
    shown = room;
    const em = parseFloat(getComputedStyle(titleGame).fontSize);
    if (room - players < FILE_MIN_EM * em) {
      gameFile.hidden = true;
      shown = Math.min(players, room);
    } else gameFile.style.maxWidth = `${Math.floor(room - players)}px`;
    if (players > room) {
      // The sides share what the result leaves: a side that needs less than an even share keeps
      // all of it, the other takes the rest.
      const sides = gameSides.filter((side) => !side.hidden);
      const naturals = sides.map(width);
      const least = naturals.reduce((sum, w) => sum + Math.min(w, SIDE_MIN_EM * em), 0);
      if (room - width(gameResult) < least) gameResult.hidden = true;
      const left = room - width(gameResult);
      if (left < least) titleGame.hidden = true;
      else
        sides.forEach((side, i) => {
          const others = naturals.reduce((sum, w, k) => (k === i ? sum : sum + Math.min(w, left / sides.length)), 0);
          side.style.maxWidth = `${Math.floor(Math.min(naturals[i], left - others))}px`;
        });
    }
  }
  const start = box.left + TITLE_PAD;
  const end = box.right - TITLE_PAD - (parts ? detail + TITLE_GAP : 0);
  const centre = (frame.left + frame.right) / 2;
  const left = Math.max(start, Math.min(end - shown, centre - shown / 2));
  title.style.paddingLeft = `${Math.floor(left - box.left)}px`;
  title.title = gameCut || parts < wanted.detail.length || game.fileLeftOut ? wanted.text : "";
  titleDetail.title = [title.title, wanted.detailTip ?? ""].filter(Boolean).join("\n");
}

let systemTitle = "";
let wanted: WindowTitle = { text: "", game: { players: [], result: "", file: "", fileLeftOut: false }, detail: [] };
let systemTimer = 0;

function writeSystemTitle(): void {
  systemTitle = wanted.text;
  document.title = systemTitle;
  void getCurrentWindow().setTitle(systemTitle);
  systemTimer = window.setTimeout(() => {
    systemTimer = 0;
    if (wanted.text !== systemTitle) writeSystemTitle();
  }, SYSTEM_TITLE_INTERVAL_MS);
}

/** The workbench title: in the window bar at once; in the system's title (task bar, window list)
 *  at once when that was at rest, then at most once a second. */
export function setWindowTitle(next: WindowTitle): void {
  if (next.text === wanted.text && JSON.stringify(next.game) === JSON.stringify(wanted.game) && next.detail.join("\n") === wanted.detail.join("\n")) return;
  wanted = next;
  layoutTitle();
  if (!systemTimer && wanted.text !== systemTitle) writeSystemTitle();
}

/** What the acceptance probe reports of the bar's title: the game as the bar writes it whole,
 *  whether the bar shows less of it for want of room (a part ending in "…" or left out, or no
 *  game at all), the tooltip giving the whole title, the analysis's own tooltip and the bar's
 *  height. */
export function titleReport(): { game: string; cut: boolean; tooltip: string; detailTip: string; height: number } {
  return { game: titleGameText(wanted.game), cut: gameCut, tooltip: title?.title ?? "", detailTip: titleDetail.title, height: bar?.getBoundingClientRect().height ?? 0 };
}

/** The window's state the bar follows: a maximized window has no edge and its maximize button
 *  restores; a full-screen macOS window has no window buttons over the bar. */
async function syncFrame(): Promise<void> {
  const window = getCurrentWindow();
  const [maximized, fullscreen] = await Promise.all([window.isMaximized(), window.isFullscreen()]);
  paintFrame(maximized, fullscreen);
}

function paintFrame(maximized: boolean, fullscreen: boolean): void {
  const root = document.documentElement;
  root.toggleAttribute("data-maximized", maximized);
  root.toggleAttribute("data-fullscreen", fullscreen);
  for (const [name, button] of buttons) setGlyph(button, name === "maximize" && maximized ? "restore" : name);
}

function setGlyph(button: HTMLButtonElement, glyph: Glyph): void {
  if (button.dataset.glyph === glyph) return;
  button.dataset.glyph = glyph;
  button.innerHTML = ICON[glyph];
  button.title = product(LABEL[glyph]);
  button.setAttribute("aria-label", button.title);
}

/** A window button as the bar draws it. */
export function windowButton(name: WindowButton): HTMLButtonElement {
  const button = document.createElement("button");
  button.type = "button";
  button.className = name;
  setGlyph(button, name);
  return button;
}

/** The window buttons of one side of the bar, in the desktop's order. */
function windowButtons(names: WindowButton[], leading: boolean, press: (name: WindowButton) => Promise<void>): HTMLElement {
  const group = document.createElement("div");
  group.className = leading ? "window-buttons leading" : "window-buttons";
  for (const name of names) {
    const button = windowButton(name);
    button.tabIndex = -1;
    button.dataset.key = `window.${name}`;
    button.onclick = () => void press(name);
    buttons.set(name, button);
    group.append(button);
  }
  return group;
}

/** The buttons at the start and at the end of a bar on Linux: GTK's `gtk-decoration-layout`, e.g.
 *  "appmenu:minimize,maximize,close", has the start's before the colon. Without any known button
 *  the usual three sit at the end. */
async function buttonSides(): Promise<[leading: WindowButton[], trailing: WindowButton[]]> {
  const layout = await invoke<string>("window_button_layout");
  const [leading = [], trailing = []] = layout.split(":").map((side) => side.split(",").map((name) => name.trim()).filter((name): name is WindowButton => name === "minimize" || name === "maximize" || name === "close"));
  return leading.length + trailing.length > 0 ? [leading, trailing] : [[], ["minimize", "maximize", "close"]];
}

/** Whether this desktop closes windows at the start of their bar. */
export async function closesAtStart(): Promise<boolean> {
  return os === "mac" || (os === "linux" && (await buttonSides())[0].includes("close"));
}

/** A window without the system's frame is resized from its own edges: the pointer shows the
 *  direction there and a press hands the resize to the window manager. While the pointer is in the
 *  edge band, a transparent layer over the whole window carries the direction's cursor, so the
 *  controls under the band show it too. The layer is a child of the root element, outside the body
 *  a modal dialog makes inert, so it stays over dialogs as well. A page whose bottom is not the
 *  window's (`toBottom` false) has only the top and side edges. */
function bindResizeEdges(toBottom: boolean, resize: (direction: ResizeDirection) => Promise<void>): void {
  const root = document.documentElement;
  // -1 within `reach` of the start of a side of length `size`, 1 within it of the end, else 0.
  const side = (at: number, size: number, reach: number) => (at < reach ? -1 : at >= size - reach ? 1 : 0);
  // By vertical, then horizontal side: [-1, 0, 1] → [0, 1, 2].
  const DIRECTIONS: (ResizeDirection | null)[][] = [
    ["NorthWest", "North", "NorthEast"],
    ["West", null, "East"],
    ["SouthWest", "South", "SouthEast"],
  ];
  const edge = (e: MouseEvent): ResizeDirection | null => {
    if (root.hasAttribute("data-maximized") || root.hasAttribute("data-fullscreen")) return null;
    const onColumn = side(e.clientX, window.innerWidth, EDGE) !== 0;
    const lowest = toBottom ? 1 : 0;
    const onRow = Math.min(side(e.clientY, window.innerHeight, EDGE), lowest) !== 0;
    const vertical = Math.min(side(e.clientY, window.innerHeight, onColumn ? CORNER : EDGE), lowest);
    const horizontal = side(e.clientX, window.innerWidth, onRow ? CORNER : EDGE);
    return DIRECTIONS[vertical + 1][horizontal + 1];
  };
  const CURSOR: Record<ResizeDirection, string> = { North: "ns-resize", South: "ns-resize", West: "ew-resize", East: "ew-resize", NorthWest: "nwse-resize", SouthEast: "nwse-resize", NorthEast: "nesw-resize", SouthWest: "nesw-resize" };
  const layer = document.createElement("div");
  layer.className = "window-edge";
  layer.hidden = true;
  root.append(layer);
  window.addEventListener("mousemove", (e) => {
    const direction = e.buttons ? null : edge(e);
    if (direction) layer.style.cursor = CURSOR[direction];
    layer.hidden = !direction;
  }, true);
  window.addEventListener("mouseout", (e) => {
    if (!e.relatedTarget) layer.hidden = true;
  });
  window.addEventListener("mousedown", (e) => {
    const direction = e.button === 0 ? edge(e) : null;
    if (!direction) return;
    // The press belongs to the window's edge, not to what lies under it.
    e.preventDefault();
    e.stopImmediatePropagation();
    void resize(direction);
  }, true);
}

/** The application's icon at the bar's start, the product's name as its tip. */
function appMark(): HTMLElement {
  const mark = document.createElement("span");
  mark.className = "app-mark";
  mark.title = "LizzieYzy Next";
  mark.setAttribute("aria-hidden", "true");
  const img = document.createElement("img");
  img.src = "/assets/app-icon.png";
  img.alt = "";
  img.draggable = false;
  mark.append(img);
  return mark;
}

/** How a page holds the window bar: `toBottom` false for a page over another (the 弈客 web
 *  window's toolbar over the 弈客 page), whose bottom is no edge of the window. */
export interface WindowBarOptions {
  toBottom?: boolean;
}

/** Adds the mark, the title, the drag region and, where the system does not draw them, the
 *  window buttons and the resize edges to the bar that already holds the menus. */
export async function mountWindowBar(host: HTMLElement, { toBottom = true }: WindowBarOptions = {}): Promise<void> {
  bar = host;
  const mark = appMark();
  mark.setAttribute("data-tauri-drag-region", "");
  host.prepend(mark);
  title = document.createElement("div");
  title.id = "windowTitle";
  titleGame.className = "title-game";
  for (const side of gameSides) side.className = "title-side";
  gameResult.className = "title-result";
  gameFile.className = "title-file";
  titleGame.append(...gameSides, gameResult, gameFile);
  titleDetail.className = "title-detail";
  title.append(titleGame, titleDetail);
  host.append(title);
  // The border box: layoutTitle sets the title's padding, which changes its content box.
  new ResizeObserver(layoutTitle).observe(title, { box: "border-box" });
  // Pressing the bar's free space or the title moves the window; a double press maximizes it. The
  // analysis takes the pointer for its tooltip, so it is a drag region of its own.
  host.toggleAttribute("data-tauri-drag-region", true);
  title.toggleAttribute("data-tauri-drag-region", true);
  titleDetail.toggleAttribute("data-tauri-drag-region", true);
  // A dialog over the page leaves the bar inert: the window comes back on screen, where the
  // dialog's buttons show and the bar moves it again once the dialog closes.
  whileBlocked(() => void invoke("keep_on_screen"));
  const window = getCurrentWindow();
  await mountControls(host, true, toBottom,
    (name) => name === "minimize" ? window.minimize() : name === "maximize" ? window.toggleMaximize() : window.close(),
    (direction) => window.startResizeDragging(direction));
  await syncFrame();
  await window.onResized(() => void syncFrame());
}

async function mountControls(host: HTMLElement, scalable: boolean, toBottom: boolean,
  press: (name: WindowButton) => Promise<void>, resize: (direction: ResizeDirection) => Promise<void>): Promise<void> {
  if (os === "mac") return;
  const [leading, trailing]: [WindowButton[], WindowButton[]] = os === "linux"
    ? await buttonSides() : [[], ["minimize", "maximize", "close"]];
  const append = (side: WindowButton[], first: boolean) => {
    const names = scalable ? side : side.filter((name) => name !== "maximize");
    if (names.length) host.append(windowButtons(names, first, press));
  };
  append(leading, true);
  append(trailing, false);
  if (os === "linux") {
    document.documentElement.dataset.frame = "own";
    if (scalable) bindResizeEdges(toBottom, resize);
  }
}

interface BarState { scalable: boolean; maximized: boolean; fullscreen: boolean }

/** Local tool pages use only the caller-bound command: neither window plugin actions nor its
 *  automatic drag regions (which also call that plugin) are authorized on these pages. */
const operate = (action: WindowButton | "drag" | { resize: ResizeDirection }) => invoke<void>("product_bar", { action });
const frameState = () => invoke<BarState>("product_bar", { action: "state" });

// Keep the DOM button for its localized accessible name and keyboard activation.
function nativeCaption(host: HTMLElement): void {
  const button = host.querySelector<HTMLButtonElement>("button.maximize");
  const ctx = document.createElement("canvas").getContext("2d");
  if (!button || !ctx) return;
  const update = () => {
    const style = getComputedStyle(host);
    const rgb = (...layers: string[]) => {
      for (const layer of layers) {
        ctx.fillStyle = layer;
        ctx.fillRect(0, 0, 1, 1);
      }
      const [r, g, b] = ctx.getImageData(0, 0, 1, 1).data;
      return r | (g << 8) | (b << 16);
    };
    const bg = style.backgroundColor;
    const caption = [rgb(bg), rgb(bg, style.getPropertyValue("--ds-hover")),
      rgb(getComputedStyle(button).color), rgb(style.getPropertyValue("--ds-text"))];
    void invoke("product_bar", { action: { caption } });
  };
  new MutationObserver(update).observe(document.documentElement, { attributes: true });
  update();
}

/** A menu-free bar for a window created by window_frame::builder. The shell sets the complete
 *  system title at creation. Pass that same localized text after setting the page language. */
export async function mountProductBar(host: HTMLElement, text: string): Promise<void> {
  const mark = appMark();
  const heading = document.createElement("div");
  heading.id = "windowTitle";
  heading.style.justifyContent = "center";
  heading.style.paddingInline = "2px";
  heading.title = document.title = text;
  const caption = document.createElement("span");
  caption.textContent = text;
  heading.append(caption);
  host.classList.add("window-bar");
  host.append(mark, heading);
  const state = await frameState();
  await mountControls(host, state.scalable, true, operate, (resize) => operate({ resize }));
  // Center on the whole bar, not the space left by asymmetric window controls.
  // A long caption uses the full slot and lets its existing ellipsis take over.
  const center = new ResizeObserver(() => {
    const bar = host.getBoundingClientRect();
    const slot = heading.getBoundingClientRect();
    const offset = (bar.left + bar.right - slot.left - slot.right) / 2;
    const room = Math.max(0, (slot.width - caption.getBoundingClientRect().width) / 2 - 2);
    caption.style.transform = `translateX(${Math.max(-room, Math.min(room, offset))}px)`;
  });
  center.observe(host);
  center.observe(heading);
  center.observe(caption);
  if (os === "windows" && state.scalable) nativeCaption(host);
  paintFrame(state.maximized, state.fullscreen);
  window.addEventListener("resize", async () => {
    const next = await frameState();
    paintFrame(next.maximized, next.fullscreen);
  });
  // Mirror the desktop drag gesture. On macOS the second press is cancellable until release.
  let second: MouseEvent | null = null;
  host.addEventListener("mousedown", (event) => {
    second = null;
    if (event.button !== 0 || (event.target as Element).closest(".window-buttons")) return;
    event.preventDefault();
    if (event.detail === 1) void operate("drag");
    if (event.detail !== 2 || !state.scalable) return;
    if (os === "mac") second = event;
    else void operate("maximize");
  });
  host.addEventListener("mouseup", (event) => {
    if (second && event.button === 0 && event.clientX === second.clientX && event.clientY === second.clientY) void operate("maximize");
    second = null;
  });
}

/** The laid-out bar and its affordances, independently of the shell's policy. */
export function frameReport() {
  const bars = [...document.querySelectorAll<HTMLElement>(".window-bar")].filter((el) => el.getClientRects().length);
  return {
    bars: bars.length,
    barHeight: bars[0]?.getBoundingClientRect().height ?? 0,
    maximize: !!document.querySelector('[data-key="window.maximize"]')?.getClientRects().length,
    edges: !!document.querySelector(".window-edge"),
  };
}
