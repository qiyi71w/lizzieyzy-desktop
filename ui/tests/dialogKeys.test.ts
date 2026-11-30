// Message / confirm dialogs' keys (ui/src/dialogKeys.ts, used by dialogs.ts `show`): an input
// method's Enter and Escape stay with the composition; plain Enter and Escape answer the dialog.
// Run with `npm test` (Node 22.18 or later runs the TypeScript directly).
import assert from "node:assert/strict";
import { test } from "node:test";
import { dialogKey } from "../src/dialogKeys.ts";

const key = (key: string, more: Partial<{ isComposing: boolean; keyCode: number; onButton: boolean }> = {}) =>
  dialogKey({ key, isComposing: false, keyCode: key === "Enter" ? 13 : key === "Escape" ? 27 : 9, onButton: false, ...more });

test("Enter and Escape while an input method composes leave the dialog open (WebView2: isComposing)", () => {
  assert.equal(key("Enter", { isComposing: true }), null);
  assert.equal(key("Escape", { isComposing: true }), null);
});

test("the same keys as WKWebView reports them during a composition (keyCode 229) leave it open too", () => {
  assert.equal(key("Enter", { keyCode: 229 }), null);
  assert.equal(key("Escape", { keyCode: 229 }), null);
});

test("plain Enter chooses the primary button and plain Escape dismisses", () => {
  assert.equal(key("Enter"), "primary");
  assert.equal(key("Escape"), "dismiss");
});

test("Enter on a button is the button's own press; Tab cycles the focus", () => {
  assert.equal(key("Enter", { onButton: true }), null);
  assert.equal(key("Tab"), "cycle");
});
