import assert from "node:assert/strict";
import { test } from "node:test";
import type { ConfigHistoryView, ImportEngineView, ImportFileView } from "../src/contract/generated.ts";
import { setLanguage } from "../src/i18n/index.ts";
import { configChoices } from "../src/javaConfigChoices.ts";
import { copyErrorText, copyTag, copyVerdict, fileLines } from "../src/javaImportCopy.ts";

const element = () => ({
  dataset: {}, children: [] as unknown[],
  append(...nodes: unknown[]) { this.children.push(...nodes); },
  replaceChildren(...nodes: unknown[]) { this.children = nodes; },
  setAttribute() {}, contains: () => false,
});
Object.assign(globalThis, { document: { documentElement: {}, activeElement: null, createElement: element } });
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
test("a chosen config version outlives plans that fail, not a plan without that config or with another", () => {
  setLanguage("EnUs");
  const history = (identity: string, change: "Source" | "Missing"): ConfigHistoryView => ({ identity, source_choice: `${identity}-java`, selected: `${identity}-java`,
    versions: [{ change, path: "/product/engine.cfg", users: ["#1 Alpha"], choice: `${identity}-local` }] });
  const planned = (...groups: ConfigHistoryView[]) => groups.map((config): ImportFileView => ({ ...weight, kind: "Config", config }));
  for (const change of ["Source", "Missing"] as const) {
    const one = planned(history("one", change));
    const choices = configChoices(element() as unknown as HTMLElement, () => {});
    choices.update(one, true);
    assert.deepEqual([choices.tokens(), choices.impacts().length], [[], 0]);
    choices.draft.set("one", 1);
    for (let failed = 0; failed < 2; failed++) {
      assert.equal(choices.update(null, true), false);
      assert.deepEqual(choices.tokens(), ["one-local"]);
      assert.equal(choices.impacts().length, change === "Missing" ? 1 : 0, "what the choice affects is still said");
    }
    choices.update(one, true);
    assert.deepEqual(choices.tokens(), ["one-local"], "asked for again once a plan works");
    choices.update(null, true);
    choices.update(planned(history("two", change)), true);
    assert.deepEqual([choices.tokens(), choices.draft.size], [[], 0], "never for another set of versions");
    choices.draft.set("two", 1);
    choices.update([], true);
    assert.deepEqual([choices.tokens(), choices.draft.size], [[], 0], "gone with its config");
  }
  // A form opened again with an earlier draft, whose first plan fails.
  const reopened = configChoices(element() as unknown as HTMLElement, () => {}, new Map([["one", 1]]));
  reopened.update(null, true);
  assert.equal(reopened.update(planned(history("one", "Source")), true), true, "the plan has to be asked for with it");
  assert.deepEqual(reopened.tokens(), ["one-local"]);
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
