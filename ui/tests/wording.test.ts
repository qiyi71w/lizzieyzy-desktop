// The main window's wording (ui/src/workbench/wording.ts) on fixed inputs. The expected texts are
// what the current Java writes for the same values: MoveStatusText.lead and previousMove,
// CandidateTableText, LizzieFrame.setPlayers / setResult with MainWindowTitle.join, and
// InfoPanelText.komi; the title's name limit and the Gomoku game panel (no captures, 和棋归属 in
// the komi's place) are this product's own, as the toolbar writes 和棋归属.
// Run with `npm test` (Node 22.18 or later runs the TypeScript directly).
import assert from "node:assert/strict";
import { test } from "node:test";
import { changeFromBest, gamePanel, komiText, lead, lossLevel, players, previousMove, titleGame, titleGameText, withChange } from "../src/workbench/wording.ts";

test("the lead names the side ahead, and a lead that rounds to 0.0 is even", () => {
  assert.deepEqual(lead(7.3), { side: "Black", points: "7.3" });
  assert.deepEqual(lead(-7.3), { side: "White", points: "7.3" });
  assert.deepEqual(lead(-0.26), { side: "White", points: "0.3" });
  assert.deepEqual(lead(0.06), { side: "Black", points: "0.1" });
  assert.equal(lead(0.04), "even");
  assert.equal(lead(-0.04), "even");
  assert.equal(lead(0), "even");
});

test("the previous move writes its rank, then its changes without a colon, and 0.0 without a sign", () => {
  const zh = { name: "上一手", pts: "目" };
  const at = (rank: number | null, win: number, score: number | null) => previousMove(rank, win, score, zh);
  // Down (Java MoveStatusTextTest: "上一手(#3) -0.3% -1.9目").
  assert.deepEqual(at(3, -0.34, -1.88), {
    text: "上一手(#3) -0.3% -1.9目",
    name: "上一手(#3)",
    winrate: { value: "-0.3%", loss: true },
    score: { value: "-1.9目", loss: true },
  });
  // Up, not a candidate.
  assert.equal(at(null, 2.46, 1.04).text, "上一手 +2.5% +1.0目");
  assert.equal(at(null, 2.46, 1.04).winrate.loss, false);
  // Both changes round to 0.0: no sign and no loss (Java: "上一手(#1) 0.0% 0.0目").
  const even = at(1, -0.01, 0.02);
  assert.equal(even.text, "上一手(#1) 0.0% 0.0目");
  assert.equal(even.winrate.loss || even.score?.loss, false);
  assert.equal(at(2, 0.04, -0.04).text, "上一手(#2) 0.0% 0.0目");
  // Without a score change only the win rate (Java: "上一手 +1.2%").
  assert.deepEqual(at(null, 1.2, null), { text: "上一手 +1.2%", name: "上一手", winrate: { value: "+1.2%", loss: false }, score: null });
  // Rank 0 is no candidate; the unit follows the bundle without a space, as Java appends it.
  assert.equal(previousMove(0, -5, 3.25, { name: "Prev. move", pts: "pts" }).text, "Prev. move -5.0% +3.3pts");
});

test("the actual move's cell writes the value, then its change from the best after an arrow", () => {
  // Down, up and unchanged.
  assert.equal(withChange(99.2, changeFromBest(45.3, 45.4)), "99.2 ↓0.1");
  assert.equal(withChange(50.4, changeFromBest(50.4, 55.0)), "50.4 ↓4.6");
  assert.equal(withChange(12.0, changeFromBest(3.5, 1.25)), "12.0 ↑2.3");
  assert.equal(withChange(60.0, changeFromBest(60.0, 60.0)), "60.0");
  // A change that rounds to 0.0 is left out.
  assert.equal(withChange(60.0, changeFromBest(60.0, 60.04)), "60.0");
  // Without both values only the value.
  assert.equal(withChange(-3.5, changeFromBest(null, 2)), "-3.5");
});

/** The cells and the parsing before this change: "↓-4.6(50.4)", the renderers reading the number
 *  between the arrow and "(" back. */
