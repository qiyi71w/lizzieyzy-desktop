// The win-rate graph's readout on its axis strip (ui/src/analysis/axisReadout.ts): which readout
// shows, where it stands and which move numbers give way to it.
// Run with `npm test` (Node 22.18 or later runs the TypeScript directly).
import assert from "node:assert/strict";
import { test } from "node:test";
import { labelsYield, readoutKind, readoutSpan } from "../src/analysis/axisReadout.ts";

test("one readout at a time: the hovered move's, else the current move's only without a shown 胜率 panel", () => {
  assert.equal(readoutKind(true, true), "hover");
  assert.equal(readoutKind(true, false), "hover");
  assert.equal(readoutKind(false, true), null);
  assert.equal(readoutKind(false, false), "current");
});

test("the readout is centred under its guide and kept inside the strip", () => {
  // The guide at x = 200 is the pixel column 200..201, its middle 200.5.
  assert.deepEqual(readoutSpan(100, 200, 400), { x: 151, w: 100, scale: 1 });
  // Near either end it stops at the edge rather than leaving the strip.
  assert.deepEqual(readoutSpan(100, 10, 400), { x: 0, w: 100, scale: 1 });
  assert.deepEqual(readoutSpan(100, 395, 400), { x: 300, w: 100, scale: 1 });
});

test("a strip narrower than the readout gets it whole, scaled down to the strip's width", () => {
  const span = readoutSpan(300, 50, 200);
  assert.equal(span.x, 0);
  assert.equal(span.w, 200);
  assert.equal(span.scale, 200 / 300);
});

test("the move numbers under the readout or within the gap beside it give way; the others stay", () => {
  const labels = [{ x: 10, w: 14 }, { x: 60, w: 14 }, { x: 110, w: 20 }, { x: 160, w: 20 }];
  // The readout spans 80..150: 60..74 ends 6 px before it (outside a 4 px gap), 110..130 is under
  // it, 160..180 starts 10 px after it.
  assert.deepEqual(labelsYield(labels, { x: 80, w: 70 }, 4), [false, false, true, false]);
  // Within the gap on either side.
  assert.deepEqual(labelsYield(labels, { x: 77, w: 80 }, 4), [false, true, true, true]);
  assert.deepEqual(labelsYield(labels, null, 4), [false, false, false, false]);
});
