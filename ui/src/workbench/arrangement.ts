// The panel 排列 (GLOSSARY.md) as geometry: each format keeps its own fixed parts (the board and
// the column widths of the Java in-frame layout in 默认 / 精简, 经典's middle and main board, 思考 /
// 四方图's squares and graph strip, 浮动棋盘's status strip) and stacks each 停靠栏's shown panels
// by weight, or gives the one reason it cannot apply. Pure functions of their arguments, so a draft
// or a hypothetical arrangement and any workbench size are laid out the same way as the committed one.
import type { ArrangeablePanel, ArrangedPanel, Format, PanelArrangement } from "../contract/generated";
// Imported with its extension: Node runs this module directly in ui/tests.
import { CARD_INSET, classicFrame, edgeZone, floatBoardLayout, inFrame, sideFrame, type InFrame, type LayoutRequest, type Panels, type Rect } from "./layout.ts";

/** Why an arrangement shows as the format as it is: the arrangement is not one of this format
 *  (双引擎 has none) or the format lays out its own way at the moment (经典 without its large sub
 *  board), an enlarged view is on (放大小棋盘 or 放大胜率图 where they change the layout: both in
 *  默认, 精简 and 浮动棋盘, 放大胜率图 in 思考 and 四方图), the window is portrait (no width beside
 *  the board; 浮动棋盘's main window has no board), or a shown panel would get less than its
 *  minimum height or no width (its column has none). */
export type ArrangementFallback = "mode" | "enlarged" | "portrait" | "fit";

export type Side = "left" | "right";

/** A format's 停靠栏 and the panels its arrangement places (Rust Format::docks): 默认, 精简 and
 *  浮动棋盘 one column on each side, where the statistics strip moves with the graph as 胜率; 经典
 *  the column at the far left, 思考 and 四方图 the one at the right, with the 胜率条 on its own
 *  and the graph fixed. 双引擎 has none. */
export interface FormatDocks {
  sides: readonly Side[];
  panels: readonly ArrangeablePanel[];
}

const BESIDE: FormatDocks = { sides: ["left", "right"], panels: ["Captured", "Winrate", "Comment", "SubBoard", "VariationGraph", "CandidateList"] };
const CLASSIC: FormatDocks = { sides: ["left"], panels: ["Captured", "WinrateBar", "CandidateList", "VariationGraph", "Comment"] };
const SIDE: FormatDocks = { sides: ["right"], panels: ["Captured", "WinrateBar", "VariationGraph", "CandidateList", "Comment"] };

export function formatDocks(format: Format): FormatDocks | null {
  switch (format) {
    case "Default": case "Min": case "FloatBoard": return BESIDE;
    case "Classic": return CLASSIC;
    case "Thinking": case "FourSub": return SIDE;
    case "DoubleEngine": return null;
  }
}

/** Whether the request shows an arranged panel in this format. The 胜率条 goes with the graph's
 *  switch in 经典 and with 对局信息's in 思考 / 四方图, as their own layouts draw it; in an
 *  arrangement of 思考 / 四方图 the comment shows beside the list too. */
export function arrangedShown(format: Format, r: LayoutRequest, panel: ArrangeablePanel): boolean {
  switch (panel) {
    case "Captured": return r.showCaptured;
    case "Winrate": return r.showWinrateGraph;
    case "WinrateBar": return format === "Classic" ? r.showWinrateGraph : r.showCaptured;
    case "Comment": return r.showComment;
    case "SubBoard": return r.showSubBoard;
    case "VariationGraph": return r.showVariationGraph;
    case "CandidateList": return r.showListPane;
  }
}

/** The least height of each panel (CSS px of its slot before the card inset, not scaled with the
 *  interface font size). Comment and list are Java's MIN_COMMENT_HEIGHT and
 *  MIN_CANDIDATE_TABLE_HEIGHT; the others were measured where their content stays recognisable.
 *  Winrate's is the graph below the statistics strip, which keeps Java's height (a tenth of the
 *  board); the 胜率条's keeps both percentages above MIN_TEXT and the whole bar even with a card's
 *  inset off it (28 px drawn, percentages at 9.4 px; 36 px drawn between two panels, 12.6 px); the
 *  sub board's is its section, whose height never exceeds the column width. */
export const MIN_HEIGHT: Readonly<Record<ArrangeablePanel, number>> = {
  Captured: 40,
  Winrate: 60,
  WinrateBar: 36,
  Comment: 68,
  SubBoard: 110,
  VariationGraph: 48,
  CandidateList: 36,
};

