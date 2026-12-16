// The main board: clicking its intersections, and whether the page shows the core's move.

import type { Observation, Session } from "./session.ts";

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
