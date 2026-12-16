// The main board for scenarios that play on it: where a point is on the page, clicking it, which
// points are free in the core's position, how a point is written in SGF, and whether the page
// shows the core's move.

import type { Point as BoardPoint, WorkbenchView } from "../../ui/src/contract/generated.ts";
import type { Point } from "./input.ts";
import type { UiReport } from "./report.ts";
import type { Observation, Session } from "./session.ts";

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

/** Clicks the main board's intersection `point` (0-based column and row from the top left). */
export async function clickBoard(s: Session, point: { x: number; y: number }): Promise<void> {
  const board = await s.until("the main board drawn", async () => (await s.ui()).geometry?.board, 10_000);
  await s.input.clickAt({ x: board.x + point.x * board.square, y: board.y + point.y * board.square });
}

/** The page shows the core's current move: it applied the core's node, and its board marks the
 *  same last move (no mark at the root). */
export function pageShowsCurrent(o: Observation): boolean {
  const marker = o.ui.display.board?.lastMoveMarker ?? null;
  const last = o.view.position.last_action?.point ?? null;
  return o.ui.view?.node === o.view.position.node && (marker === null ? last === null : marker.x === last?.x && marker.y === last?.y);
}
