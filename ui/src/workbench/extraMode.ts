// 显示 > 布局模式 (Menu.java:1839-1910), 浮动棋盘模式 (1912-1972), 面板 > 浮动主棋盘 / 浮动小棋盘
// (1367-1401), 自定义布局 (1974-2128) and their Alt shortcuts (Input.java:717-731, 784-829) over the
// layouts (ADR 0002): the core applies a layout and writes every panel change into the current one
// (ApplyLayout, ChooseFloatBoardMode, ToggleIndependentBoard, SetPanelSettings for the window-wide
// flags); this module sizes the window for the built-in 精简 and 浮动棋盘, the other formats
// filling any window (LizzieFrame.java:3284-3535 set a width for every entry), and asks for 双引擎
// after opening a record with secondary analysis (SGFParser.java:127-140). 自定义布局 n is the n-th
// custom layout of the list; its 设置 and 可视化面板设置 open 布局设置 (layoutSettings.ts).
import { getCurrentWindow, LogicalSize } from "@tauri-apps/api/window";
import { registerViewHandler, run, state } from "../app";
import { COMMANDS, type CommandEntry } from "../commands";
import type { FloatBoardModeItem, Format, LayoutId, PanelSettings } from "../contract/generated";
import { confirm } from "../dialogs";
import { t } from "../i18n";
import { holdIndependent } from "./independent";
import { openLayoutSettings } from "./layoutSettings";
import { definition } from "./presentation";

type Fit = "Min" | "FloatBoard";

/** The bounds 简洁模式 and 浮动棋盘模式 give a window that is not maximized, from the workbench
 *  (`#main`) as it is laid out between the window bar, the toolbars and the bottom bar: 简洁模式
 *  makes the workbench square at its shorter side (its board alone then fills it); 浮动棋盘模式 makes
 *  it 65% as wide as it is high (Java's width less the toolbar). The window keeps its position.
 *  A narrower window can wrap the toolbars or the window bar's title onto more rows, which takes
 *  height from the workbench, so the size is measured again once the page has laid it out until
 *  it fits (each pass only narrows the window further, so this ends within a few passes). */
async function fitWindow(fit: Fit): Promise<void> {
  const window = getCurrentWindow();
  if (await window.isMaximized()) return;
  const scale = await window.scaleFactor();
  const main = document.getElementById("main");
  if (!main) return;
  for (let pass = 0; pass < 8; pass++) {
    const inner = (await window.innerSize()).toLogical(scale);
    const [w, h] = [main.clientWidth, main.clientHeight];
    const side = Math.min(w, h);
    const [targetW, targetH] = fit === "Min" ? [side, side] : [Math.trunc(h * 0.65), h];
    if (Math.abs(targetW - w) <= 1 && Math.abs(targetH - h) <= 1) return;
    await window.setSize(new LogicalSize(Math.round(inner.width + targetW - w), Math.round(inner.height + targetH - h)));
    if (!(await laidOut(main, w, h))) return;
  }
}

/** Waits until the workbench's size has changed from `w` x `h` and the page has laid out the new
 *  size (two frames later), up to half a second; false when it did not change (the window's
 *  minimum size, a window manager that refuses). */
async function laidOut(main: HTMLElement, w: number, h: number): Promise<boolean> {
  const frame = () => {
    const { promise, resolve } = Promise.withResolvers<void>();
    requestAnimationFrame(() => resolve());
    return promise;
  };
  const end = performance.now() + 500;
  while (performance.now() < end && main.clientWidth === w && main.clientHeight === h) await frame();
  if (main.clientWidth === w && main.clientHeight === h) return false;
  await frame();
  await frame();
  return true;
}

/** Applies layout `id` (Alt+1..9, the menus). The built-in 精简 and 浮动棋盘 size the window even
 *  when already current, as Java's mode entries always set the bounds. */
export async function applyLayout(id: LayoutId): Promise<void> {
  const result = await holdIndependent(() => run({ type: "ApplyLayout", id }));
  if (result?.type === "Done" || result?.type === "Unchanged") await fitLayoutWindow(id);
}

/** Sizes the window for the built-in 精简 and 浮动棋盘 once layout `id` applied; other layouts
 *  fill any window. */
export async function fitLayoutWindow(id: LayoutId): Promise<void> {
  if ("BuiltIn" in id && (id.BuiltIn === "Min" || id.BuiltIn === "FloatBoard")) await fitWindow(id.BuiltIn);
}

const builtIn = (format: Format) => applyLayout({ BuiltIn: format });

/** switchToCustomMode (LizzieFrame.java:21068-21072): the n-th custom layout of the list; none
 *  does nothing. */
function applyCustomLayout(slot: 1 | 2): void {
  const layout = state.view?.settings.layouts.custom[slot - 1];
  if (layout) void applyLayout({ Custom: layout.id });
}

/** 自定义布局 n's 设置: 布局设置 with the n-th custom layout selected, or the current layout when
 *  there is none. */
function customLayoutSettings(slot: 1 | 2): void {
  const layout = state.view?.settings.layouts.custom[slot - 1];
  openLayoutSettings(layout ? { Custom: layout.id } : undefined);
}

function panels(): PanelSettings | undefined {
  return state.view?.settings.panels;
}

/** 浮动棋盘模式's three items (Menu.java:1912-1972): 浮动主棋盘 applies 浮动棋盘 with the sub board
 *  in the frame and the floating sub board closed; 浮动小棋盘 and 额外浮动棋盘 apply 默认 first
 *  (`defaultMode`). */
