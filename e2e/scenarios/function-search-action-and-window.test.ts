// 功能搜索 opened with Ctrl+K: a keyword's results include the wanted function, which is selected
// with the arrow keys and run with Enter. An action result (跳到最后一手) moves the record to its last
// move; a window result (黑白胜率大字) opens its window. The results' order may change with the
// catalog and timing, so the wanted result is found by its id, never by its row.

import type { Point } from "../../ui/src/contract/generated.ts";
import { boardClientPoint } from "../harness/board.ts";
import { matchesFrame } from "../harness/windowFrame.ts";
import { scenario } from "../harness/scenario.ts";
import type { Session } from "../harness/session.ts";

const MOVES: Point[] = [
  { x: 3, y: 3 },
  { x: 15, y: 15 },
  { x: 15, y: 3 },
];
/** The 黑白胜率大字 window's label (src-tauri/src/big_winrate.rs). */
const BIG_WINRATE = "big-winrate";

/** Opens the search with Ctrl+K, types `query`, selects the result `id` with the arrow keys and
 *  runs it with Enter. */
async function searchAndRun(s: Session, query: string, id: string): Promise<void> {
  await s.input.key("ctrl+k");
  await s.waitFor("the function search open", (o) => o.ui.functionSearch?.open);
  await s.input.type("function.search.input", query);
  await s.waitFor(`"${query}" lists ${id}`, (o) => {
    const open = o.ui.functionSearch?.open;
    return open?.query === query && open.rows.includes(id);
  });
  for (let step = 0; ; step++) {
    const open = (await s.observe()).ui.functionSearch?.open;
    if (!open) throw new Error("the function search closed while selecting");
    const want = open.rows.indexOf(id);
    const at = open.selected === null ? -1 : open.rows.indexOf(open.selected);
    if (want === at && open.activateEnabled) break;
    if (want < 0 || step > open.rows.length) throw new Error(`cannot select ${id} in ${open.rows.join(", ")}`);
    await s.input.key(want > at ? "Down" : "Up");
    await s.waitFor("the selection moved", (o) => o.ui.functionSearch?.open?.selected !== open.selected);
  }
  await s.input.key("Return");
  await s.waitFor(`${id} ran and the search closed`, (o) => o.ui.functionSearch?.open === null);
}

scenario("function search runs an action and opens a window", {}, async (s) => {
  for (const [i, p] of MOVES.entries()) {
    await s.input.clickAt(boardClientPoint((await s.observe()).ui, p));
    await s.waitFor(`move ${i + 1} played`, (o) => o.view.position.move_number === i + 1);
  }
  await s.input.key("Home");
  await s.waitFor("back at the start", (o) => o.view.position.move_number === 0 && o.ui.view?.node === o.view.position.node);

  await searchAndRun(s, "last", "menu.jumpToLast");
  await s.waitFor("跳到最后一手 went to the last move, on the page too", (o) =>
    o.view.position.move_number === MOVES.length && o.ui.view?.node === o.view.position.node && o.ui.display.board?.lastMoveMarker?.x === MOVES.at(-1)!.x);

  if ((await s.windows()).some((w) => w.label === BIG_WINRATE && w.visible)) throw new Error("黑白胜率大字 was open before the search");
  await searchAndRun(s, "big", "menu.bigWinrateWindow");
  await s.until("the 黑白胜率大字 window opened with its bar", async () => {
    const window = (await s.windows()).find((w) => w.label === BIG_WINRATE && w.visible);
    const page = (await s.ui()).bigWinrate.window;
    return window && page && matchesFrame(window, page.frame, "linux");
  });
});
