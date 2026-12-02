// 显示 > 自定义布局1/2 (Alt+8 / Alt+9, Menu.java:1974-2128) and their 设置 buttons, and 面板 >
// 可视化面板设置 (Menu.visualizedPanelSettings) over the layouts (ADR 0002): 自定义布局 n is the
// n-th custom layout of the list, applied by the core and src-tauri (which also places the windows
// of one that restores them); SetCustomMode (SetCustomMode.java) edits a definition live as
// grouped rows (engine/controls.ts), 确定 saves it into that layout (可视化面板设置: the current
// one) and applies it, and 取消 shows the saved one again.
import { getCurrentWindow } from "@tauri-apps/api/window";
import { run, state } from "../app";
import type { CustomLayout, LayoutId, LayoutsDraft, WindowPlacement, WorkbenchView } from "../contract/generated";
import { formPanel } from "../dialogs";
import { button, footer, primaryButton, row, switchRow } from "../engine/controls";
import { t } from "../i18n";
import "../display/dialogs.css";
import { applyLayout } from "./extraMode";
import { holdIndependent } from "./independent";
import { listShown, presentation, setPresentationDraft, type Presentation } from "./presentation";

/** The main window's outer bounds in physical pixels, as Config.saveCustomMode records the frame
 *  (`main-frame-position`, `main-frame-maxsize`). */
async function framePlacement(): Promise<WindowPlacement> {
  const w = getCurrentWindow();
  const [pos, size, maximized] = await Promise.all([w.outerPosition(), w.outerSize(), w.isMaximized()]);
  return { x: pos.x, y: pos.y, width: size.width, height: size.height, maximized };
}

/** The n-th custom layout of the list (Alt+8 / Alt+9), if there is one. */
function customAt(v: WorkbenchView, slot: 1 | 2): CustomLayout | null {
  return v.settings.layouts.custom[slot - 1] ?? null;
}

/** switchToCustomMode (LizzieFrame.java:21068-21072): no such layout does nothing. */
export function applyCustomLayout(slot: 1 | 2): void {
  const layout = state.view && customAt(state.view, slot);
  if (layout) void applyLayout({ Custom: layout.id });
}

/** Every layout as it is saved, with `selected` to apply: the draft 保存设置 starts from. */
export function savedLayouts(v: WorkbenchView, selected: LayoutId): LayoutsDraft {
  const { built_in, custom } = v.settings.layouts;
  return { built_in: built_in.map((b) => b.definition), custom: custom.map((c) => ({ ...c })), selected };
}

let openDialog = false;

