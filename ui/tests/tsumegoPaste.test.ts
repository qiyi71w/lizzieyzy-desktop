// Ctrl+V in 改题 while the clipboard takes its time: what is pasted goes to the record it was
// pressed on.
import assert from "node:assert/strict";
import { test } from "node:test";
import { channel } from "./panelParts.ts";

// Not a static import: the module resolves only with the hooks of panelParts.ts in place.
const { pasteInEditing } = await import("../src/tsumego/pictures.ts");

/** Presses the keys on record 1, and answers that the clipboard holds text once `meanwhile` ran. */
async function paste(meanwhile: () => void) {
  const sent: unknown[] = [];
  channel.run = async (command, record) => {
    sent.push([(command as unknown as { type: string }).type, record]);
    return { type: "Done" };
  };
  const { promise, resolve } = Promise.withResolvers<unknown>();
  channel.invoke = () => promise;
  channel.state.view = { document: { id: 1 } };
  const pasted = pasteInEditing();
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