/** A draggable line between two neighbouring shown panels of a column. `y` is the lower panel's
 *  top; `zone` is the pointer's hot area along the card's hairline, inside the card. */
export interface ArrangementDivider {
  /** Stable `data-name`. */
  name: string;
  column: Side;
  upper: ArrangeablePanel;
  lower: ArrangeablePanel;
  y: number;
  zone: Rect;
}

export type ArrangedOutcome = { panels: Panels; fallback: null } | { panels: null; fallback: ArrangementFallback };

const NONE: Rect = { x: 0, y: 0, w: 0, h: 0 };
const ZONE = 6;
const i = Math.trunc;

/** A column's slot on the workbench and its shown panels, top to bottom. */
interface Column {
  side: Side;
  rect: Rect;
  shown: ArrangedPanel[];
}

/** A format's 停靠栏 at one size: the format's own layout whose fixed parts the arrangement keeps
 *  (`base`), the columns' slots, the statistics strip's height over the graph of 胜率, and 默认's
 *  in-frame geometry, whose board side zones stay. */
interface Docks {
  base: Panels;
  rects: Partial<Record<Side, Rect>>;
  statH: number;
  locked: InFrame | null;
}

interface Frame extends Docks {
  columns: Column[];
}

const EMPTY: Panels = {
  board: NONE,
  captured: NONE,
  stat: NONE,
  graph: NONE,
  comment: NONE,
  ponderingY: 0,
  tree: NONE,
  table: NONE,
  sub: NONE,
  glass: [],
  shown: { captured: false, stat: false, graph: false, comment: false, status: false, tree: false, table: false, sub: false },
  handles: null,
};

/** The 停靠栏 of a format at this size, or why an arrangement cannot use them. 精简 lays the board
 *  out without the dragged shares (useLockedInFrameLayout), as workbenchLayout does. */
function docksFor(width: number, height: number, r: LayoutRequest, format: Format): Docks | ArrangementFallback {
  const subLarge = r.showSubBoard && r.largeSubBoard;
  const graphLarge = r.showWinrateGraph && r.largeWinrateGraph;
  const least = Math.max(r.cols, r.rows) + 5;
  // inFrame's leftover width: none beside the board.
  const portrait = width - Math.max(Math.min(width, height), least) <= 0;
  switch (format) {
    case "Default":
    case "Min": {
      if (subLarge || graphLarge) return "enlarged";
      const locked = format === "Default";
      const frame = inFrame(width, height, locked ? r : { ...r, leftoverLeftShare: null, commentHeightShare: null, variationGraphShare: null });
      if (frame.leftoverWidth <= 0) return "portrait";
      const { board, left, ponderingY } = frame;
      // The status lines stay where Java has them, under the left column and as wide as it.
      const base: Panels = { ...EMPTY, board, ponderingY, status: { x: left.x, y: ponderingY, w: Math.max(0, left.w), h: height - ponderingY } };
      return { base, rects: { left, right: frame.right }, statH: frame.statH, locked: locked ? frame : null };
    }
    case "Classic": {
      // The large sub board is 经典's own (D2): without it 经典 shows as Java lays it out.
      if (!subLarge) return "mode";
      if (portrait) return "portrait";
      const { panels, dock } = classicFrame(width, height, r);
      return { base: panels, rects: { left: dock }, statH: 0, locked: null };
    }
    case "Thinking":
    case "FourSub": {
      // These formats show no sub board, so 放大小棋盘 changes nothing in them.
      if (graphLarge) return "enlarged";
      if (portrait) return "portrait";
      const { panels, dock } = sideFrame(width, height, r);
      return { base: panels, rects: { right: dock }, statH: 0, locked: null };
    }
    case "FloatBoard": {
      if (subLarge || graphLarge) return "enlarged";
      // The main board is in its own window: the columns split the width at 主棋盘/界面位置偏移
      // eighths; the left one ends at the status strip, the right one runs to the foot as Java's
      // right column does. The strip stays as the format has it (floatBoardLayout): where it runs
      // across the window, the format showing nothing on one side, the right column ends above it.
      const base = floatBoardLayout(width, height, r);
      const split = Math.max(0, Math.min(width, i(width / 8) * r.boardPositionProportion));
      const statH = i(Math.max(Math.min(width, height), least) / 10);
      const status = base.status!;
      const foot = r.showStatus && status.x + status.w > split ? base.ponderingY : height;
      const rects = { left: { x: 0, y: 0, w: split, h: base.ponderingY }, right: { x: split, y: 0, w: width - split, h: foot } };
      return { base, rects, statH, locked: null };
    }
    case "DoubleEngine":
      return "mode";
  }
}