/** SetCustomMode(index, isSetCustom): `slot` null is 可视化面板设置, which edits the current layout. */
export function openSetCustomMode(slot: 1 | 2 | null): void {
  const v = state.view;
  if (!v || openDialog) return;
  openDialog = true;
  // The dialog stops pondering while it is open and resumes it afterwards (oriPondering).
  const pondering = v.engine.analysing;
  if (pondering) void run({ type: "ToggleAnalysis" });
  const committed = presentation(v);
  const target = slot === null ? null : customAt(v, slot);
  // The draft owns its panels: the committed projection is never written (no such layout yet
  // starts from the current one).
  const loaded: Presentation = target ? { ...target.definition, floatMain: committed.floatMain || target.definition.format === "FloatBoard" } : committed;
  const d: Presentation = { ...loaded, panels: { ...loaded.panels }, sizes: { ...loaded.sizes } };
  const p = d.panels;
  const show = () => setPresentationDraft({ ...d, panels: { ...p }, sizes: { ...d.sizes } });
  show();

  // Three untitled groups of rows: the panels, their sizes and the board position, the floating
  // boards. Each panel is a switch row, the board position a slider row; keys number the rows.
  const body = document.createElement("div");
  body.className = "custom-layout";
  const groups = [0, 1, 2].map(() => {
    const g = document.createElement("div");
    g.className = "custom-layout-group";
    body.append(g);
    return g;
  });
  let group = groups[0];
  let rows = 0;
  const box = (text: string, checked: boolean, change: (on: boolean) => void, tooltip?: string) => {
    const { row: r, input: c } = switchRow(group, text, "", checked);
    r.htmlFor = c.id = c.dataset.key = `custom-mode-${rows++}`;
    if (tooltip) r.title = c.title = tooltip;
    c.addEventListener("change", () => {
      change(c.checked);
      show();
    });
    return c;
  };
  // 双引擎 shows no comment; 思考 and 四方图 only start without one (their initial definitions).
  const autoHidden = () => d.format === "DoubleEngine";
  const commentTip = () => (autoHidden() ? t("LizzieConfig.title.showComment.autoHidden.tooltip") : t("SetCustomMode.commentPanel.tooltip"));

  const subBoard = box(t("SetCustomMode.subBoard"), p.sub_board, (on) => {
    p.sub_board = on;
    if (!on) bigSubBoard.checked = false;
  });
  const winrate = box(t("SetCustomMode.winratePanel"), p.winrate_graph, (on) => {
    p.winrate_graph = on;
    if (!on) {
      bigWinrate.checked = false;
      if (!bigSubBoard.checked) slider.disabled = false;
    }
  });
  // syncCommentPanelControl (SetCustomMode.java:436-445).
  const comment = box(t("SetCustomMode.commentPanel"), p.comment, (on) => {
    p.comment = on && !autoHidden();
    syncComment();
  }, commentTip());
  const syncComment = () => {
    comment.checked = p.comment;
    comment.disabled = autoHidden();
    (comment.closest(".ds-row") as HTMLElement).title = comment.title = commentTip();
  };
  syncComment();
  box(t("SetCustomMode.variationPanel"), p.variation_graph, (on) => {
    p.variation_graph = on;
  });
  // Config.toggleShowListPane: showing the list leaves 大胜率图; from 双引擎 it shows in the
  // built-in 默认 layout (LizzieFrame.defaultMode).
  const list = box(t("SetCustomMode.listPanel"), p.list, (on) => {
    if (listShown(d.format, p) !== on) {
      p.list = on;
      if (on && d.format !== "FloatBoard" && d.format !== "Thinking" && d.format !== "FourSub") {
        if (d.format === "DoubleEngine") {
          const base = v.settings.layouts.built_in.find((b) => b.format === "Default")!.definition;
          Object.assign(d, { format: base.format, arrangement: base.arrangement, sizes: { ...base.sizes } });
          Object.assign(p, base.panels, { list: true });
        }
        p.large_winrate_graph = false;
      }
    }
    if (listShown(d.format, p)) {
      bigWinrate.checked = false;
      if (!bigSubBoard.checked) slider.disabled = false;
    }
  });
  box(t("SetCustomMode.informationPanel"), p.captured, (on) => {
    p.captured = on;
  });
  box(t("SetCustomMode.statusPanel"), p.status, (on) => {
    p.status = on;
  });
  group = groups[1];
  const bigSubBoard = box(t("SetCustomMode.bigSubBoard"), p.sub_board && p.large_sub_board, (on) => {
    p.large_sub_board = on;
    if (on) {
      p.sub_board = true;
      bigWinrate.checked = false;
      subBoard.checked = true;
      slider.disabled = true;
    } else if (!bigWinrate.checked) slider.disabled = false;
  });
  const bigWinrate = box(t("SetCustomMode.bigWinrate"), p.winrate_graph && p.large_winrate_graph, (on) => {
    p.large_winrate_graph = on;
    if (on) {
      p.large_sub_board = false;
      p.winrate_graph = true;
      bigSubBoard.checked = false;
      list.checked = false;
      p.list = false;
      winrate.checked = true;
      slider.disabled = true;
    } else slider.disabled = false;
  });
  // JSlider 0..8 with snapping ticks.
  const slider = document.createElement("input");
  slider.type = "range";
  slider.min = "0";
  slider.max = "8";
  slider.step = "1";
  slider.value = String(d.sizes.boardPositionProportion);
  slider.addEventListener("input", () => {
    d.sizes = { ...d.sizes, boardPositionProportion: Number(slider.value), leftoverLeftShare: null };
    show();
  });
  slider.id = slider.dataset.key = `custom-mode-${rows++}`;
  row(group, t("SetCustomMode.sldBoardPositionProportion"), "", slider);
  group = groups[2];
  // EngineManager.publishExtraMode: the format changes without its initial panels. Off keeps the
  // format the dialog opened with unless that was 浮动棋盘, which becomes 默认; the arrangement goes
  // where the new format cannot use it (默认, 精简 and 浮动棋盘 share theirs).
  const twoColumns = (f: Presentation["format"]) => f === "Default" || f === "Min" || f === "FloatBoard";
  const floatMain = box(t("SetCustomMode.floatMainBoard"), d.format === "FloatBoard", (on) => {
    d.format = on ? "FloatBoard" : loaded.format === "FloatBoard" ? "Default" : loaded.format;
    d.arrangement = d.format === loaded.format || (twoColumns(d.format) && twoColumns(loaded.format)) ? loaded.arrangement : null;
    d.floatMain = on;
    for (const c of [bigWinrate, bigSubBoard]) {
      if (on) c.checked = false;
      c.disabled = on;
    }
    syncComment();
  });
  const floatSub = box(t("SetCustomMode.floatSubBoard"), p.float_sub_board, (on) => {
    p.float_sub_board = on;
    p.sub_board = !on;
    subBoard.checked = !on;
    subBoard.disabled = on;
  });
  if (floatMain.checked) {
    for (const c of [bigWinrate, bigSubBoard]) {
      c.checked = false;
      c.disabled = true;
    }
  }
  if (floatSub.checked) {
    subBoard.checked = false;
    subBoard.disabled = true;
  }
  if (listShown(d.format, p)) bigWinrate.checked = false;
  if (p.winrate_graph && p.large_winrate_graph) list.checked = false;
  if ((p.sub_board && p.large_sub_board) || (p.winrate_graph && p.large_winrate_graph)) slider.disabled = true;

  const ok = primaryButton(t("SetKataEngines.btnApply"), () => {});
  ok.dataset.key = "custom-mode.ok";
  const cancel = button(t("SetKataEngines.btnCancel"), () => {});
  cancel.dataset.key = "custom-mode.cancel";
  footer(body, { primary: ok, cancel });

  let confirmed = false;
  const finish = async () => {
    // A failed save keeps the dialog and its draft for another 确定 or 取消.
    if (confirmed && !(await commit(d, slot))) {
      confirmed = false;
      return false;
    }
    setPresentationDraft(null);
    openDialog = false;
    if (pondering) void run({ type: "ToggleAnalysis" });
    return true;
  };
  const dialog = formPanel(slot === null ? t("VisualizedPanelSettings.title") : `${t("SetCustomMode.title")}${slot}`, body, finish);
  ok.onclick = () => {
    confirmed = true;
    void dialog.close();
  };
  // 取消, Escape and the close box show the saved layout again (restoreTempConfig).
  cancel.onclick = () => void dialog.close();
}

