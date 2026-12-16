// A record opened through the menu's Open and the native file chooser shows with its title and
// move count; browsing with the arrow keys, End, Home and a click on the win-rate graph moves the
// core's current move, and the page shows the same move.

import { scenario } from "../harness/scenario.ts";
import type { Observation } from "../harness/session.ts";

/** A 61-move record of the core tests, with stored analysis so the graph has a point per move. */
const RECORD = "crates/lizzie-core/tests/fixtures/strength/seed12-kata-61.sgf";
const FILE = "seed12-kata-61.sgf";
const MOVES = 61;

/** The page shows the core's current move: it applied the core's node, and its board marks the
 *  same last move (no mark at the root). */
function pageShowsCurrent(o: Observation): boolean {
  const marker = o.ui.display.board?.lastMoveMarker ?? null;
  const last = o.view.position.last_action?.point ?? null;
  return o.ui.view?.node === o.view.position.node && (marker === null ? last === null : marker.x === last?.x && marker.y === last?.y);
}

scenario("open a record through the file chooser and browse it", {}, async (s) => {
  const path = s.fixture(RECORD);
  await s.input.click("Menu.fileMenu");
  await s.input.click("Menu.open");
  await s.input.chooseFile(path);
  await s.waitFor(`${FILE} open with its title and ${MOVES} moves`, (o) => {
    const graphMoves = Math.max(0, ...(o.ui.graph?.points.map((p) => p.move) ?? []));
    return (
      o.view.document.file_name === FILE &&
      o.view.position.line_end === MOVES &&
      o.ui.view?.document === o.view.document.id &&
      o.ui.windowBar.game.includes(FILE) &&
      o.ui.title.includes(FILE) &&
      graphMoves === MOVES
    );
  });

  const at = (move: number, how: string) =>
    s.waitFor(`${how}: move ${move} in the core and on the page`, (o) => o.view.position.move_number === move && pageShowsCurrent(o));

  await at(0, "opened at the start");
  await s.input.key("Down");
  await at(1, "Down");
  await s.input.key("Down");
  await at(2, "Down");
  await s.input.key("Up");
  await at(1, "Up");
  await s.input.key("End");
  await at(MOVES, "End");
  await s.input.key("Home");
  await at(0, "Home");

  // The graph's point of move 30, in the page's client coordinates.
  const graph = (await s.observe()).ui.graph!;
  const point = graph.points.find((p) => p.move === 30)!;
  await s.input.clickAt({ x: graph.client.x + point.x, y: graph.client.y + point.y });
  await at(30, "a click on the win-rate graph");
});
