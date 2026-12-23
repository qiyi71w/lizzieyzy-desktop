// The engine list's categories (ui/src/engine/gameCategory.ts): a game's engine box offers only the
// engines of the 引擎类别 the record needs (an entry not identified yet is a Go engine); the 棋类
// choice, the board size that follows it, and moving a group.
// Run with `npm test` (Node 22.18 or later runs the TypeScript directly).
import assert from "node:assert/strict";
import { test } from "node:test";
import { boardFor, chosenCategory, firstPlayable, movedGroup, recordCategory } from "../src/engine/gameCategory.ts";

const go = {};
const gomoku = { category: { category: "Gomoku", source: "Basicrule" } } as const;
const caro = { category: { category: "Caro", source: "Basicrule" } } as const;

test("a Caro record needs a Caro engine, the other Gomoku rules a Gomoku one", () => {
  assert.equal(recordCategory("Go", "Renju"), "Go");
  assert.equal(recordCategory("Gomoku", "Caro"), "Caro");
  assert.equal(recordCategory("Gomoku", "Renju"), "Gomoku");
});

test("the box starts on the saved engine only when it can play, else on the first that can", () => {
  const entries = [go, caro, gomoku, gomoku] as never[];
  assert.equal(firstPlayable(entries, "Gomoku", 3), 3);
  assert.equal(firstPlayable(entries, "Gomoku", 0), 2);
  assert.equal(firstPlayable(entries, "Caro", 2), 1);
  // An entry not identified yet plays Go only.
  assert.equal(firstPlayable([go] as never[], "Gomoku", 0), -1);
  assert.equal(firstPlayable([go] as never[], "Go", 0), 0);
});

test("自动识别 keeps what the engine reported and forgets only a choice of the user", () => {
  const reported = gomoku.category, own = { category: "Gomoku", source: "User" } as const;
  assert.equal(chosenCategory("Auto", reported), reported);
  assert.equal(chosenCategory("Auto", own), undefined);
  assert.equal(chosenCategory("Auto", undefined), undefined);
  assert.equal(chosenCategory("Gomoku", own), own);
  // Choosing by hand what was reported fixes it.
  assert.deepEqual(chosenCategory("Gomoku", reported), own);
});

test("only a default board size follows the category", () => {
  assert.deepEqual(boardFor([19, 19], "Go", "Gomoku"), [15, 15]);
  assert.deepEqual(boardFor([15, 15], "Caro", "Go"), [19, 19]);
  assert.deepEqual(boardFor([15, 15], "Gomoku", "Caro"), [15, 15]);
  for (const size of [[13, 13], [20, 20], [19, 15]] as [number, number][]) assert.deepEqual(boardFor(size, "Go", "Gomoku"), size);
  // A Go entry on 15×15 was set so.
  assert.deepEqual(boardFor([15, 15], "Go", "Gomoku"), [15, 15]);
});

test("a group moves among the groups shown; one without entries keeps its place", () => {
  const order = ["Go", "Gomoku", "Caro"] as const;
  assert.deepEqual(movedGroup(order, ["Go", "Gomoku"], "Gomoku", 0), ["Gomoku", "Go", "Caro"]);
  assert.deepEqual(movedGroup(order, ["Go", "Caro"], "Caro", 0), ["Caro", "Gomoku", "Go"]);
  assert.deepEqual(movedGroup(order, order, "Go", 2), ["Gomoku", "Caro", "Go"]);
});
