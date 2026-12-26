// Ctrl+V in 改题 while the clipboard takes its time: what is pasted goes to the record it was
// pressed on.
import assert from "node:assert/strict";
import { test } from "node:test";
import { channel } from "./panelParts.ts";
import { bindSystemPaste } from "../src/chrome/paste.ts";

// Not a static import: the module resolves only with the hooks of panelParts.ts in place.
const { pasteFromBoard } = await import("../src/tsumego/pictures.ts");

/** Presses the keys on record 1, and answers that the clipboard holds text once `meanwhile` ran. */
async function paste(meanwhile: () => void) {
  const sent: unknown[] = [];
  channel.run = async (command, record) => {
    sent.push([(command as unknown as { type: string }).type, record]);
    return { type: "Done" };
  };
  const { promise, resolve } = Promise.withResolvers<unknown>();
  channel.invoke = () => promise;
  channel.state.view = { document: { id: 1 }, tsumego: { mode: "Frame", phase: "Editing" } };
  const pasted = pasteFromBoard();
  meanwhile();
  resolve({ type: "Text" });
  await pasted;
  return sent;
}

test("a game record is pasted for the problem the keys were pressed on, not for the one shown since", async () => {
  const sent = await paste(() => { channel.state.view = { document: { id: 2 } }; });
  assert.deepEqual(sent, [["PasteRecord", 1]]);
});

test("and as before when the problem stayed", async () => {
  const sent = await paste(() => {});
  assert.deepEqual(sent, [["PasteRecord", 1]]);
});

test("a board outside Edit problem reads only the record, even with a picture on the clipboard", async () => {
  const calls: unknown[] = [];
  channel.state.view = { document: { id: 4 } };
  channel.run = async (command, record) => { calls.push([command, record]); return { type: "Done" }; };
  channel.invoke = async command => { calls.push(command); return { type: "Picture", load: { type: "Cancelled" } }; };
  await pasteFromBoard();
  assert.deepEqual(calls, [[{ type: "PasteRecord", confirmed: false }, 4]]);
});

test("system paste follows focus, leaving fields to AppKit even inside a dialog", () => {
  let requests = 0;
  let blocked = false;
  let focused = true;
  Object.assign(globalThis, { HTMLTextAreaElement: class {}, HTMLSelectElement: class {} });
  Object.assign(document, { hasFocus: () => focused });
  bindSystemPaste(() => blocked, () => requests++);
  const paste = () => document.dispatchEvent(new Event("workbench-paste", { cancelable: true }));
  const board = document.createElement("button");
  board.focus();
  assert.equal(paste(), false);
  assert.equal(requests, 1);
  blocked = true;
  assert.equal(paste(), false);
  for (const type of ["text", "number"]) {
    const field = document.createElement("input");
    field.type = type;
    field.focus();
    assert.equal(paste(), true);
  }
  blocked = false;
  focused = false;
  board.focus();
  assert.equal(paste(), false);
  assert.equal(requests, 1);
});

test("an unavailable or empty clipboard never falls through to record replacement", async () => {
  const sent: unknown[] = [];
  channel.state.view = { document: { id: 1 }, tsumego: { mode: "Frame", phase: "Editing" } };
  channel.run = async command => { sent.push(command); return { type: "Done" }; };
  for (const type of ["Empty", "Unreadable"]) {
    channel.invoke = async () => ({ type });
    await pasteFromBoard();
  }
  assert.deepEqual(sent, []);
});

test("a picture returned after a problem switch is released without starting an import", async () => {
  const calls: string[] = [];
  const image = Promise.withResolvers<unknown>();
  channel.state.view = { document: { id: 1 }, tsumego: { mode: "Frame", phase: "Editing" } };
  channel.invoke = async command => {
    calls.push(command);
    if (command === "tsumego_image_paste") return image.promise;
  };
  channel.run = async ({ op }) => { calls.push(op.op); return { type: "Done" }; };
  const pending = pasteFromBoard();
  channel.state.view = { document: { id: 2 }, settings: { tsumego: { capture: {} } } };
  image.resolve({ type: "Picture", load: { type: "Loaded", width: 400, height: 400, detected: null } });
  await pending;
  assert.deepEqual(calls, ["tsumego_image_paste", "tsumego_image_close"]);
});
