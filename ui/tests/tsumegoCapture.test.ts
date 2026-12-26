import assert from "node:assert/strict";
import { registerHooks } from "node:module";
import { test } from "node:test";
import { channel } from "./panelParts.ts";

const hints: string[] = [];
const errors: string[] = [];
Object.assign(globalThis, { hints, errors });
registerHooks({
  resolve(specifier, context, next) {
    if (["../availability", "../dialogs", "../match/dialogs", "../display/dialogs", "../engine/controls"].includes(specifier)) {
      const dialogs = `export const messageNoModal = text => globalThis.hints.push(text);
        export const message = (_, text) => globalThis.errors.push(text);
        export const dialogOpen = () => false, confirm = async () => true;
        export const button = null, checkbox = null, footer = null, primaryButton = null, row = null, switchRow = null;
        export const gameTypeReason = null, closeBox = null, formPanel = null, parseJavaInt = null;`;
      return { url: `data:text/javascript,${encodeURIComponent(dialogs)}`, shortCircuit: true };
    }
    return next(specifier, context);
  },
});
const { startCapture } = await import("../src/tsumego/dialogs.ts");

test("Mac capture only explains missing access on the first denial, not on a successful or failed capture", async () => {
  document.documentElement.dataset.os = "mac";
  channel.state.view = { document: { id: 1 } };
  channel.run = async () => ({ type: "Done" });
  let access: boolean | undefined = true;
  let fail = false;
  let starts = 0;
  channel.invoke = async (command) => {
    if (command === "tsumego_capture_access") {
      if (access === undefined) throw new Error("preflight failed");
      return access;
    }
    assert.equal(command, "start_tsumego_capture");
    starts++;
    if (fail) throw new Error("picture unavailable");
  };
  await startCapture();
  assert.deepEqual(hints, []);
  access = undefined;
  await startCapture();
  assert.deepEqual(hints, []);
  assert.deepEqual(errors, []);
  access = true;
  fail = true;
  await startCapture();
  assert.match(errors[0], /picture unavailable/);
  assert.deepEqual(hints, []);
  fail = false;
  access = false;
  const preflight = channel.invoke;
  channel.invoke = async (command) => {
    if (command === "tsumego_capture_access") channel.state.view = { document: { id: 2 } };
    return preflight(command);
  };
  await startCapture();
  assert.deepEqual(hints, []);
  assert.equal(starts, 3);
  channel.invoke = preflight;
  await startCapture();
  assert.equal(hints.length, 1);
  assert.match(hints[0], /录屏与系统录音/);
  await startCapture();
  assert.equal(hints.length, 1);
  assert.equal(starts, 5);
});
