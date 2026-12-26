// The display menu items: 显示 > 候选 > 总是显示黑胜率 turns the candidates' win rates to Black's
// side while White is to play; 显示 > 坐标 hides the board's coordinates; 窗口 > 黑白胜率大字 opens
// the large win-rate window with both sides' figures and closes it again. The settings are saved
// to the settings file. Structure only: the win rates are compared with each other, never with a
// value.

import { clickBoard } from "../harness/board.ts";
import { matchesFrame } from "../harness/windowFrame.ts";
import { engineReady } from "../harness/engine.ts";
import { scenario } from "../harness/scenario.ts";
import { ENGINE_ID, type Observation, ScenarioFailure, type Session } from "../harness/session.ts";

/** The big win-rate window's label (src-tauri big_winrate::LABEL). */
const BIG_WINRATE = "big-winrate";
/** How long the paused analysis has to stay as drawn before it is compared. */
const STILL_MS = 1000;

/** The page's candidates on the main board: their win-rate text (the first) by board point. */
function shownWinrates(o: Observation): Map<string, number> {
  return new Map((o.ui.display.board?.candidates ?? []).map((c) => [`${c.x},${c.y}`, Number(c.texts[0])]));
}

function savedDisplay(s: Session): Record<string, unknown> | undefined {
  return s.savedSettings()?.display as Record<string, unknown> | undefined;
}

scenario("display menu switches black's win rate, coordinates and the large win rates", { engine: true }, async (s) => {
  await engineReady(s, ENGINE_ID);
  // White to play: win rates drawn from the side to play are White's.
  await clickBoard(s, { x: 3, y: 3 });
  await s.waitFor("White to play, the page drawing the analysis of that position", (o) =>
    o.view.position.to_play === "White" && o.view.engine.analysing && o.ui.view?.node === o.view.position.node && o.ui.candidateCount > 0,
  30_000);
  // Paused, the candidates stay as they are, so the two sides' win rates compare.
  await s.input.key("space");
  let drawn = { text: "", since: Date.now() };
  const before = await s.waitFor("the paused analysis drawn and staying put", (o) => {
    const text = JSON.stringify([...shownWinrates(o)]);
    if (text !== drawn.text) drawn = { text, since: Date.now() };
    return o.view.engine.paused && shownWinrates(o).size > 0 && Date.now() - drawn.since >= STILL_MS && o;
  });
  const white = shownWinrates(before);
  if (before.view.settings.display.winrateAlwaysBlack) throw new ScenarioFailure("总是显示黑胜率 is on from the start");

  await s.input.click("Menu.viewMenu");
  await s.input.click("Menu.Suggestions");
  await s.input.click("Menu.alwaysShowBlackWinrate");
  await s.waitFor("总是显示黑胜率 on, saved, and the candidates showing Black's win rates", (o) => {
    const black = shownWinrates(o);
    const same = [...black].filter(([point]) => white.has(point));
    return (
      o.view.settings.display.winrateAlwaysBlack &&
      savedDisplay(s)?.winrateAlwaysBlack === true &&
      same.length > 0 &&
      same.every(([point, rate]) => Math.abs(rate + white.get(point)! - 100) <= 0.11)
    );
  });

  await s.input.click("Menu.viewMenu");
  await s.input.click("Menu.coordsMenu");
  await s.waitFor("坐标 off, saved, and the board drawn without coordinates", (o) =>
    !o.view.settings.display.coordinates && savedDisplay(s)?.coordinates === false && o.ui.display.board?.coordinates === false && o.ui.display.board.coordinateLabels === null,
  );

  await s.input.click("Menu.window");
  await s.input.click("Menu.bigWinrateWindow");
  await s.until("the large win-rate window open with both sides' figures", async () => {
    const window = (await s.windows()).find((w) => w.label === BIG_WINRATE);
    const big = (await s.ui()).bigWinrate;
    const figures = big.window?.cards.map((c) => `${c.side}:${c.figure.text}`).sort() ?? [];
    return window?.visible && big.shown && big.window && matchesFrame(window, big.window.frame, "linux") && figures.length === 2 && figures.every((f) => /^(black|white):\d+$/.test(f));
  });
  await s.input.click("Menu.window");
  await s.input.click("Menu.bigWinrateWindow");
  await s.until("the large win-rate window closed", async () => !(await s.windows()).some((w) => w.label === BIG_WINRATE) && !(await s.ui()).bigWinrate.shown);
});