function oldCell(value: number | null, best: number | null, shown: number): string {
  if (value === null || best === null) return shown.toFixed(1);
  const d = value - best;
  return `${d > 0 ? "↑" : "↓"}${d.toFixed(1)}(${shown.toFixed(1)})`;
}
function oldParsed(text: string): number {
  return text.includes("(") ? Number.parseFloat(text.substring(1, text.indexOf("("))) : 0;
}

test("each actual row keeps the loss level it had before the wording changed", () => {
  const win = [-1, -3, -6, -12, -24];
  const score = [-0.5, -1.5, -3, -6, -12];
  // [actual win rate, best win rate, actual score, best score]: the side to move's values.
  const rows: [number, number, number | null, number | null][] = [
    [55.0, 55.0, 3.2, 3.2],
    [54.96, 55.0, 3.18, 3.2],
    [54.04, 55.0, 3.2, 3.2],
    [53.95, 55.0, 3.2, 3.2],
    [54.0, 55.0, 2.75, 3.2],
    [54.0, 55.0, 1.65, 3.2],
    [52.0, 55.0, 1.7, 3.2],
    [49.05, 55.0, 0.2, 3.2],
    [43.0, 55.0, -2.8, 3.2],
    [31.04, 55.0, -8.8, 3.2],
    [10.0, 55.0, null, null],
    [56.3, 55.0, 4.0, 3.2],
    [-0.0, 0.04, -0.04, 0.0],
  ];
  const levels = rows.map(([w, bw, s, bs]) => {
    const before = lossLevel(oldParsed(oldCell(w, bw, w)), oldParsed(oldCell(s, bs, s ?? 0)), win, score);
    const after = lossLevel(changeFromBest(w, bw), changeFromBest(s, bs), win, score);
    assert.equal(after, before, `row ${w}/${bw}, ${s}/${bs}`);
    return after;
  });
  // Every level appears; the change is read at the tenth the cell writes, so -0.96 counts as -1.0
  // and only the rows that match the best stay at the best level.
  assert.deepEqual(levels, [5, 5, 4, 4, 4, 3, 3, 2, 1, 0, 0, 5, 5]);
});

test("the title writes both players in brackets with the result after them", () => {
  const zh = { black: "黑", white: "白", result: "结果:" };
  assert.equal(players("柯洁", "申真谞", "", zh), "[黑] 柯洁 vs [白] 申真谞");
  assert.equal(players("柯洁", "", "", zh), "[黑] 柯洁 vs [白]");
  assert.equal(players("", "申真谞", "", zh), "[黑]  vs [白] 申真谞");
  assert.equal(players("", "", "", zh), "[黑]  vs [白]");
  assert.equal(players("柯洁", "申真谞", "B+R", zh), "[黑] 柯洁 vs [白] 申真谞 (结果:B+R)");
  assert.equal(players("Ke Jie", "Shin Jinseo", "W+0.5", { black: "B", white: "W", result: "Result:" }), "[B] Ke Jie vs [W] Shin Jinseo (Result:W+0.5)");
});

test("the window bar's game keeps the players and the result apart from the file, joined as the title writes them", () => {
  const zh = { black: "黑", white: "白", result: "结果:" };
  const game = titleGame({ black: "柯洁", white: "申真谞", result: "B+R" }, "2024 名人战 第三局.sgf", zh);
  assert.deepEqual(game, { players: ["[黑] 柯洁", "vs [白] 申真谞"], result: "(结果:B+R)", file: "2024 名人战 第三局.sgf", fileLeftOut: false });
  assert.equal(titleGameText(game), "[黑] 柯洁 vs [白] 申真谞 (结果:B+R) — 2024 名人战 第三局.sgf");
  assert.equal(titleGameText(titleGame({ black: "柯洁", white: "申真谞", result: "" }, "", zh)), "[黑] 柯洁 vs [白] 申真谞");
  // A missing name leaves its place empty as the system title does.
  for (const [black, white] of [["柯洁", ""], ["", "申真谞"], ["", ""]]) {
    assert.equal(titleGameText(titleGame({ black, white, result: "B+R" }, "", zh)), players(black, white, "B+R", zh));
  }
  // A record without game information shows its file alone.
  assert.equal(titleGameText(titleGame(null, "名局.sgf", zh)), "名局.sgf");
});

