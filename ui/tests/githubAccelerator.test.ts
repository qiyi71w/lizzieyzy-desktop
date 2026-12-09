// 网络设置's GitHub download accelerator as 保存设置 checks it (ui/src/engine/accelerator.ts): the
// same table as the core's `the_accelerator_is_saved_only_in_the_format_the_interface_checks`
// (crates/lizzie-core/tests/update.rs), so the field refuses exactly what the core would.
// Run with `npm test`.
import assert from "node:assert/strict";
import { test } from "node:test";
import { githubAccelerator } from "../src/engine/accelerator.ts";

test("an empty field or a whole https:// address is taken, ending in a slash", () => {
  for (const [input, kept] of [
    ["", ""],
    [" \thttps://acc.test/gh\r\n", "https://acc.test/gh/"],
    ["https://acc.test/", "https://acc.test/"],
    ["https://acc.test:8443/gh/", "https://acc.test:8443/gh/"],
  ]) assert.equal(githubAccelerator(input), kept, JSON.stringify(input));
});

test("anything that does not start with https:// and a host, holds a user name or password, or holds other characters, is refused", () => {
  for (const input of [
    "https:mirror.example/",
    "https:/mirror.example/",
    "https:///mirror.example/",
    "HTTPS://acc.test/",
    "http://acc.test/",
    "https://",
    "https://acc.test/?x=1",
    "https://acc.test/#top",
    "https://acc.test\\gh/",
    "https://acc .test/",
    "https://acc.test/\u0085",
    "\u0085https://acc.test/",
    "\u00a0https://acc.test/",
    "https://acc.test/\u3000",
    "https://bücher.example/",
    "https://user@acc.test/",
    "https://user:secret@acc.test/gh/",
    "https://:secret@acc.test/",
    "https://@acc.test/",
    " https://user:secret@acc.test",
  ]) assert.equal(githubAccelerator(input), null, JSON.stringify(input));
});
