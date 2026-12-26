// Moves played by clicks on the board, stepped back (Up, Java's undo) and forward again (Down,
// its redo); different moves played from an earlier move make a variation, and Shift+Delete
// (删除分支) removes it, asking first only when its first move has continuations. The core's current
// move and variation tree and the page (its current node, last-move marker and drawn tree) agree.

import type { Point } from "../../ui/src/contract/generated.ts";
import { boardClientPoint } from "../harness/board.ts";
import { scenario } from "../harness/scenario.ts";
import type { Observation, Session } from "../harness/session.ts";

const MOVES: Point[] = [
  { x: 3, y: 3 },
  { x: 15, y: 15 },
  { x: 15, y: 3 },
];
/** Played from the first move instead of the second: a two-move variation. */
const VARIATION: Point[] = [
  { x: 3, y: 15 },
  { x: 9, y: 9 },
];

/** The tree as parent → children ids, from the core view. */
function children(o: Observation): Map<number, number[]> {
  return new Map((o.view.tree?.nodes ?? []).map((n) => [n.id, n.children]));
}

/** The page shows the core's current node, marks its last move and draws exactly the core's
 *  tree nodes. */
function pageAgrees(o: Observation): boolean {
  const marker = o.ui.display.board?.lastMoveMarker ?? null;
  const last = o.view.position.last_action?.point ?? null;
  const drawn = new Set(o.ui.display.tree?.hits.map((h) => h.node));
  const nodes = (o.view.tree?.nodes ?? []).map((n) => n.id);
  return (
    o.ui.view?.node === o.view.position.node &&
    (marker === null ? last === null : marker.x === last?.x && marker.y === last?.y) &&
    drawn.size === nodes.length &&
    nodes.every((id) => drawn.has(id))
  );
}

/** The current move, the end of the main line when on it (null: off it), and the tree's shape
 *  (nodes, and how many nodes branch), in the core and on the page. */
function at(s: Session, how: string, move: number, lineEnd: number | null, nodes: number, branches: number) {
  const line = lineEnd === null ? "on a variation" : `of ${lineEnd}`;
  return s.waitFor(`${how}: move ${move} ${line}, ${nodes} nodes with ${branches} branch point(s), on the page too`, (o) => {
    const tree = children(o);
    const branching = [...tree.values()].filter((c) => c.length > 1).length;
    return (
      o.view.position.move_number === move &&
      (lineEnd === null ? !o.view.position.main_trunk : o.view.position.main_trunk && o.view.position.line_end === lineEnd) &&
      tree.size === nodes &&
      branching === branches &&
      pageAgrees(o) &&
      o
    );
  });
}

async function play(s: Session, p: Point): Promise<void> {
  await s.input.clickAt(boardClientPoint((await s.observe()).ui, p));
}

scenario("play moves, undo and redo, branch and delete the branch", {}, async (s) => {
  await at(s, "an empty record", 0, 0, 1, 0);
  for (const [i, p] of MOVES.entries()) {
    await play(s, p);
    const o = await at(s, `move ${i + 1} played by a click`, i + 1, i + 1, i + 2, 0);
    const last = o.view.position.last_action?.point;
    if (last?.x !== p.x || last.y !== p.y) throw new Error(`move ${i + 1} landed on ${JSON.stringify(last)}, not ${JSON.stringify(p)}`);
  }
  const line = (await s.observe()).view.position.path;

  await s.input.key("Up");
  await at(s, "undo", 2, 3, 4, 0);
  await s.input.key("Down");
  const redone = await at(s, "redo", 3, 3, 4, 0);
  if (redone.view.position.node !== line.at(-1)) throw new Error("redo did not come back to the last move");

  await s.input.key("Up");
  await s.input.key("Up");
  await at(s, "back to the first move", 1, 3, 4, 0);
  const first = line[1];
  await play(s, VARIATION[0]);
  await at(s, "a one-move variation", 2, null, 5, 1);
  await s.input.key("shift+Delete");
  const pruned = await at(s, "the leaf deleted without confirmation", 1, 3, 4, 0);
  if (pruned.ui.dialogs.length || pruned.view.position.node !== first || children(pruned).get(first)?.[0] !== line[2]) {
    throw new Error("deleting a one-move variation should leave the original main line at the fork without asking");
  }

  for (const [i, p] of VARIATION.entries()) {
    await play(s, p);
    await at(s, `variation move ${i + 1} played by a click`, i + 2, null, 5 + i, 1);
  }
  const branched = await s.observe();
  const variation = branched.view.position.path[2];
  if (!children(branched).get(first)?.includes(variation) || variation === line[2]) {
    throw new Error("the new moves are not a variation of the first move");
  }

  // 删除分支 from the variation's last move removes the variation from its first move; moves
  // follow that move, so it asks first (Java's Delete dialog), its confirming button focused.
  await s.input.key("shift+Delete");
  await s.waitFor("the delete branch confirmation, its main button focused", (o) =>
    o.ui.dialogs.length === 1 && o.ui.dialogs[0].buttons?.some((b) => b.primary && b.focused));
  await s.input.key("Return");
  const deleted = await at(s, "the branch deleted", 1, 3, 4, 0);
  if (deleted.view.position.node !== first || children(deleted).get(first)?.join() !== String(line[2])) {
    throw new Error("deleting the branch did not leave the first move with only the main line");
  }
});
