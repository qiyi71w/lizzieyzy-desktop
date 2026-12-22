import assert from "node:assert/strict";
import test from "node:test";
import { currentToolInput, currentToolWindow } from "../src/tsumego/wire.ts";

test("tool clicks belong to the active session and enabled projection", () => {
  const clear = { kind: "action", event: "click", key: "tsumego.clear", token: "first", version: 4 } as const;
  assert.equal(currentToolInput(clear, "second", 4, true), false);
  assert.equal(currentToolInput(clear, "first", 5, true), false);
  assert.equal(currentToolInput(clear, "first", 4, false), false);
  assert.equal(currentToolInput(clear, "first", 4, true), true);
});

test("an answer asked for from the tool expires when the tool is recreated or closed", () => {
  assert.equal(currentToolWindow("new", "old", true), false);
  assert.equal(currentToolWindow("old", "old", false), false);
  assert.equal(currentToolWindow("old", "old", true), true);
});

