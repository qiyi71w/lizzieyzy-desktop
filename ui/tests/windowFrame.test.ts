import { strict as assert } from "node:assert";
import { test } from "node:test";
import { matchesFrame } from "../../e2e/harness/windowFrame.ts";

const ordinary = { product_bar: true, overlay: false, scalable: true };
const native = { frame: ordinary, decorated: false, resizable: true };
const page = { bars: 1, barHeight: 32, maximize: true, edges: true };

test("a product bar replaces the system frame, except for the macOS button overlay", () => {
  assert.ok(matchesFrame(native, page, "linux"));
  assert.ok(matchesFrame(native, { ...page, edges: false }, "windows"));
  assert.ok(!matchesFrame({ ...native, frame: null }, page, "linux"));
  assert.ok(!matchesFrame({ ...native, decorated: true }, page, "linux"));
  for (const bars of [0, 2]) assert.ok(!matchesFrame(native, { ...page, bars }, "linux"));
  const mac = { ...native, decorated: true, frame: { ...ordinary, overlay: true } };
  const overlay = { bars: 1, barHeight: 30, maximize: false, edges: false };
  assert.ok(matchesFrame(mac, overlay, "mac"));
  assert.ok(!matchesFrame(mac, { ...overlay, maximize: true }, "mac"));
  assert.ok(!matchesFrame({ ...native, decorated: true }, overlay, "mac"));
});

test("a fixed window cannot advertise resizing, and a board has no bar", () => {
  const fixed = { ...native, resizable: false, frame: { ...ordinary, scalable: false } };
  const controls = { ...page, maximize: false, edges: false };
  assert.ok(matchesFrame(fixed, controls, "linux"));
  assert.ok(!matchesFrame(fixed, { ...controls, maximize: true }, "linux"));
  assert.ok(!matchesFrame(fixed, { ...controls, edges: true }, "linux"));
  assert.ok(!matchesFrame({ ...fixed, resizable: true }, controls, "linux"));
  const board = { ...native, frame: { ...ordinary, product_bar: false } };
  assert.ok(matchesFrame(board, { ...controls, bars: 0, barHeight: 0 }, "linux"));
  assert.ok(!matchesFrame(board, page, "linux"));
});
