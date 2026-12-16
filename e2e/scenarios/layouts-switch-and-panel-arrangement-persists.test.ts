// 布局: 窗口 > 布局 > 经典模式, Alt+4 and Alt+1 switch between the built-in 经典, 思考 and 默认 layouts;
// for each the page shows the core's current layout and definition, and the panels that format
// shows. 窗口 > 面板 > 编辑面板布局… then opens 布局编辑模式: dragging the comment panel's grip into
// the other 停靠栏 moves it in the draft, and 完成 commits that arrangement: the core, the page
// and the settings file hold it, and the next start with the same HOME lays the panels out the
// same way.

import type { LayoutsView, PanelArrangement } from "../../ui/src/contract/generated.ts";
import { scenario } from "../harness/scenario.ts";
import type { Observation, Session } from "../harness/session.ts";

/** The panels each format leaves out, by the page's panel names. */
const HIDDEN: Record<string, string[]> = {
  Default: [],
  Classic: ["comment", "status", "tree"],
  Thinking: ["comment", "status", "sub"],
};
const MOVED = "Comment";

const sideOf = (a: PanelArrangement | null | undefined, panel: string) =>
  a?.left.some((e) => e.panel === panel) ? "left" : a?.right.some((e) => e.panel === panel) ? "right" : null;

/** JSON with object keys in order, so that equal values compare equal however they were built. */
const canonical = (value: unknown): string => JSON.stringify(value, (_, v: unknown) =>
  v && typeof v === "object" && !Array.isArray(v) ? Object.fromEntries(Object.entries(v).sort(([a], [b]) => a.localeCompare(b))) : v);

/** The page shows layout `format` as the core has it: the same current layout, the same format,
 *  panel choices and arrangement, and exactly the panels that format shows. */
function showsLayout(o: Observation, format: string): boolean {
  const core = o.view.settings.layouts;
  const page = o.ui.layouts;
  const shown = o.ui.layout?.shown ?? {};
  const hidden = Object.keys(shown).filter((p) => !shown[p]).sort();
  const parts = (d: typeof core.definition | undefined) => canonical(d && { format: d.format, panels: d.panels, arrangement: d.arrangement });
  return (
    canonical(core.current) === canonical({ BuiltIn: format }) &&
    canonical(page?.current) === canonical(core.current) &&
    parts(page?.definition) === parts(core.definition) &&
    canonical(hidden) === canonical(HIDDEN[format])
  );
}

/** The comment panel is laid out in the `side` 停靠栏: by the core's committed arrangement, the
 *  page's arrangement in effect and where the page draws it beside the board. */
function commentOn(o: Observation, side: "left" | "right", arrangement: PanelArrangement): boolean {
  const rects = o.ui.layout?.rects;
  const comment = rects?.comment;
  const board = rects?.board;
  if (!comment || !board) return false;
  const drawn = comment.x + comment.w <= board.x ? "left" : comment.x >= board.x + board.w ? "right" : null;
  return (
    canonical(o.view.settings.layouts.definition.arrangement) === canonical(arrangement) &&
    canonical(o.ui.layout?.arrangement?.applied) === canonical(arrangement) &&
    o.ui.layout?.edit?.active === false &&
    drawn === side
  );
}

function savedArrangement(s: Session): PanelArrangement | null | undefined {
  const layouts = s.savedSettings()?.layouts as Pick<LayoutsView, "current"> & { built_in?: { format: string; arrangement: PanelArrangement | null }[] } | undefined;
  return layouts?.built_in?.find((l) => l.format === "Default")?.arrangement;
}

scenario("layouts switch and a moved panel stays after a restart", {}, async (s) => {
  await s.waitFor("the default layout shown", (o) => showsLayout(o, "Default"));

  await s.input.click("Menu.window");
  await s.input.click("Menu.layouts");
  await s.input.click("Menu.classicView");
  await s.waitFor("经典 from the menu, the page showing its panels", (o) => showsLayout(o, "Classic"));
  await s.input.key("alt+4");
  await s.waitFor("思考 by Alt+4, the page showing its panels", (o) => showsLayout(o, "Thinking"));
  await s.input.key("alt+1");
  await s.waitFor("默认 by Alt+1, the page showing its panels", (o) => showsLayout(o, "Default"));

  await s.input.click("Menu.window");
  await s.input.click("Menu.panel");
  await s.input.click("Menu.editPanelLayout");
  const editing = await s.waitFor("布局编辑模式 on, the comment panel's grip in the left 停靠栏", (o) => {
    const draft = o.ui.layout?.edit?.draft;
    return o.ui.layout?.edit?.active && sideOf(draft, MOVED) === "left" && o.ui.targets.some((t) => t.key === `panel-grip-${MOVED}`) && o;
  });
  const grip = editing.ui.targets.find((t) => t.key === `panel-grip-${MOVED}`)!;
  const { workbench, rects } = editing.ui.layout!;
  const sub = rects?.sub;
  if (!workbench || !sub) throw new Error("the page report has no workbench or sub board rectangle");
  // Into the right 停靠栏, below the middle of its last panel (the sub board).
  await s.input.drag(grip, { x: workbench.x + sub.x + sub.w / 2, y: workbench.y + sub.y + sub.h * 0.8 });
  const moved = await s.waitFor("the comment panel moved to the right 停靠栏 in the draft", (o) => {
    const draft = o.ui.layout?.edit?.draft;
    return o.ui.layout?.edit?.active && sideOf(draft, MOVED) === "right" && draft;
  });
  if (moved.right.at(-1)?.panel !== MOVED) throw new Error(`the comment panel is not last in the right 停靠栏: ${JSON.stringify(moved)}`);
  await s.input.click("edit-bar-done");
  await s.waitFor("完成 committed the arrangement: core and page lay the comment panel out on the right", (o) => commentOn(o, "right", moved));
  await s.until("the settings file holds the arrangement", async () => canonical(savedArrangement(s)) === canonical(moved));

  await s.input.click("window.close");
  await s.appEnded("closing the main window");
  await s.relaunch();
  await s.waitFor("the next start lays the comment panel out on the right as arranged", (o) => showsLayout(o, "Default") && commentOn(o, "right", moved));
});
