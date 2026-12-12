// Front-end validation and structured feedback mapping for 死活围墙 (ui/src/tsumego/validation.ts).
// Run with `npm test`.
import assert from "node:assert/strict";
import { test } from "node:test";
import { frameFailureMessage, maxWallDistance, validateWallDistance } from "../src/tsumego/validation.ts";

test("wall distance validation matches core bounds and rejects non-integers and out-of-range inputs", () => {
  const b19 = { width: 19, height: 19 };
  const b9 = { width: 9, height: 9 };
  const b13x19 = { width: 13, height: 19 };
  const b3 = { width: 3, height: 3 };

  assert.equal(maxWallDistance(b19), 16);
  assert.equal(maxWallDistance(b9), 6);
  assert.equal(maxWallDistance(b13x19), 16);
  assert.equal(maxWallDistance(b3), 0);

  assert.deepEqual(validateWallDistance("1", b19), { ok: true, value: 1 });
  assert.deepEqual(validateWallDistance(" 16 ", b19), { ok: true, value: 16 });
  assert.deepEqual(validateWallDistance("+3", b9), { ok: true, value: 3 });

  for (const bad of ["", "   ", "0", "-1", "17", "1.5", "abc", "2px", "999999999999"]) {
    assert.deepEqual(validateWallDistance(bad, b19), {
      ok: false,
      failure: { type: "InvalidWallDistance", min: 1, max: 16 },
    }, `expected ${JSON.stringify(bad)} to be rejected on 19x19`);
  }

  assert.deepEqual(validateWallDistance("7", b9), {
    ok: false,
    failure: { type: "InvalidWallDistance", min: 1, max: 6 },
  });

  const tiny = validateWallDistance("1", b3);
  assert.deepEqual(tiny, { ok: false, failure: { type: "InvalidWallDistance", min: 1, max: 0 } });
  assert.deepEqual(frameFailureMessage(tiny.failure), { key: "tsumegoBoardTooSmall", args: [] });
});

test("each reason a frame cannot be built names its own message, the range with its bounds", () => {
  assert.deepEqual(frameFailureMessage({ type: "EmptyBoard" }), { key: "tsumegoEmptyProblem", args: [] });
  assert.deepEqual(frameFailureMessage({ type: "AllEdgesTouched" }), { key: "tsumegoAllEdgesTouched", args: [] });
  assert.deepEqual(frameFailureMessage({ type: "InvalidWallDistance", min: 1, max: 16 }), { key: "tsumegoWallDistanceRange", args: [1, 16] });
});
