import { strict as assert } from "node:assert";
import { test } from "node:test";
import { checkFrames, matchesFrame } from "../../e2e/harness/windowFrame.ts";

const ordinary = { product_bar: true, overlay: false, scalable: true };
const native = { label: "gtp-console", layout: "", frame: ordinary, decorated: false, resizable: true, maximizable: true };
const page = { bars: 1, barHeight: 32, maximize: true, edges: true };

test("a product bar replaces the system frame, except for the macOS button overlay", () => {
  assert.ok(matchesFrame(native, page, "linux"));
  assert.ok(matchesFrame(native, { ...page, edges: false }, "windows"));
  assert.ok(!matchesFrame({ ...native, frame: null }, page, "linux"));
  assert.ok(!matchesFrame({ ...native, decorated: true }, page, "linux"));
  for (const bars of [0, 2]) assert.ok(!matchesFrame(native, { ...page, bars }, "linux"));
  const mac = { ...native, decorated: true, overlay: true, frame: { ...ordinary, overlay: true } };
  const overlay = { bars: 1, barHeight: 30, maximize: false, edges: false };
  assert.ok(matchesFrame(mac, overlay, "mac"));
  assert.ok(!matchesFrame({ ...mac, overlay: false }, overlay, "mac"));
  assert.ok(!matchesFrame(mac, { ...overlay, maximize: true }, "mac"));
  assert.ok(!matchesFrame({ ...native, decorated: true }, overlay, "mac"));
});

test("a fixed window cannot advertise resizing, and a board has no bar", () => {
  const fixed = { ...native, label: "batch-table", resizable: false, frame: { ...ordinary, scalable: false } };
  const controls = { ...page, maximize: false, edges: false };
  assert.ok(matchesFrame(fixed, controls, "linux"));
  assert.ok(!matchesFrame(fixed, { ...controls, maximize: true }, "linux"));
  assert.ok(!matchesFrame(fixed, { ...controls, edges: true }, "linux"));
  assert.ok(!matchesFrame({ ...fixed, resizable: true }, controls, "linux"));
  const board = { ...native, label: "independent-main", frame: { ...ordinary, product_bar: false } };
  assert.ok(matchesFrame(board, { ...controls, bars: 0, barHeight: 0 }, "linux"));
  assert.ok(!matchesFrame(board, page, "linux"));
});

test("the journal checks every mounted layout, respecting GTK omissions and order", () => {
  const shell = { ...native, layout: "close:menu,minimize" };
  const shown = { ...page, maximize: false, leading: ["window.close"], trailing: ["window.minimize"] };
  const log = (...events: unknown[]) => events.map((event) => JSON.stringify(event)).join("\n");
  const event = { ...shell, page: shown };
  checkFrames(log(shell, { ...event, page: { ...shown, bars: 0 } }, event, shell, event), "linux");
  for (const wrong of [{ bars: 0 }, { bars: 2 }, { maximize: true }, { leading: [] }, { trailing: ["window.close"] }]) {
    assert.throws(() => checkFrames(log(shell, { ...event, page: { ...shown, ...wrong } }, shell, event), "linux"), /gtp-console/);
    assert.throws(() => checkFrames(log(shell, event, { ...event, page: { ...shown, ...wrong } }, event), "linux"), /gtp-console/);
  }
  assert.throws(() => checkFrames(log(shell), "linux"), /gtp-console/);
  assert.throws(() => checkFrames(log({ label: "unregistered", frame: null }), "linux"), /unregistered/);
});