/** Whether `a` places each of the format's panels exactly once, in its 停靠栏 only. */
function ofFormat(a: PanelArrangement, docks: FormatDocks): boolean {
  const placed = [...a.left, ...a.right].map((p) => p.panel);
  return (docks.sides.includes("left") || !a.left.length)
    && (docks.sides.includes("right") || !a.right.length)
    && placed.length === docks.panels.length
    && docks.panels.every((p) => placed.includes(p));
}

/** The geometry an arrangement can use, or why it cannot. */
function frameFor(width: number, height: number, r: LayoutRequest, format: Format, a: PanelArrangement): Frame | ArrangementFallback {
  const docks = formatDocks(format);
  if (!docks || !ofFormat(a, docks)) return "mode";
  const d = docksFor(width, height, r, format);
  if (typeof d === "string") return d;
  const columns = docks.sides.map((side): Column => ({ side, rect: d.rects[side] ?? NONE, shown: a[side].filter((p) => arrangedShown(format, r, p.panel)) }));
  if (columns.some((c) => c.shown.length > 0 && c.rect.w <= 0)) return "fit";
  return { ...d, columns };
}

/** The 停靠栏 of `format` at this size whatever the arrangement, or null where none applies: where
 *  an empty one shows its drop zone, and which one a panel's rectangle is in. */
export function dockRects(width: number, height: number, r: LayoutRequest, format: Format): Partial<Record<Side, Rect>> | null {
  const d = docksFor(width, height, r, format);
  return typeof d === "string" ? null : d.rects;
}

/** The shown panels' heights, unrounded: shares of the column by weight, except that the sub
 *  board is never taller than the column is wide; what it does not take goes to the others by
 *  weight, and alone in a column it keeps only its square. */
function heights(shown: readonly ArrangedPanel[], colW: number, colH: number): number[] {
  const sub = shown.findIndex((p) => p.panel === "SubBoard");
  const side = Math.max(0, Math.min(colW, colH));
  if (sub >= 0 && shown.length === 1) return [side];
  const total = shown.reduce((sum, p) => sum + p.weight, 0);
  if (sub >= 0 && (colH * shown[sub].weight) / total > side) {
    const rest = total - shown[sub].weight;
    return shown.map((p, k) => (k === sub ? side : ((colH - side) * p.weight) / rest));
  }
  return shown.map((p) => (colH * p.weight) / total);
}

/** Each shown panel's top and height in whole pixels (the rounded running total of `heights`) and
 *  its unrounded height, which the minimum is checked against. */
function stack(c: Column): { y: number; h: number; exact: number }[] {
  let sum = 0;
  return heights(c.shown, c.rect.w, c.rect.h).map((exact) => {
    const y = c.rect.y + Math.round(sum);
    sum += exact;
    return { y, h: c.rect.y + Math.round(sum) - y, exact };
  });
}

function minHeight(panel: ArrangeablePanel, statH: number): number {
  return panel === "Winrate" ? statH + MIN_HEIGHT.Winrate : MIN_HEIGHT[panel];
}

/** How far a panel's unrounded height may fall short of its minimum by floating-point error alone
 *  (a divider stopped at the minimum stores weights that give back a hair less). */
const SLACK = 1e-6;

