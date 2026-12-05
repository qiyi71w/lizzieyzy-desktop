// Which engines a game's engine box offers (ui/src/engine/gameCategory.ts): only those of the
// 引擎类别 the record needs; an entry not identified yet is a Go engine.
// Run with `npm test` (Node 22.18 or later runs the TypeScript directly).
import assert from "node:assert/strict";
import { test } from "node:test";
import { firstPlayable, recordCategory } from "../src/engine/gameCategory.ts";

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
