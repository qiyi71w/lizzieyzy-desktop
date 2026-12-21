import assert from "node:assert/strict";
import test from "node:test";
import { currentToolInput, currentReadingWindow, readingToolKey } from "../src/tsumego/wire.ts";

test("tool clicks belong to the active session and enabled projection", () => {
  const clear = { kind: "action", event: "click", key: "tsumego.clear", token: "first", version: 4 } as const;
  assert.equal(currentToolInput(clear, "second", 4, true), false);
  assert.equal(currentToolInput(clear, "first", 5, true), false);
  assert.equal(currentToolInput(clear, "first", 4, false), false);
  assert.equal(currentToolInput(clear, "first", 4, true), true);
});

test("remote consent expires on tool recreation or close", () => {
  assert.ok(readingToolKey("tsumego.importReading.remote"));
  assert.equal(currentReadingWindow("new", "old", true), false);
  assert.equal(currentReadingWindow("old", "old", false), false);
  assert.equal(currentReadingWindow("old", "old", true), true);
});

