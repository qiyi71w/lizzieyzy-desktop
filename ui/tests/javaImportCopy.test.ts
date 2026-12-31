import assert from "node:assert/strict";
import { test } from "node:test";
import type { ImportEngineView, ImportFileView } from "../src/contract/generated.ts";
import { setLanguage } from "../src/i18n/index.ts";
import { copyErrorText, copyTag, copyVerdict, fileLines } from "../src/javaImportCopy.ts";

Object.assign(globalThis, { document: { documentElement: {} } });
const entries = [{ index: 1, name: "Twin" }, { index: 3, name: "Twin" }] as ImportEngineView[];
const weight: ImportFileView = {
  config: null,
  source: "/Java path/net.bin.gz", destination: `/resources/${"long folder/".repeat(30)}net-1.bin.gz`,
  kind: "Weight", reuse: true, users: [1, 3], analysis: false, original_users: [3], original_analysis: false,
};

test("history labels distinguish both sides, missing and converged versions in each language", () => {
  const names = new Set<string>();
  for (const language of ["ZhCn", "ZhTw", "EnUs", "JaJp", "KoKr", "ThTh"] as const) {
    setLanguage(language);
    const labels = new Set<string>();
    for (const change of ["Source", "Local", "Both", "Unchanged", "Equal", "Missing", "Unavailable", "Restored", "Reused", "Copied"] as const) {
      const config = { identity: "v", selected: null, source_choice: "java", versions: [
        { change, path: "/previous copy/engine.cfg", users: ["#1 Alpha", "#3 Beta"], choice: "old" },
      ] };
      const file = { ...weight, kind: "Config" as const, config };
      const lines = fileLines(file, [], true, false);
      assert.equal(lines.at(-1), "/previous copy/engine.cfg");
      assert.match(lines.at(-2)!, /#1 Alpha.*#3 Beta/);
      assert.doesNotMatch(fileLines(file, [], false, false).join(" "), /Alpha|previous copy/);
      labels.add(lines.at(-2)!);
      names.add(lines.at(-2)!);
    }
    assert.equal(labels.size, 10);
  }
  assert.equal(names.size, 60);
});
test("a copy that would lose a password names the engines and the way out in each language", () => {
  const shown = new Set<string>();
  for (const language of ["ZhCn", "ZhTw", "EnUs", "JaJp", "KoKr", "ThTh"] as const) {
    setLanguage(language);
    for (const key of ["product.jei_copyBlocked", "product.jei_pathBlocked", "product.jei_nameBlocked"]) {
      const text = copyErrorText(`${key}\n2, 5`, true);
      assert.equal(copyErrorText(`${key}\n2, 5`, false), "");
      assert.match(text, /2, 5/);
      assert.doesNotMatch(text, /product\.|\{0\}/);
      shown.add(text);
    }
    assert.match(copyErrorText("disk full", false), /disk full/);
    shown.add(copyVerdict(null, "product.jei_pathBlocked\n2, 5", false).text);
  }
  assert.equal(shown.size, 24);
});
test("the copy switch decides which of a plan's two problems blocks the import", () => {
  setLanguage("EnUs");
  const [path, name, copy] = ["path", "name", "copy"].map((key) => `product.jei_${key}Blocked\n2`);
  // [with the files copied, with them in place], then text and block for each switch position.
  const cases: [string | null, string | null, RegExp, boolean, RegExp, boolean][] = [
    [null, null, /^$/, false, /^$/, false],
    [copy, null, /Turn off file copying/, true, /^$/, false],
    [null, path, /^$/, false, /Turn on file copying/, true],
    [path, path, /Rename the folders/, true, /Rename the folders/, true],
    [name, name, /user name/, true, /user name/, true],
    ["disk full", null, /disk full/, true, /disk full/, false],
    ["disk full", path, /disk full/, true, /Rename the folders/, true],
  ];
  for (const [error, uncopied, on, onBlocked, off, offBlocked] of cases) {
    const [checked, unchecked] = [copyVerdict(error, uncopied, true), copyVerdict(error, uncopied, false)];
    assert.match(checked.text, on);
    assert.match(unchecked.text, off);
    assert.deepEqual([checked.blocked, unchecked.blocked], [onBlocked, offBlocked]);
  }
});
test("an analysis-only reimport distinguishes reused files from a mixed copy", () => {
  setLanguage("ZhCn");
  const original = { ...weight, destination: null, reuse: false };
  assert.equal(copyTag([weight, original]), "已复用");
  assert.equal(copyTag([weight, { ...weight, kind: "Config", reuse: false }]), "已复制");
  assert.match(fileLines(weight, entries, true, true)[2], /#2 Twin.*#4 Twin/);
});

test("a shared destination and the original location have different co-users", () => {
  setLanguage("EnUs");
  assert.deepEqual(fileLines(weight, entries, true, false), [
    "Weight: /Java path/net.bin.gz", `Reuse: ${weight.destination}`, "Also used by: #2 Twin, #4 Twin",
  ]);
  assert.deepEqual(fileLines(weight, entries, false, false), [
    "Weight: /Java path/net.bin.gz", "Keep in place. Do not move or delete this file.", "Also used by: #4 Twin",
  ]);
  assert.equal(fileLines({ ...weight, destination: null }, entries, true, true)[1],
    "Still in use here. Moving or deleting this file may prevent the engine from starting.");
});

test("each language distinguishes a new copy, reuse and keeping the original, without shortening paths", () => {
  const labels = new Set<string>();
  for (const language of ["ZhCn", "ZhTw", "EnUs", "JaJp", "KoKr", "ThTh"] as const) {
    setLanguage(language);
    const config = { ...weight, kind: "Config" as const, reuse: false };
    const copy = fileLines(config, entries, true, true);
    const reuse = fileLines(weight, entries, true, true);
    const reference = fileLines({ ...config, destination: null }, entries, true, true);
    assert.ok(copy[0].includes(config.source));
    assert.ok(copy[1].includes(config.destination!));
    assert.ok(reuse[1].includes(weight.destination!));
    assert.ok(!reference.join(" ").includes(config.destination!));
    assert.equal(new Set([copy[1], reuse[1], reference[1]]).size, 3);
    assert.match(copy[2], /#2 Twin.*#4 Twin/);
    labels.add(copy[1]);
  }
  assert.equal(labels.size, 6);
});