/** The workbench with `a` applied at this size, or the reason it shows the format as it is. */
export function arrangedLayout(width: number, height: number, r: LayoutRequest, format: Format, a: PanelArrangement): ArrangedOutcome {
  const f = frameFor(width, height, r, format, a);
  if (typeof f === "string") return { panels: null, fallback: f };
  const { base, columns, locked } = f;
  const rects = new Map<ArrangeablePanel, Rect>();
  const dividers: ArrangementDivider[] = [];
  for (const c of columns) {
    const placed = stack(c);
    for (const [k, p] of c.shown.entries()) {
      if (placed[k].exact < minHeight(p.panel, f.statH) - SLACK) return { panels: null, fallback: "fit" };
      rects.set(p.panel, { x: c.rect.x, y: placed[k].y, w: c.rect.w, h: placed[k].h });
      // A column too narrow for the zone inside its card has no divider (nothing to press).
      if (k === 0 || c.rect.w - 2 * CARD_INSET < 1) continue;
      const upper = c.shown[k - 1].panel;
      const y = placed[k].y;
      dividers.push({
        name: `panel-divider-${upper}-${p.panel}`,
        column: c.side,
        upper,
        lower: p.panel,
        y,
        zone: { x: c.rect.x + CARD_INSET, y: y - ZONE / 2, w: c.rect.w - 2 * CARD_INSET, h: ZONE },
      });
    }
  }
  const rect = (panel: ArrangeablePanel) => rects.get(panel) ?? NONE;
  const shown = (panel: ArrangeablePanel) => arrangedShown(format, r, panel);
  const places = (panel: ArrangeablePanel) => formatDocks(format)!.panels.includes(panel);
  // 胜率 is the statistics strip at its Java height over the graph; the 胜率条 is the strip alone,
  // the graph staying where the format has it.
  const winrate = rect("Winrate");
  const statH = Math.min(f.statH, winrate.h);
  const [stat, graph] = !places("Winrate")
    ? [rect("WinrateBar"), base.graph]
    : rects.has("Winrate")
      ? [{ ...winrate, h: statH }, { ...winrate, y: winrate.y + statH, h: winrate.h - statH }]
      : [NONE, NONE];
  // The board's side zones stay; the drag maps of the two Java seams the dividers replace are unused.
  const handles = locked
    ? {
        left: edgeZone(columns[0].shown.length > 0, true, { ...locked.left, h: height }, locked.board, locked.leftoverWidth),
        right: edgeZone(columns[1].shown.length > 0, false, locked.right, locked.board, locked.leftoverWidth),
        commentTop: null,
        variationList: null,
        leftoverWidth: locked.leftoverWidth,
        boardX: locked.board.x,
        boardWidth: locked.board.w,
        commentSplitBottom: 0,
        commentSplitH: 0,
        commentSeamY: 0,
        variationContainerH: 0,
        variationTop: 0,
        variationSeamY: 0,
      }
    : null;
  return {
    fallback: null,
    panels: {
      ...base,
      captured: rect("Captured"),
      stat,
      graph,
      comment: rect("Comment"),
      tree: rect("VariationGraph"),
      table: rect("CandidateList"),
      sub: places("SubBoard") ? rect("SubBoard") : base.sub,
      shown: {
        captured: shown("Captured"),
        stat: shown(places("Winrate") ? "Winrate" : "WinrateBar"),
        graph: r.showWinrateGraph,
        comment: shown("Comment"),
        status: r.showStatus && format !== "Thinking" && format !== "FourSub",
        tree: shown("VariationGraph"),
        table: shown("CandidateList"),
        sub: places("SubBoard") ? shown("SubBoard") : base.shown.sub,
      },
      handles,
      arranged: { dividers },
    },
  };
}

/** The least t in (0, 1) for which `pred` holds, `pred` being false then true along t; 1 when it
 *  never does. */
function first(pred: (t: number) => boolean): number {
  let [lo, hi] = [0, 1];
  for (let n = 0; n < 48; n++) {
    const mid = (lo + hi) / 2;
    if (pred(mid)) hi = mid;
    else lo = mid;
  }
  return hi;
}

/** How close to 0 and 1 a share is probed, and the least height change that is not rounding. */
const EDGE = 1e-9;

interface DividerShares {
  /** The index of the upper panel in its column's shown panels. */
  k: number;
  /** Upper's share of the pair's weight in `a`. */
  now: number;
  /** The column's heights and the divider's y with upper's share t of the pair's weight. */
  at(t: number): { heights: number[]; divider: number };
  /** The shares the divider can take: every shown panel of the column at least its minimum height
   *  (with what the sub board does not take given to the others), and the sub board given no
   *  more weight than brings it to the column width or than it has now. Null when there is none. */
  range: [number, number] | null;
  /** `a` with upper's share t of the pair's weight. */
  apply(t: number): PanelArrangement;
}

/** The divider below `upper` of `a` at this size as upper's share t of the two panels' weight
 *  (their sum stays), or null when the arrangement does not apply or `upper` has no divider below
 *  it. */
