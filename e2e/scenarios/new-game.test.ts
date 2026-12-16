// A new game set up through its dialogs: 文件 > 新建 > 其他棋盘大小… (设置棋盘大小) gives a 13x13 board,
// 引擎 > 规则 (规则面板) Japanese rules, and 棋局 > 新对局 > 人机对弈 two handicap stones and a komi of
// 0.5 before its 确定 starts the game. The core view has the game's komi, the record's rules
// (棋谱规则) and handicap on a 13x13 board, the page shows that board, and the engine received the
// board size, the komi, the handicap and the rules. Dialog buttons without an automation key are
// found by their text in the interface language a fresh settings file gives.

import { chooseOption, clickChoice, clickDialogButton } from "../harness/controls.ts";
import { engineReady, receivedCommand } from "../harness/engine.ts";
import { scenario } from "../harness/scenario.ts";
import { ENGINE_ID } from "../harness/session.ts";

const SIZE = 13;
const KOMI = 0.5;
const HANDICAP = 2;
/** 确定 of 设置棋盘大小 and of the 规则面板. */
const OK = "确定";

scenario("a new game takes its board size, rules, komi and handicap", { engine: true }, async (s) => {
  await engineReady(s, ENGINE_ID);

  await s.input.click("Menu.fileMenu");
  await s.input.click("Menu.newBoard");
  await s.input.click("product.newOtherSize");
  await clickChoice(s, `${SIZE}x${SIZE}`, (text) => text === `${SIZE}x${SIZE}`);
  await clickDialogButton(s, OK);
  await s.waitFor(`a ${SIZE}x${SIZE} record in the core and on the page`, (o) => {
    const { width, height } = o.view.document.size;
    return width === SIZE && height === SIZE && o.ui.dialogs.length === 0 && o.ui.view?.document === o.view.document.id && o.ui.display.board?.coordinateLabels?.cols.length === SIZE;
  });

  await s.input.click("Menu.noEngine");
  await s.input.click("Menu.engineRules");
  await s.input.click("rules.set.JAPANESE");
  await clickDialogButton(s, OK);
  await s.waitFor("Japanese rules confirmed by the engine, the rules panel closed", (o) => {
    const rules = o.view.engine.session_rules;
    return rules?.status === "Confirmed" && JSON.parse(rules.rules).scoring === "TERRITORY" && o.ui.rulesPanel === null;
  });

  await s.input.click("Menu.game");
  await s.input.click("Menu.newGame");
  await s.input.click("Menu.newGenmoveGame");
  await chooseOption(s, "game.handicap", String(HANDICAP), (text) => text === String(HANDICAP));
  await s.input.type("game.komi", String(KOMI));
  await s.input.click("game-dialog-ok");
  await s.waitFor(`a game on ${SIZE}x${SIZE} with komi ${KOMI}, ${HANDICAP} handicap stones and the Japanese rules as the record's rules`, (o) => {
    const { info, size } = o.view.document;
    const black = o.view.position.stones.filter((stone) => stone === "Black").length;
    return (
      o.view.game?.phase === "Playing" &&
      size.width === SIZE &&
      size.height === SIZE &&
      o.view.komi === KOMI &&
      info.komi === KOMI &&
      info.handicap === HANDICAP &&
      black === HANDICAP &&
      /japanese/i.test(info.rules ?? "") &&
      o.ui.dialogs.length === 0 &&
      o.ui.view?.document === o.view.document.id &&
      o.ui.display.board?.coordinateLabels?.cols.length === SIZE
    );
  });

  await receivedCommand(s, `boardsize ${SIZE}`, (c) => c === `boardsize ${SIZE}` || c === `rectangular_boardsize ${SIZE} ${SIZE}`);
  await receivedCommand(s, `komi ${KOMI}`, (c) => c === `komi ${KOMI}`);
  await receivedCommand(s, `${HANDICAP} handicap stones`, (c) => c === `fixed_handicap ${HANDICAP}` || c === `place_free_handicap ${HANDICAP}`);
  await receivedCommand(s, "the Japanese rules", (c) => c.startsWith("kata-set-rules ") && /"scoring":"TERRITORY"/.test(c));
});
