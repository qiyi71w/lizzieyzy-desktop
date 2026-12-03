// 终局点目's result line (ui/src/analysis/scoreText.ts): Java writes the winner's words, the margin
// and the unit one after the other, so the English words must leave room around the margin.
// Run with `npm test` (Node 22.18 or later runs the TypeScript directly).
import assert from "node:assert/strict";
import { test } from "node:test";
import { setLanguage } from "../src/i18n/index.ts";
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

// Only the English words changed; the other languages show what they showed before.
test("the other languages keep their result lines", () => {
  const expected = {
    ZhCn: ["黑胜4目", "白胜0.5目", "黑胜（和棋，黑方最先放弃着手）"],
    ZhTw: ["黑勝4目", "白勝0.5目", "黑勝（和棋，黑方最先放棄著手）"],
    JaJp: ["黒:4目リード", "白:0.5目リード", "黒勝ち（持碁、黒が先にパス）"],
    KoKr: ["흑승4 포인트", "백승0.5 포인트", "흑승 (무승부, 흑이 먼저 패스)"],
    ThTh: ["ชนะดำ4 คะแนน", "ขาวชนะ0.5 คะแนน", "ชนะดำ (เสมอ ดำผ่านก่อน)"],
  } as const;
  for (const [language, [black, white, draw]] of Object.entries(expected)) {
    setLanguage(language as keyof typeof expected);
    assert.equal(scoreResultText({ type: "Win", winner: "Black", margin: "4" }), black);
    assert.equal(scoreResultText({ type: "Win", winner: "White", margin: "0.5" }), white);
    assert.equal(scoreResultText({ type: "DrawToFirstPasser", winner: "Black" }), draw);
  }
});
