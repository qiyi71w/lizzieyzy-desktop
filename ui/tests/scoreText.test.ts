// 终局点目's result line (ui/src/analysis/scoreText.ts): Java writes the winner's words, the margin
// and the unit one after the other, so the English words must leave room around the margin.
// Run with `npm test` (Node 22.18 or later runs the TypeScript directly).
import assert from "node:assert/strict";
import { test } from "node:test";
import { setLanguage, t } from "../src/i18n/index.ts";
import { scoreResultText } from "../src/analysis/scoreText.ts";

// setLanguage also sets the document language.
Object.assign(globalThis, { document: { documentElement: {} } });

test("the English result keeps the margin apart from the words before and after it", () => {
  setLanguage("EnUs");
  for (const winner of ["Black", "White"] as const) {
    for (const margin of ["4", "0.5", "12.5"]) {
      const text = scoreResultText({ type: "Win", winner, margin });
      const at = text.indexOf(margin);
      assert.ok(at > 0, text);
      assert.match(text.slice(0, at), /[A-Za-z] $/, text);
      assert.match(text.slice(at + margin.length), /^ [a-z]/, text);
    }
  }
});

test("a Go draw keeps Java's word, which differs from the Gomoku draw of an engine game in Japanese", () => {
  setLanguage("JaJp");
  assert.notEqual(t("ScoreResult.draw"), t("EngineGameInfo.gomokuDraw"));
  assert.equal(scoreResultText({ type: "Draw" }), t("ScoreResult.draw"));
});
