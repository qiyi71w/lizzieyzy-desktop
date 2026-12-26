import assert from "node:assert/strict";
import test from "node:test";
import { currentToolInput, currentToolWindow, numberEdits, onPress } from "../src/tsumego/wire.ts";

test("a number typed back after Enter goes on blur even without change, once per edit", () => {
  const changes: string[] = [];
  const field = Object.assign(new EventTarget(), { value: "3", dataset: { key: "wall" } }) as HTMLInputElement;
  let applying = false;
  const drafts: { wall: string; edit: number }[] = [];
  const edits = numberEdits(() => !applying, (_, event, value, edit) => {
    if (event === "change") changes.push(value);
    else drafts.push({ wall: value, edit });
  });
  edits.bind(field);
  edits.show(field, { values: { wall: "3" }, drafts: [], editEpoch: 1 }, true);
  const echo = () => {
    const { wall, edit } = drafts.shift()!;
    edits.show(field, { values: { wall }, drafts: ["wall"], edits: { wall: edit }, editEpoch: 1 }, false);
  };
  const type = (value: string) => {
    field.value = value;
    field.dispatchEvent(new Event("input"));
  };
  const enter = () => field.dispatchEvent(Object.assign(new Event("keydown"), { key: "Enter" }));
  type("5");
  enter();
  enter();
  echo();
  type("3");
  type("4");
  type("3");
  echo(); // The first 3 is not the last edit's receipt.
  echo();
  assert.equal(field.value, "3");
  echo();
  field.dispatchEvent(new Event("blur"));
  field.dispatchEvent(new Event("change"));
  assert.deepEqual(changes, ["5", "3"]);

  for (let i = 0; i < 2; i++) {
    type("16");
    echo();
    field.dispatchEvent(new Event("change"));
    field.dispatchEvent(new Event("blur"));
  }
  assert.deepEqual(changes, ["5", "3", "16", "16"]);

  type("4");
  applying = true;
  field.dispatchEvent(new Event("blur"));
  edits.show(field, { values: { wall: "4" }, drafts: [], editEpoch: 2 }, true);
  applying = false;
  field.dispatchEvent(new Event("change"));
  enter();
  type("3");
  edits.reset();
  field.dispatchEvent(new Event("blur"));
  edits.show(field, { values: { wall: "2" }, drafts: [], editEpoch: 3 }, true);
  assert.equal(field.value, "2");
  assert.deepEqual(changes, ["5", "3", "16", "16"]);
});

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

