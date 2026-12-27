import assert from "node:assert/strict";
import { test } from "node:test";
import type { CapturedProblem } from "../src/contract/generated.ts";
import { placedProblem } from "../src/tsumego/placementModel.ts";

const grid: CapturedProblem = {
  whole_board: false,
  size: { width: 19, height: 19 }, width: 11, height: 5, x: null, y: 0,
  stones: [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 1, 2, 0, 0, 0, 0, 0, 0,
    0, 0, 1, 2, 1, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
  ],
};

test("a known top edge stays fixed and the full grid moves, including empty lines", () => {
  const original = structuredClone(grid);
  assert.deepEqual(placedProblem(grid, "7", "12"), { ...original, x: 7, y: 0 });
  assert.deepEqual(grid, original);
  assert.equal(placedProblem(grid, "9", ""), null);
});

test("both offsets must be explicit integers, including zero and the last fitting crossing", () => {
  const picture = { ...grid, y: null, size: { width: 19, height: 13 } };
  for (const bad of ["", " ", "-1", "2.5", "1e0", "x", "9"]) {
    assert.equal(placedProblem(picture, bad, "0"), null);
    assert.equal(placedProblem(picture, "0", bad), null);
  }
  assert.deepEqual(placedProblem(picture, "0", "8"), { ...picture, x: 0, y: 8 });
  assert.deepEqual(placedProblem(picture, "7", "3"), { ...picture, x: 7, y: 3 });
});

test("a known right edge survives choosing a row, including the top edge", () => {
  const picture = { ...grid, x: 8, y: null };
  assert.equal(placedProblem(picture, "", ""), null);
  assert.deepEqual(placedProblem(picture, "2", "0"), { ...picture, x: 8, y: 0 });
  assert.deepEqual(placedProblem(picture, "2", "3"), { ...picture, x: 8, y: 3 });
  assert.equal(placedProblem({ ...picture, x: 9 }, "2", "0"), null);
});

test("a full-height crop keeps its known zero when choosing a column", () => {
  const picture = { ...grid, size: { width: 19, height: grid.height } };
  assert.deepEqual(placedProblem(picture, "6", ""), { ...picture, x: 6, y: 0 });
});
