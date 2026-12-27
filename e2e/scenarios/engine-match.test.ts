// 棋局 > 新对局 > 引擎对局: two entries of the same KataGo, chosen by their ids in the dialog's
// engine boxes, play each other; the move count grows; 棋局 > 终止引擎对局 stops the match and the
// move count then stays put. Structure only: no move is asserted.

import { pageShowsCurrent } from "../harness/board.ts";
import { chooseOption } from "../harness/controls.ts";
import { engineReady, entryId } from "../harness/engine.ts";
import { scenario } from "../harness/scenario.ts";
import { ENGINE_ID } from "../harness/session.ts";

const SECOND = { id: "e2e-katago-b", name: "KataGo B" };
/** Moves the match plays before it is stopped. */
const MOVES = 4;
/** How long the move count has to stay put once stopped. */
const STILL_MS = 3000;

scenario("two engine entries play a match until it is stopped", { engine: true, moreEngines: [SECOND] }, async (s) => {
  const ready = await engineReady(s, ENGINE_ID);
  // The engine boxes show each entry as "[n]name": the entry is found by its id, the box by its name.
  const nameOf = (id: string) => ready.view.settings.engine.engines.find((e) => e.id === id)!.name;
  const black = SECOND.id;
  const white = ENGINE_ID;

  await s.input.click("Menu.game");
  await s.input.click("Menu.newGame");
  await s.input.click("Menu.newEngineGame");
  await chooseOption(s, "match.engineBlack", `entry ${black}`, (text) => text.endsWith(`]${nameOf(black)}`));
  // Self-play is valid. The missing SGF, not the choice of engine, opens the message.
  await chooseOption(s, "match.engineWhite", `entry ${black}`, (text) => text.endsWith(`]${nameOf(black)}`));
  const engineBox = (await s.ui()).targets.find((t) => t.key === "match.engineBlack")!;
  const inside = { x: engineBox.x, y: engineBox.y + 40 };
  await s.input.wheel(inside, "down", 10);
  await s.waitFor("opening SGF checkbox in view", ({ ui }) => ui.targets.some((t) =>
    t.key === "match.sgfStart" && ui.targets.some((b) => b.key === "match-dialog-ok" && t.y < b.y)));
  await s.input.click("match.sgfStart");
  await s.waitFor("opening SGF enabled", ({ ui }) => ui.targets.some((t) => t.key === "match.sgfStart" && t.checked));
  await s.input.click("match-dialog-ok");
  await s.waitFor("the empty SGF selection reported over the match form", ({ view, ui }) =>
    view.engine_match === null && ui.dialogs.length === 2 && ui.dialogs[0].title === "引擎对局" &&
    ui.dialogs[1].title === "消息提醒" && ui.dialogs[1].body === '勾选"加载开局SGF"后请至少选择一个开局SGF棋谱' &&
    ui.dialogs[1].buttons?.some((b) => b.focused));
  await s.input.key("Escape");
  await s.waitFor("back on the match form", ({ ui }) => ui.dialogs.length === 1 && ui.dialogs[0].title === "引擎对局");
  await s.input.click("match.sgfStart");
  await s.waitFor("opening SGF disabled", ({ ui }) => ui.targets.some((t) => t.key === "match.sgfStart" && !t.checked));
  await s.input.wheel(inside, "up", 10);
  await s.waitFor("engine choices back in view", ({ ui }) => ui.targets.some((t) =>
    t.key === "match.engineBlack" && Math.abs(t.y - engineBox.y) < 2));
  await chooseOption(s, "match.engineWhite", `entry ${white}`, (text) => text.endsWith(`]${nameOf(white)}`));
  await s.input.click("match-dialog-ok");
  await s.waitFor(`a match of entry ${black} (Black) against entry ${white} (White), the dialog closed`, (o) => {
    const m = o.view.engine_match;
    const blackIndex = m && (m.first_is_black ? m.first_engine : m.second_engine);
    const whiteIndex = m && (m.first_is_black ? m.second_engine : m.first_engine);
    return m?.phase === "Playing" && entryId(o, blackIndex) === black && entryId(o, whiteIndex) === white && o.ui.dialogs.length === 0;
  });
  await s.waitFor(`${MOVES} moves played, the page on the core's move`, (o) => o.view.position.move_number >= MOVES && pageShowsCurrent(o), 40_000);

  await s.input.click("Menu.game");
  await s.input.click("Menu.breakEngineGame");
  const stopped = await s.waitFor("the match stopped", (o) => o.view.engine_match === null && o.ui.dialogs.length === 0 && o);
  // A move already on its way may still land: the count has to stay put for a while.
  let still = { moves: stopped.view.position.move_number, since: Date.now() };
  await s.waitFor(`the move count stays put for ${STILL_MS / 1000} s`, (o) => {
    if (o.view.position.move_number !== still.moves) still = { moves: o.view.position.move_number, since: Date.now() };
    return o.view.engine_match === null && o.ui.dialogs.length === 0 && o.view.engine.unrestored === null &&
      pageShowsCurrent(o) && Date.now() - still.since >= STILL_MS;
  });
});