test("a file named after both players and a number (野狐's form) is left out of the window bar's game", () => {
  const zh = { black: "黑", white: "白", result: "结果:" };
  const fox = titleGame({ black: "星河棋手88", white: "晚风の白子", result: "W+R" }, "[星河棋手88]vs[晚风の白子]1700000000000000001.sgf", zh);
  assert.deepEqual(fox, { players: ["[黑] 星河棋手88", "vs [白] 晚风の白子"], result: "(结果:W+R)", file: "", fileLeftOut: true });
  assert.equal(titleGameText(fox), "[黑] 星河棋手88 vs [白] 晚风の白子 (结果:W+R)");
  // Case, full-width letters and other separators and numbers repeat the players as well.
  assert.equal(titleGame({ black: "Alpha", white: "Beta", result: "" }, "ALPHA VS ｂｅｔａ 2024-05-01 (2).SGF", zh).fileLeftOut, true);
  assert.equal(titleGame({ black: "Alpha", white: "Beta", result: "" }, "alpha-beta.sgf", zh).fileLeftOut, true);
  // A name inside the other is not cut out of the longer one first.
  assert.equal(titleGame({ black: "Lee", white: "Kim Lee", result: "" }, "Lee vs Kim Lee.sgf", zh).fileLeftOut, true);
  assert.equal(titleGame({ black: "Lee", white: "Kim Lee", result: "" }, "Lee vs Kim Lee 2024.sgf", zh).fileLeftOut, true);
  // Players of the same name are both named in the file.
  assert.equal(titleGame({ black: "Lee", white: "Lee", result: "" }, "Lee vs Lee.sgf", zh).fileLeftOut, true);
  // A name inside the other is found where it follows the other, even when a number runs on.
  assert.equal(titleGame({ black: "Lee2", white: "Lee", result: "" }, "Lee2vsLee2024.sgf", zh).fileLeftOut, true);
  assert.equal(titleGame({ black: "Lee2", white: "Lee", result: "" }, "Lee2 vs Lee 2024.sgf", zh).fileLeftOut, true);
  assert.equal(titleGame({ black: "AB", white: "A", result: "" }, "ABvsA1.sgf", zh).fileLeftOut, true);
});

test("a file that adds words to the players, or names only one of them, stays in the window bar's game", () => {
  const zh = { black: "黑", white: "白", result: "结果:" };
  assert.equal(titleGame({ black: "柯洁", white: "申真谞", result: "" }, "柯洁vs申真谞 LG杯决赛.sgf", zh).file, "柯洁vs申真谞 LG杯决赛.sgf");
  assert.equal(titleGame({ black: "柯洁", white: "申真谞", result: "" }, "柯洁 第一局.sgf", zh).fileLeftOut, false);
  assert.equal(titleGame({ black: "柯洁", white: "申真谞", result: "" }, "柯洁 123.sgf", zh).fileLeftOut, false);
  // Without both names nothing is repeated.
  assert.equal(titleGame({ black: "柯洁", white: "", result: "" }, "柯洁.sgf", zh).fileLeftOut, false);
  assert.equal(titleGame({ black: "", white: "", result: "" }, "123.sgf", zh).fileLeftOut, false);
  // A name inside the other names one player when the file holds it only within the other.
  const lees = { black: "Lee", white: "Kim Lee", result: "" };
  assert.equal(titleGame(lees, "Kim Lee 2024.sgf", zh).file, "Kim Lee 2024.sgf");
  assert.equal(titleGame(lees, "Kim Lee 2025.sgf", zh).fileLeftOut, false);
  assert.equal(titleGame({ black: "Lee", white: "Lee", result: "" }, "Lee 2024.sgf", zh).fileLeftOut, false);
  assert.equal(titleGame({ black: "Lee2", white: "Lee", result: "" }, "Lee2 2024.sgf", zh).file, "Lee2 2024.sgf");
});

test("the game panel's komi drops trailing zeros", () => {
  assert.equal(komiText(7.0), "7");
  assert.equal(komiText(7.5), "7.5");
  assert.equal(komiText(6.25), "6.25");
  assert.equal(komiText(0), "0");
  assert.equal(komiText(-0), "0");
  assert.equal(komiText(-6.5), "-6.5");
});

