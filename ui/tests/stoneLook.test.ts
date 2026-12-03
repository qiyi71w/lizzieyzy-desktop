// 立体棋子's per-point look (appearance/stones.ts): no two touching points show the same one, so
// neighbouring stones of one picture never look alike.
// Run with `npm test` (Node 22.18 or later runs the TypeScript directly).
import assert from "node:assert/strict";
import { test } from "node:test";
import { stoneLook } from "../src/appearance/stones.ts";

test("every point's look differs from its eight neighbours' on boards up to 52 lines", () => {
  for (let y = 0; y < 52; y++) {
    for (let x = 0; x < 52; x++) {
      const look = stoneLook(x, y);
      for (let dy = -1; dy <= 1; dy++) {
        for (let dx = -1; dx <= 1; dx++) {
          if ((dx || dy) && x + dx >= 0 && y + dy >= 0) assert.notEqual(stoneLook(x + dx, y + dy), look, `(${x},${y}) and (${x + dx},${y + dy})`);
        }
      }
    }
  }
});
