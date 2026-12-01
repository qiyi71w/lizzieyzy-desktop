// 性能优化's benchmark output gathered from the published parts: each view carries only the lines
// the UI has not received, a full view (a reloaded window) all kept lines.
import assert from "node:assert/strict";
import { test } from "node:test";

import type { BenchmarkOutput } from "../src/contract/generated.ts";
import { OutputLog } from "../src/setup/benchmarkOutput.ts";

const part = (start: number, lines: string[], omitted = 0, taskId = 1): BenchmarkOutput => ({ taskId, start, lines, omitted });

test("parts join in order, and a full view repeating kept lines adds only the new ones", () => {
  const log = new OutputLog();
  log.apply(part(0, ["a", "b"]));
  log.apply(part(2, ["c"]));
  log.apply(part(0, ["a", "b", "c", "d"]));
  assert.deepEqual([log.lines, log.omitted, log.end], [["a", "b", "c", "d"], 0, 4]);
});

test("lines the core no longer keeps leave from the front and are counted", () => {
  const log = new OutputLog();
  log.apply(part(0, ["a", "b", "c"]));
  log.apply(part(3, ["d"], 2));
  assert.deepEqual([log.lines, log.omitted, log.end], [["c", "d"], 2, 4]);
});

test("a new run, or a part after a gap, starts over from that part", () => {
  const log = new OutputLog();
  log.apply(part(0, ["a", "b"]));
  log.apply(part(0, [], 0, 2));
  assert.deepEqual([log.taskId, log.lines, log.omitted], [2, [], 0]);
  log.apply(part(5, ["f"], 0, 2));
  assert.deepEqual([log.lines, log.omitted], [["f"], 5]);
});