test("the game panel's komi is plain digits however small or large, as Java's toPlainString", () => {
  assert.equal(komiText(0.0000001), "0.0000001");
  assert.equal(komiText(0.00000015), "0.00000015");
  assert.equal(komiText(-0.000000025), "-0.000000025");
  assert.equal(komiText(0.000001), "0.000001");
  assert.equal(komiText(1e21), "1000000000000000000000");
  assert.equal(komiText(1.5e22), "15000000000000000000000");
});

test("the title holds each player's name to 1000 UTF-16 units, cut at a whole character with …", () => {
  const zh = { black: "黑", white: "白", result: "结果:" };
  const exact = "名".repeat(1000);
  assert.equal(players(exact, "乙", "", zh), `[黑] ${exact} vs [白] 乙`);
  // One unit over: the first 1000 stay, then the ellipsis.
  assert.equal(players("甲", `${exact}x`, "", zh), `[黑] 甲 vs [白] ${exact}…`);
  // A surrogate pair across the limit is left out whole, never split.
  const emoji = `${"a".repeat(999)}😀b`;
  assert.equal(players(emoji, "乙", "", zh), `[黑] ${"a".repeat(999)}… vs [白] 乙`);
  // A letter carrying more marks than the limit is cut at the limit, between code points.
  const marks = `A${"\u0301".repeat(300000)}`;
  const cut = `A${"\u0301".repeat(999)}…`;
  assert.equal(players(marks, "乙", "", zh), `[黑] ${cut} vs [白] 乙`);
  // The window bar (and its tooltip) take the same names as the system title.
  const game = titleGame({ black: marks, white: `${exact}x`, result: "B+R" }, "", zh);
  assert.deepEqual(game.players, [`[黑] ${cut}`, `vs [白] ${exact}…`]);
  assert.equal(titleGameText(game), players(marks, `${exact}x`, "B+R", zh));
});

const panelWords = { captures: "提子", aiScore: "吻合度", komi: "贴目", drawBias: "和棋归属", drawEven: "各半" };

test("on a Go record the game panel shows each side's captures and the komi, and AI总评分 where there is one", () => {
  const panel = gamePanel({ blackCaptures: 3, whiteCaptures: 1, aiScoreBlack: 50, aiScoreWhite: null, komi: 7.5, drawBias: null }, panelWords);
  assert.deepEqual(panel, {
    black: { beside: [{ name: "提子", value: "3" }], below: [{ name: "吻合度", value: "50.0" }] },
    white: { beside: [{ name: "提子", value: "1" }], below: [] },
    middle: { name: "贴目", value: "7.5" },
  });
});

test("on a Gomoku record the game panel has no captures and shows 和棋归属 where the komi was", () => {
  // Without AI总评分 the stones stand alone; 0 is written 各半 whatever the komi.
  const plain = gamePanel({ blackCaptures: 0, whiteCaptures: 0, aiScoreBlack: null, aiScoreWhite: null, komi: 7.5, drawBias: 0 }, panelWords);
  assert.deepEqual(plain, {
    black: { beside: [], below: [] },
    white: { beside: [], below: [] },
    middle: { name: "和棋归属", value: "各半" },
  });
  // With AI总评分 it stays below the stones; a leaning 和棋归属 is the side's stone and its share.
  const scored = gamePanel({ blackCaptures: 2, whiteCaptures: 0, aiScoreBlack: 50, aiScoreWhite: 0, komi: 5.5, drawBias: 3 }, panelWords);
  assert.deepEqual(scored, {
    black: { beside: [], below: [{ name: "吻合度", value: "50.0" }] },
    white: { beside: [], below: [{ name: "吻合度", value: "0.0" }] },
    middle: { name: "和棋归属", value: "65%", stone: "White" },
  });
  const blackLean = gamePanel({ blackCaptures: 0, whiteCaptures: 0, aiScoreBlack: null, aiScoreWhite: null, komi: 0, drawBias: -2 }, panelWords);
  assert.deepEqual(blackLean.middle, { name: "和棋归属", value: "60%", stone: "Black" });
});
