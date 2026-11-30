// 显示 > 布局模式 (Menu.java:1839-1910), 浮动棋盘模式 (1912-1972), 面板 > 浮动主棋盘 / 浮动小棋盘
// (1367-1401), 自定义布局 (1974-2128) and their Alt shortcuts (Input.java:717-731, 784-829): the
// core switches the mode and its panels (SetExtraMode, SetClassicMode, ToggleIndependentBoard,
// SetPanelSettings for Java's raw flag changes); this module sizes the window for 简洁模式 and
// 浮动棋盘模式, the layouts of the other modes filling any window (LizzieFrame.java:3284-3535 set
// a width for every entry), and asks for 双引擎模式 after opening a record with secondary
// analysis (SGFParser.java:127-140).
import { getCurrentWindow, LogicalSize } from "@tauri-apps/api/window";
import { registerViewHandler, run, state } from "../app";
import { COMMANDS, type CommandEntry } from "../commands";
import type { ExtraMode, PanelSettings } from "../contract/generated";
import { confirm } from "../dialogs";
import { t } from "../i18n";
import { applyCustomLayout, openSetCustomMode } from "./customLayout";
import { holdIndependent } from "./independent";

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

/** A user's layout choice. 简洁模式 and 浮动棋盘模式 size the window even when the mode was already
 *  chosen, as Java's mode entries always set the bounds. */
export async function setExtraMode(mode: ExtraMode): Promise<void> {
  const result = await holdIndependent(() => run({ type: "SetExtraMode", mode }));
  if ((mode === "Min" || mode === "FloatBoard") && (result?.type === "Done" || result?.type === "Unchanged")) await fitWindow(mode);
}

function panels(): PanelSettings | undefined {
  return state.view?.settings.panels;
}

/** 浮动棋盘模式 > 浮动主棋盘: independentBoardMode(true) (SetExtraMode(FloatBoard)'s panels with the
 *  in-frame sub board kept), then the floating sub board closes. */
async function floatMainOnly(): Promise<void> {
  const p = panels();
  if (!p) return;
  await holdIndependent(async () => {
    await run({ type: "SetExtraMode", mode: "FloatBoard" });
    await run({
      type: "SetPanelSettings",
      settings: { ...p, showWinrateGraph: true, showComment: true, showCaptured: true, showVariationGraph: true, showListPane: true, showSubBoard: true, showingIndependentMain: true, showingIndependentSub: false },
    });
  });
  await fitWindow("FloatBoard");
}

/** 浮动棋盘模式 > 浮动小棋盘: the in-frame sub board toggles, the floating sub board opens and the
 *  floating main board closes; the mode is unchanged. */
function floatSubOnly(): void {
  const p = panels();
  if (p) void run({ type: "SetPanelSettings", settings: { ...p, showSubBoard: !p.showSubBoard, showingIndependentSub: true, showingIndependentMain: false } });
}

/** 浮动棋盘模式 > 额外浮动棋盘: defaultMode, then both floating boards open. */
async function extraFloatBoards(): Promise<void> {
  const p = panels();
  if (!p) return;
  await holdIndependent(async () => {
    await run({ type: "SetExtraMode", mode: "Normal" });
    await run({
      type: "SetPanelSettings",
      settings: { ...p, classicMode: false, showSubBoard: true, showListPane: true, showWinrateGraph: true, showComment: true, showCaptured: true, showVariationGraph: true, largeSubBoard: false, largeWinrateGraph: false, showingIndependentMain: true, showingIndependentSub: true },
    });
  });
}

/** 面板 > 浮动主棋盘(Alt+Q) (toggleOnlyIndependMainBoard, LizzieFrame.java:3415-3421, 3435-3440):
 *  in 浮动棋盘模式 back to the raw Normal mode with the floating board toggled; otherwise the raw
 *  浮动棋盘模式 with the floating board shown and the other panels as they are. */
