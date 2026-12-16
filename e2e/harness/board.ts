// Board points for scenarios that play on the main board: where a point is on the page, which
// points are free in the core's position, and how a point is written in SGF.

import type { Point as BoardPoint, WorkbenchView } from "../../ui/src/contract/generated.ts";
import type { Point } from "./input.ts";
import type { UiReport } from "./report.ts";

/** The client point of board point `p` on the main board, from the page report's geometry. */
export function boardClientPoint(ui: UiReport, p: BoardPoint): Point {
  const board = ui.geometry?.board;
  if (!board) throw new Error("the page report has no board geometry");
  return { x: board.x + p.x * board.square, y: board.y + p.y * board.square };
}

/** Whether board point `p` is empty in the core's current position. */
export function isFree(view: WorkbenchView, p: BoardPoint): boolean {
  return view.position.stones[p.y * view.document.size.width + p.x] === null;
}

/** `p` as an SGF point (`pd`). */
export function sgfPoint(p: BoardPoint): string {
  return String.fromCharCode(97 + p.x, 97 + p.y);
}
