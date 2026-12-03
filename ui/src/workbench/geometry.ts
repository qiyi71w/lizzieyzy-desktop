// The workbench geometry as one entry: for a workbench size, the panel request, a format and an
// arrangement, where every panel goes, and why the arrangement does not apply when it does not
// (the format is then laid out as it is). Pure, so the workbench, a dialog's draft and a diagram
// of any layout at any size are laid out the same way. The format geometries themselves are in
// layout.ts, the arrangement's in arrangement.ts.
import type { Format, PanelArrangement } from "../contract/generated";
// Imported with their extensions: Node runs this module directly in ui/tests.
import { arrangedLayout, type ArrangementFallback } from "./arrangement.ts";
import {
  cardLayout,
  doubleEngineLayout,
  floatBoardLayout,
  sideLayout,
  workbenchLayout,
  type CardLayout,
  type DualPanels,
  type LayoutRequest,
  type Panels,
  type SidePanels,
} from "./layout.ts";

export interface GeometryInput {
  width: number;
  height: number;
  /** The panels shown and the sizes (panels.ts layoutRequest). */
  request: LayoutRequest;
  format: Format;
  /** The arrangement to lay out; null lays the format out as it is. */
  arrangement: PanelArrangement | null;
  /** 双引擎's status strip height under each board. */
  dualStrip: number;
}

export interface WorkbenchGeometry {
  /** The format laid out as it is, without the arrangement. */
  own: Panels;
  /** The panels before the cards: the arrangement's where it applies, otherwise `own`. */
  layout: Panels;
  /** The cards with every panel clipped to its card; null in 双引擎, which has no panels. */
  cards: CardLayout | null;
  /** The final panel rectangles: in their cards, or 双引擎's left board. */
  panels: Panels;
  /** 思考 / 四方图's square beside the board. */
  side: SidePanels | null;
  /** 双引擎's two boards. */
  dual: DualPanels | null;
  /** The arrangement laid out, or null with the reason it is not (both null: there is none). */
  applied: PanelArrangement | null;
  fallback: ArrangementFallback | null;
}

/** 双引擎 shows its two boards and their status strips only; 四方图 / 思考 put the sub boards or
 *  the raw board in a square beside the main board; 浮动棋盘 keeps the panels only, the main board
 *  being in its own window (LizzieFrame.java:6963-7153); 默认 and 经典 are the locked in-frame
 *  layout (经典 with its large sub board), 精简 the in-frame layout outside isNormalMode
 *  (7176-7180). An arrangement replaces the panels of the format's 停靠栏 wherever it applies and
 *  fits (arrangement.ts); every other part stays where the format has it. */
export function workbenchGeometry(input: GeometryInput): WorkbenchGeometry {
  const { width, height, request, format, arrangement } = input;
  const dual = format === "DoubleEngine" ? doubleEngineLayout(width, height, request.cols, request.rows, input.dualStrip) : null;
  const side = format === "FourSub" || format === "Thinking" ? sideLayout(width, height, request) : null;
  const arranged = arrangement ? arrangedLayout(width, height, request, format, arrangement) : null;
  const own = side
    ?? (format === "FloatBoard"
      ? floatBoardLayout(width, height, request)
      : workbenchLayout(width, height, request, format === "Default" || format === "Classic"));
  const layout = arranged?.panels ?? own;
  const cards = dual ? null : cardLayout(layout, height);
  return {
    own,
    layout,
    cards,
    panels: cards ? cards.panels : { ...layout, board: dual!.left, glass: [], handles: null },
    side,
    dual,
    applied: arranged?.panels ? arrangement : null,
    fallback: arranged?.fallback ?? null,
  };
}
