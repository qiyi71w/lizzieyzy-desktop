import assert from "node:assert/strict";
import test from "node:test";
import { currentToolInput, currentToolWindow, onPress } from "../src/tsumego/wire.ts";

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

test("a press begins once, also when the system left out its pointerdown, and never as it ends", () => {
  const panel = new EventTarget();
  const begun: string[] = [];
  onPress(panel, (event) => begun.push(event.type));
  const send = (...types: string[]) => types.forEach((type) => panel.dispatchEvent(new Event(type)));
  send("pointerdown", "mousedown", "pointerup", "mouseup", "click");
  assert.deepEqual(begun, ["pointerdown"]);
  send("mousedown", "mouseup", "click"); // After a title bar drag on Wayland.
  assert.deepEqual(begun, ["pointerdown", "mousedown"]);
  send("pointerdown", "pointerup", "mousedown", "mouseup", "click"); // A finger's mouse events follow its release.
  assert.deepEqual(begun, ["pointerdown", "mousedown", "pointerdown"]);
});