/** 确定: the definition saved into its layout and that layout applied, as one core operation.
 *  可视化面板设置 saves into the current layout, a built-in one of another format into that
 *  format's; 自定义布局 n into the n-th custom layout with the windows where they are now
 *  (Config.saveCustomMode), a new one named 自定义布局 n that restores them. Whether it was saved. */
async function commit(d: Presentation, slot: 1 | 2 | null): Promise<boolean> {
  const v = state.view;
  if (!v) return false;
  const { floatMain: _, ...definition } = d;
  let draft: LayoutsDraft;
  if (slot === null) {
    const current = v.settings.layouts.current;
    const id: LayoutId = "BuiltIn" in current ? { BuiltIn: definition.format } : current;
    draft = savedLayouts(v, id);
    if ("BuiltIn" in id) draft.built_in = draft.built_in.map((b) => (b.format === definition.format ? definition : b));
    else draft.custom = draft.custom.map((c) => (c.id === id.Custom ? { ...c, definition } : c));
  } else {
    const windows = {
      window: await framePlacement(),
      float_main_window: v.settings.independent_main_board,
      float_sub_window: v.settings.independent_sub_board,
    };
    const existing = customAt(v, slot);
    const layout: CustomLayout = existing
      ? { ...existing, definition, ...windows }
      : { id: Math.max(1, v.settings.layouts.next_custom_id), name: `${t("Menu.customLayout")} ${slot}`, definition, restore_window: true, ...windows };
    draft = savedLayouts(v, { Custom: layout.id });
    draft.custom = existing ? draft.custom.map((c) => (c.id === layout.id ? layout : c)) : [...draft.custom, layout];
  }
  const result = await holdIndependent(() => run({ type: "SaveLayouts", draft }));
  return result?.type === "Done" || result?.type === "Unchanged";
}
