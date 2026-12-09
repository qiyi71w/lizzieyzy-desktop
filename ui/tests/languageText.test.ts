// Text in a language other than this session's (ui/src/i18n): the restart prompt after Settings >
// 语言 is in the chosen language, like Java Menu.selectLanguage, which loads that language's bundle
// and takes the current bundle's text when the key is missing there.
// Run with `npm test` (Node 22.18 or later runs the TypeScript directly).
import assert from "node:assert/strict";
import { test } from "node:test";
import { product, productIn, registerProduct, setLanguage, t, tIn } from "../src/i18n/index.ts";

// setLanguage also sets the document language.
Object.assign(globalThis, { document: { documentElement: {} } });

test("the restart prompt and its button are in the chosen language, not the session's", () => {
  setLanguage("ZhCn");
  assert.equal(tIn("EnUs", "Lizzie.hint.restart"), "Please restart Lizzie to apply changes.");
  assert.equal(productIn("EnUs", "close"), "Close");
  assert.equal(t("Lizzie.hint.restart"), "重新打开Lizzie后设置生效!");

  setLanguage("EnUs");
  assert.equal(tIn("JaJp", "Lizzie.hint.restart"), "Lizzieyzyを再起動すると変更内容が反映されます。");
  assert.equal(productIn("JaJp", "close"), "閉じる");
  assert.equal(product("close"), "Close");
});

test("a text the chosen language lacks is the session language's", () => {
  // A message one language has not got (registerProduct's types require all six; this stands for a
  // table that lacks it).
  registerProduct({ ZhCn: { languageTextOnlyZh: "仅中文" }, EnUs: { languageTextOnlyZh: "English only" } } as never);
  setLanguage("ZhCn");
  assert.equal(productIn("JaJp", "languageTextOnlyZh"), "仅中文");
  setLanguage("EnUs");
  assert.equal(productIn("KoKr", "languageTextOnlyZh"), "English only");
  // Java's bundles have no table for 系统默认 itself; it resolves first, else the session's text.
  assert.equal(tIn("System", "Lizzie.hint.restart"), "Please restart Lizzie to apply changes.");
});

test("the deep analysis settings dialog title matches its menu item in every language", () => {
  for (const language of ["ZhCn", "ZhTw", "EnUs", "JaJp", "KoKr", "ThTh"] as const) {
    const title = tIn(language, "AnalysisSettings.title");
    const menu = tIn(language, "Menu.flashAnalyzeSettings");
    assert.ok(title && title !== "AnalysisSettings.title", language);
    assert.equal(title, menu, language);
  }
});
