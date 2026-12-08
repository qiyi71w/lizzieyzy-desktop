// When no address delivers an update package, the failure says why the last one failed
// (ui/src/updateText.ts), in each language. Run with `npm test`.
import assert from "node:assert/strict";
import { test } from "node:test";
import type { SourceFailure } from "../src/contract/generated.ts";
import { setLanguage } from "../src/i18n/index.ts";
import { lastAddressText } from "../src/updateText.ts";

// setLanguage also sets the document language.
Object.assign(globalThis, { document: { documentElement: {} } });

const LANGUAGES = ["ZhCn", "ZhTw", "EnUs", "JaJp", "KoKr", "ThTh"] as const;
const FAILURES: SourceFailure[] = [
  { type: "Unreachable" },
  { type: "TimedOut" },
  { type: "Http", status: 404 },
  { type: "Http", status: 503 },
  { type: "Interrupted" },
  { type: "Intercepted" },
  { type: "WrongSize" },
];

test("each reason the last address failed has its own sentence in every language", () => {
  for (const language of LANGUAGES) {
    setLanguage(language);
    const texts = FAILURES.map((failure) => lastAddressText(failure));
    for (const [i, text] of texts.entries()) {
      assert.ok(text && !text.includes("{"), `${language} ${JSON.stringify(FAILURES[i])}: ${text}`);
    }
    assert.equal(new Set(texts).size, texts.length, `${language}: ${texts.join(" | ")}`);
    assert.ok(texts[2]!.includes("404") && texts[3]!.includes("503"), language);
  }
});

test("a failure with nothing more to say adds no line", () => {
  setLanguage("EnUs");
  assert.equal(lastAddressText({ type: "Other" }), null);
});
