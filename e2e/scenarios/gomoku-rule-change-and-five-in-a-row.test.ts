// A Gomoku record: 文件 > 新建 > 五子棋 · 有禁手 makes a 15x15 Renju record. Black's stones set up a
// double three at the centre: the core lists that forbidden point and the page draws it. The
// rule panel (引擎 > 规则 on a Gomoku record) switches the record to 无禁手: the core holds the new
// rule and the page no longer draws the forbidden point. Black then plays there and goes on to five
// in a row: the core judges the game won by Black from the fifth stone on, not before, while the
// page shows that same position. Editing does not show the result on the page; games against an
// engine announce it, and they need a Gomoku engine.

import type { Point, WorkbenchView } from "../../ui/src/contract/generated.ts";
import { clickBoard, pageShowsCurrent } from "../harness/board.ts";
import { clickDialogButton } from "../harness/controls.ts";
import { scenario } from "../harness/scenario.ts";
import type { Observation, Session } from "../harness/session.ts";

const SIZE = 15;
/** 确定 of the rule panel (no automation key of its own). */
const OK = "确定";
/** Where Black's two open threes cross: a double three, forbidden for Black under 有禁手. */
const CROSSING = { x: 7, y: 7 };
/** Black: two stones each to the right of and below the crossing; White: far away in the corners. */
const SETUP: Point[] = [{ x: 8, y: 7 }, { x: 0, y: 0 }, { x: 9, y: 7 }, { x: 14, y: 0 }, { x: 7, y: 8 }, { x: 0, y: 14 }, { x: 7, y: 9 }, { x: 14, y: 14 }];
/** Black on the crossing and on along the row to five (7..11, 7); White still in the corners. */
const TO_FIVE: Point[] = [CROSSING, { x: 1, y: 1 }, { x: 10, y: 7 }, { x: 13, y: 1 }, { x: 11, y: 7 }];

const at = (p: { x: number; y: number }) => `${p.x},${p.y}`;
const coreForbidden = (v: WorkbenchView) => v.position.forbidden_points.map((f) => at(f.point)).sort();
const pageForbidden = (o: Observation) => (o.ui.display.board?.forbidden ?? []).map(at).sort();

/** Plays `p` with a click on the board and waits until the core has the stone of the side to play
 *  there and the page shows that move. */
async function play(s: Session, p: Point): Promise<Observation> {
  const before = await s.view();
  const color = before.position.to_play;
  await clickBoard(s, p);
  return s.waitFor(`${color} at ${at(p)} in the core and on the page`, (o) =>
    o.view.position.move_number === before.position.move_number + 1 &&
    o.view.position.stones[p.y * SIZE + p.x] === color &&
    pageShowsCurrent(o) &&
    o);
}

scenario("a gomoku record takes a rule from the rule panel and is won by five in a row", {}, async (s) => {
  await s.input.click("Menu.fileMenu");
  await s.input.click("Menu.newBoard");
  await s.input.click("product.newGomokuRenju");
  await s.waitFor("a 15x15 Renju record in the core and on the page", (o) => {
    const { game_type, gomoku_rule, size } = o.view.document;
    return game_type === "Gomoku" && gomoku_rule === "Renju" && size.width === SIZE && size.height === SIZE &&
      o.view.position.move_number === 0 && o.ui.view?.document === o.view.document.id && o.ui.dialogs.length === 0;
  });

  for (const p of SETUP) await play(s, p);
  await s.waitFor("Black to play, the double three forbidden in the core and drawn on the page", (o) =>
    o.view.position.to_play === "Black" &&
    o.view.position.forbidden_points.some((f) => at(f.point) === at(CROSSING) && f.kind === "DoubleThree") &&
    JSON.stringify(pageForbidden(o)) === JSON.stringify(coreForbidden(o.view)) &&
    o.view.position.rule_result === null);

  await s.input.click("Menu.noEngine");
  await s.input.click("Menu.engineRules");
  await s.waitFor("the rule panel open on 有禁手", (o) => o.ui.gomokuRules?.rule === "Renju");
  await s.input.click("gomokuRules.rule.Freestyle");
  await s.waitFor("无禁手 chosen in the panel", (o) => o.ui.gomokuRules?.rule === "Freestyle");
  await clickDialogButton(s, OK);
  await s.waitFor("the record follows 无禁手: no forbidden point in the core or on the page", (o) =>
    o.view.document.gomoku_rule === "Freestyle" &&
    o.ui.gomokuRules === null &&
    o.ui.dialogs.length === 0 &&
    o.view.position.forbidden_points.length === 0 &&
    pageForbidden(o).length === 0 &&
    pageShowsCurrent(o));

  for (const p of TO_FIVE.slice(0, -1)) {
    const o = await play(s, p);
    if (o.view.position.rule_result !== null) throw new Error(`the game ended before the five: ${JSON.stringify(o.view.position.rule_result)}`);
  }
  const fifth = TO_FIVE.at(-1)!;
  await play(s, fifth);
  await s.waitFor("Black's five: the core judges Black the winner, the page shows the fifth stone", (o) => {
    const result = o.view.position.rule_result;
    const marker = o.ui.display.board?.lastMoveMarker;
    return result?.kind === "Win" && result.winner === "Black" && pageShowsCurrent(o) && marker?.x === fifth.x && marker.y === fifth.y;
  });
});