async function chooseFloatBoardMode(item: FloatBoardModeItem): Promise<void> {
  const result = await holdIndependent(() => run({ type: "ChooseFloatBoardMode", item }));
  if (item === "MainBoard" && (result?.type === "Done" || result?.type === "Unchanged")) await fitWindow("FloatBoard");
}

/** 面板 > 浮动主棋盘(Alt+Q) (toggleOnlyIndependMainBoard, LizzieFrame.java:3415-3421, 3435-3440):
 *  in 浮动棋盘 back to the built-in 默认 with the floating board toggled; otherwise the built-in
 *  浮动棋盘, whose board is that window. */
async function toggleOnlyFloatMain(): Promise<void> {
  const v = state.view;
  if (!v) return;
  const shown = v.settings.panels.showingIndependentMain;
  await holdIndependent(async () => {
    if (definition(v).format !== "FloatBoard") return void (await run({ type: "ApplyLayout", id: { BuiltIn: "FloatBoard" } }));
    await run({ type: "ApplyLayout", id: { BuiltIn: "Default" } });
    const after = state.view?.settings.panels;
    if (after) await run({ type: "SetPanelSettings", settings: { ...after, showingIndependentMain: !shown } });
  });
}

/** Alt+Q (Input.java:721-722): LizzieFrame.toggleIndependentMainBoard, the window alone. */
function toggleFloatMainWindow(): void {
  const p = panels();
  if (p) void run({ type: "SetPanelSettings", settings: { ...p, showingIndependentMain: !p.showingIndependentMain } });
}

const format = () => state.view && definition(state.view).format;

Object.assign(COMMANDS, {
  "Menu.defaultView": { run: () => void builtIn("Default") },
  "Menu.classicView": { run: () => void builtIn("Classic") },
  "Menu.minView": { run: () => void builtIn("Min") },
  "Menu.extraMode3": { run: () => void builtIn("Thinking"), checked: () => format() === "Thinking" },
  "Menu.extraMode1": { run: () => void builtIn("FourSub"), checked: () => format() === "FourSub" },
  "Menu.extraMode2": { run: () => void builtIn("DoubleEngine"), checked: () => format() === "DoubleEngine" },
  "Menu.indepBothBoard": { run: () => void builtIn("FloatBoard") },
  "Menu.indepMainBoard": { run: () => void chooseFloatBoardMode("MainBoard") },
  "Menu.indepSubBoard": { run: () => void chooseFloatBoardMode("SubBoard") },
  "Menu.indepExtraBoard": { run: () => void chooseFloatBoardMode("ExtraBoard") },
  // Checked as the menu listener marks them (Menu.java:2811-2824).
  "menu.independentMainBoard": { run: () => void toggleOnlyFloatMain(), checked: () => !!panels()?.showingIndependentMain && format() === "FloatBoard" },
  "menu.independentMainBoard2": {
    run: () => void holdIndependent(() => run({ type: "ToggleIndependentBoard", board: "Main" })),
    checked: () => !!panels()?.showingIndependentMain && format() !== "FloatBoard",
  },
  "menu.independentSubBoard": { run: () => void run({ type: "ToggleIndependentBoard", board: "Sub" }), checked: () => !!state.view && definition(state.view).panels.float_sub_board },
  // As an item of its own (the macOS menu bar), 设置 is named by the slot it sets.
  "menu.custom-layout-1": { run: () => applyCustomLayout(1), button: { label: () => t("Menu.customLayoutSet"), run: () => customLayoutSettings(1), item: () => `${t("SetCustomMode.title")} 1` } },
  "menu.custom-layout-2": { run: () => applyCustomLayout(2), button: { label: () => t("Menu.customLayoutSet"), run: () => customLayoutSettings(2), item: () => `${t("SetCustomMode.title")} 2` } },
  "menu.visualizedPanelSettings": { run: () => openLayoutSettings() },
} satisfies Record<string, CommandEntry>);

/** Alt+1..9, Alt+Q and Alt+A (Input.java:717-731, 784-829): Alt+1..7 apply the built-in layouts,
 *  Alt+8 / Alt+9 the first two custom layouts of the list (nothing when there is none). Ctrl+9
 *  switches engines and Ctrl+Q / Ctrl+A belong to other features; Alt+A does nothing while syncing
 *  a board (not in this product). */
export function handleLayoutKey(e: KeyboardEvent): boolean {
  if (!e.altKey || e.metaKey) return false;
  const ctrl = e.ctrlKey;
  const ids: Record<string, string> = {
    Digit1: "Menu.defaultView",
    Digit2: "Menu.classicView",
    Digit3: "Menu.minView",
    Digit4: "Menu.extraMode3",
    Digit5: "Menu.extraMode1",
    Digit6: "Menu.extraMode2",
    Digit7: "Menu.indepBothBoard",
    Digit8: "menu.custom-layout-1",
  };
  if (e.code === "Digit9" && !ctrl) applyCustomLayout(2);
  else if (e.code === "KeyQ" && !ctrl) toggleFloatMainWindow();
  else if (e.code === "KeyA" && !ctrl) void run({ type: "ToggleIndependentBoard", board: "Sub" });
  else if (ids[e.code]) COMMANDS[ids[e.code]].run();
  else return false;
  return true;
}

// SGFParser.loadFile / loadFromString: JOptionPane OK_CANCEL; OK applies the built-in 双引擎.
registerViewHandler((view) => {
  const outcome = view.open_outcome;
  if (outcome?.type !== "Adopted" || !outcome.double_engine_hint) return;
  void confirm(t("SGFParse.doubleEngineHintTitle"), t("SGFParse.doubleEngineHint")).then((ok) => {
    if (ok) void builtIn("DoubleEngine");
  });
});
