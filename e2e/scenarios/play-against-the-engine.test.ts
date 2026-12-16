// 棋局 > 新对局 > 人机对弈 opens the new game dialog; its 确定 starts a game against the configured
// KataGo with the user as Black. The user plays a move by clicking the board; the engine's reply
// lands on the board, it is the user's turn again, and the page shows the core's move. Structure
// only: where the engine plays is not asserted.

import { clickBoard, pageShowsCurrent } from "../harness/board.ts";
import { engineReady } from "../harness/engine.ts";
import { scenario } from "../harness/scenario.ts";
import { ENGINE_ID } from "../harness/session.ts";

/** The user's move: a 4-4 point. */
const MOVE = { x: 3, y: 3 };

scenario("a game against the engine answers the user's move", { engine: true }, async (s) => {
  await engineReady(s, ENGINE_ID);
  await s.input.click("Menu.game");
  await s.input.click("Menu.newGame");
  await s.input.click("Menu.newGenmoveGame");
  // The engine gets a second a move.
  await s.input.type("game.fixedSeconds", "1");
  await s.input.click("game-dialog-ok");
  await s.waitFor(`a game against entry ${ENGINE_ID} with the user as Black to play, the dialog closed`, (o) => {
    const g = o.view.game;
    return (
      g?.phase === "Playing" &&
      g.kind === "Genmove" &&
      g.human === "Black" &&
      o.view.position.to_play === "Black" &&
      o.view.position.move_number === 0 &&
      o.view.document.info.white === o.view.settings.engine.engines.find((e) => e.id === ENGINE_ID)?.name &&
      o.ui.dialogs.length === 0 &&
      pageShowsCurrent(o)
    );
  });

  await clickBoard(s, MOVE);
  await s.waitFor("the user's move on the board, the page on it", (o) => {
    const last = o.view.position.last_action;
    return (
      o.view.position.move_number >= 1 &&
      last?.color === "Black" &&
      last.point?.x === MOVE.x &&
      last.point.y === MOVE.y &&
      pageShowsCurrent(o)
    );
  });
  await s.waitFor("the engine's reply on the board, the user to play again, the page on the core's move", (o) => {
    const last = o.view.position.last_action;
    return (
      o.view.position.move_number === 2 &&
      last?.color === "White" &&
      last.point !== null &&
      o.view.game?.phase === "Playing" &&
      !o.view.game.thinking &&
      o.view.position.to_play === "Black" &&
      pageShowsCurrent(o)
    );
  }, 30_000);
});
