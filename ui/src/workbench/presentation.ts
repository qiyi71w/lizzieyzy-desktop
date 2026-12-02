// What the workbench lays out: the current layout's definition (布局定义, committed in the core),
// or while 布局设置 (layoutSettings.ts) is open, the selected layout's uncommitted draft, so the
// frame and the floating boards preview it (as Java's SetCustomMode showed each checkbox at once).
// The draft is a UI layer over the core projection; only 保存设置 commits it, and 取消 shows the
// committed definition again.
import type { Format, LayoutDefinition, LayoutPanels, WorkbenchView } from "../contract/generated";

/** A definition as laid out, with whether the floating main board's window shows. */
export interface Presentation extends LayoutDefinition {
  floatMain: boolean;
}

let draft: Presentation | null = null;
let changed: () => void = () => {};

/** The draft shown instead of the committed presentation, or null to show the view again. */
export function setPresentationDraft(next: Presentation | null): void {
  draft = next;
  changed();
}

export function presentationDraft(): Presentation | null {
  return draft;
}

/** Called when the draft changes, so the workbench repaints. */
export function onPresentationChange(repaint: () => void): void {
  changed = repaint;
}

/** The current layout's committed definition. */
export function definition(v: WorkbenchView): LayoutDefinition {
  return v.settings.layouts.definition;
}

/** The current layout's committed format (engine behaviour follows it, not a dialog's draft). */
export function format(v: WorkbenchView): Format {
  return v.settings.layouts.definition.format;
}

export function presentation(v: WorkbenchView): Presentation {
  return draft ?? { ...definition(v), floatMain: v.settings.panels.showingIndependentMain };
}

/** Config.showListPane() (Config.java:2538-2546): the list is kept in 四方图 / 思考 / 浮动棋盘;
 *  beside the board 大胜率图 hides it without forgetting it; 双引擎 has none. */
export function listShown(format: Format, p: LayoutPanels): boolean {
  if (!p.list) return false;
  if (format === "FourSub" || format === "Thinking" || format === "FloatBoard") return true;
  return format !== "DoubleEngine" && !p.large_winrate_graph;
}

/** Whether the status lines are drawn: 简洁模式 never draws them (`!isMinMode()`,
 *  LizzieFrame.java:7459-7532); 经典 starts with them off (its initial definition). */
export function statusShown(format: Format, p: LayoutPanels): boolean {
  return p.status && format !== "Min";
}