async function toggleOnlyFloatMain(): Promise<void> {
  const v = state.view;
  if (!v) return;
  const p = v.settings.panels;
  await holdIndependent(async () => {
    if (v.settings.extra_mode === "FloatBoard") {
      // ToggleIndependentBoard leaves 浮动棋盘模式 for Normal with the window kept open.
      if (p.showingIndependentMain) {
        await run({ type: "ToggleIndependentBoard", board: "Main" });
        const after = state.view?.settings.panels ?? p;
        await run({ type: "SetPanelSettings", settings: { ...after, showingIndependentMain: false } });
      } else {
        await run({ type: "ToggleIndependentBoard", board: "Main" });
        await run({ type: "ToggleIndependentBoard", board: "Main" });
      }
    } else {
      await run({ type: "SetExtraMode", mode: "FloatBoard" });
      await run({ type: "SetPanelSettings", settings: { ...p, showingIndependentMain: true } });
    }
  });
}

/** Alt+Q (Input.java:721-722): LizzieFrame.toggleIndependentMainBoard, the window alone. */
function toggleFloatMainWindow(): void {
  const p = panels();
  if (p) void run({ type: "SetPanelSettings", settings: { ...p, showingIndependentMain: !p.showingIndependentMain } });
}

const mode = () => state.view?.settings.extra_mode;

Object.assign(COMMANDS, {
  "Menu.defaultView": { run: () => void setExtraMode("Normal") },
  // LizzieFrame.classicMode.
  "Menu.classicView": { run: () => void run({ type: "SetClassicMode" }) },
  "Menu.minView": { run: () => void setExtraMode("Min") },
  "Menu.extraMode3": { run: () => void setExtraMode("Thinking"), checked: () => mode() === "Thinking" },
  "Menu.extraMode1": { run: () => void setExtraMode("FourSub"), checked: () => mode() === "FourSub" },
  "Menu.extraMode2": { run: () => void setExtraMode("DoubleEngine"), checked: () => mode() === "DoubleEngine" },
  "Menu.indepBothBoard": { run: () => void setExtraMode("FloatBoard") },
  "Menu.indepMainBoard": { run: () => void floatMainOnly() },
  "Menu.indepSubBoard": { run: floatSubOnly },
  "Menu.indepExtraBoard": { run: () => void extraFloatBoards() },
  // Checked as the menu listener marks them (Menu.java:2811-2824).
  "menu.independentMainBoard": { run: () => void toggleOnlyFloatMain(), checked: () => !!panels()?.showingIndependentMain && mode() === "FloatBoard" },
  "menu.independentMainBoard2": {
    run: () => void holdIndependent(() => run({ type: "ToggleIndependentBoard", board: "Main" })),
    checked: () => !!panels()?.showingIndependentMain && mode() !== "FloatBoard",
  },
  "menu.independentSubBoard": { run: () => void run({ type: "ToggleIndependentBoard", board: "Sub" }), checked: () => !!panels()?.showingIndependentSub },
  // As an item of its own (the macOS menu bar), 设置 is named by the dialog it opens and the slot.
  "menu.custom-layout-1": { run: () => applyCustomLayout(1), button: { label: () => t("Menu.customLayoutSet"), run: () => openSetCustomMode(1), item: () => `${t("SetCustomMode.title")} 1` } },
  "menu.custom-layout-2": { run: () => applyCustomLayout(2), button: { label: () => t("Menu.customLayoutSet"), run: () => openSetCustomMode(2), item: () => `${t("SetCustomMode.title")} 2` } },
  "menu.visualizedPanelSettings": { run: () => openSetCustomMode(null) },
} satisfies Record<string, CommandEntry>);

/** Alt+1..9, Alt+Q and Alt+A (Input.java:717-731, 784-829). Ctrl+9 switches engines and Ctrl+Q /
 *  Ctrl+A belong to other features; Alt+A does nothing while syncing a board (not in this product). */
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

// SGFParser.loadFile / loadFromString: JOptionPane OK_CANCEL; OK switches to 双引擎模式.
registerViewHandler((view) => {
  const outcome = view.open_outcome;
  if (outcome?.type !== "Adopted" || !outcome.double_engine_hint) return;
  void confirm(t("SGFParse.doubleEngineHintTitle"), t("SGFParse.doubleEngineHint")).then((ok) => {
    if (ok) void setExtraMode("DoubleEngine");
  });
});