function dividerShares(width: number, height: number, r: LayoutRequest, format: Format, a: PanelArrangement, upper: ArrangeablePanel): DividerShares | null {
  const f = frameFor(width, height, r, format, a);
  if (typeof f === "string") return null;
  const c = f.columns.find((col) => col.shown.some((p) => p.panel === upper));
  const k = c ? c.shown.findIndex((p) => p.panel === upper) : -1;
  if (!c || k < 0 || k + 1 >= c.shown.length) return null;
  const lower = c.shown[k + 1].panel;
  const sum = c.shown[k].weight + c.shown[k + 1].weight;
  const now = c.shown[k].weight / sum;
  const at = (t: number) => {
    const shown = c.shown.map((p, j) => (j === k ? { ...p, weight: sum * t } : j === k + 1 ? { ...p, weight: sum * (1 - t) } : p));
    const hs = heights(shown, c.rect.w, c.rect.h);
    return { heights: hs, divider: c.rect.y + hs.slice(0, k + 1).reduce((s, h) => s + h, 0) };
  };
  // Every height is monotone in t: upper's grows and lower's shrinks; the others stay, except
  // that when the sub board is one of the two and at the column width they share what it leaves,
  // which grows with t when it is the upper one and shrinks when it is the lower. So each
  // panel's minimum bounds t on one side, at the edge of a monotone predicate.
  let [lo, hi] = [0, 1];
  const [h0, h1] = [at(EDGE).heights, at(1 - EDGE).heights];
  for (const [j, p] of c.shown.entries()) {
    const min = minHeight(p.panel, f.statH);
    if (h1[j] - h0[j] > EDGE) lo = Math.max(lo, first((t) => at(t).heights[j] >= min));
    else if (h0[j] - h1[j] > EDGE) hi = Math.min(hi, first((t) => at(t).heights[j] < min));
    else if (h0[j] < min - SLACK) lo = 1;
  }
  // A sub board at the column width: more weight would only be given back to its neighbours.
  // Weight it already has beyond that stays within reach, so the current share is never cut off.
  const side = Math.max(0, Math.min(c.rect.w, c.rect.h));
  if (upper === "SubBoard") hi = Math.min(hi, Math.max(now, first((t) => at(t).heights[k] >= side)));
  if (lower === "SubBoard") lo = Math.max(lo, Math.min(now, first((t) => at(t).heights[k + 1] < side)));
  const apply = (t: number): PanelArrangement => {
    const weight = (p: ArrangedPanel): ArrangedPanel =>
      p.panel === upper ? { ...p, weight: sum * t } : p.panel === lower ? { ...p, weight: sum * (1 - t) } : p;
    return { left: a.left.map(weight), right: a.right.map(weight) };
  };
  return { k, now, at, range: lo < 1 && lo <= hi ? [lo, hi] : null, apply };
}

/** `a` with the divider below `upper` moved to `y` (workbench coordinates) at this size: only the
 *  two panels beside it change weight and their sum stays. The divider stops where any panel of
 *  its column would go below its minimum height and where the sub board would grow past the
 *  column width. Unchanged when the divider cannot go towards `y` at all, the arrangement does
 *  not apply or `upper` has no divider below it. */
export function moveDivider(width: number, height: number, r: LayoutRequest, format: Format, a: PanelArrangement, upper: ArrangeablePanel, y: number): PanelArrangement {
  const d = dividerShares(width, height, r, format, a, upper);
  if (!d?.range) return a;
  const [lo, hi] = d.range;
  const t = Math.max(lo, Math.min(hi, first((s) => d.at(s).divider >= y)));
  // A share that leaves the divider where it is (a sub board at the column width keeps it there)
  // would only move the heights of the panels around it.
  return Math.abs(d.at(t).divider - d.at(d.now).divider) < EDGE ? a : d.apply(t);
}

/** `a` with the two panels beside the divider below `upper` as near the same height as that
 *  divider can bring them at this size (moveDivider's limits), so the result always fits and is
 *  never further from even than `a`: 布局编辑模式's double-click. */
export function equalizeDivider(width: number, height: number, r: LayoutRequest, format: Format, a: PanelArrangement, upper: ArrangeablePanel): PanelArrangement {
  const d = dividerShares(width, height, r, format, a, upper);
  if (!d?.range) return a;
  const [lo, hi] = d.range;
  // Upper's height less lower's grows with t, so the share nearest to even is its zero clamped.
  const even = first((t) => {
    const hs = d.at(t).heights;
    return hs[d.k] >= hs[d.k + 1];
  });
  const t = Math.max(lo, Math.min(hi, even));
  return Math.abs(t - d.now) < EDGE ? a : d.apply(t);
}
