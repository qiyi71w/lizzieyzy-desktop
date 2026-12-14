// When no address delivers an update package, the failure says why the last one failed; a portable
// update that met a link or junction says where (ui/src/updateText.ts), in each language. Run with
// `npm test`.
import assert from "node:assert/strict";
import { test } from "node:test";
import type { SourceFailure } from "../src/contract/generated.ts";
import { setLanguage } from "../src/i18n/index.ts";
import { lastAddressText, linkStopText } from "../src/updateText.ts";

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
  { type: "Tls" },
  { type: "RedirectRefused" },
  { type: "InvalidRange" },
  { type: "UnexpectedContent" },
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

test("a portable update stopped at a link names the location in every language", () => {
  const location = String.raw`D:\LizzieYzy Next\readboard`;
  for (const language of LANGUAGES) {
    setLanguage(language);
    const stopped = linkStopText("Link", location);
    const unrestored = linkStopText("Unrecovered", location);
    for (const text of [stopped, unrestored]) {
      assert.ok(text?.includes(location) && !text.includes("{"), `${language}: ${text}`);
    }
    assert.notEqual(stopped, unrestored, language);
  }
  // Without a location the failure keeps its usual sentence.
  assert.equal(linkStopText("Unrecovered", null), null);
  assert.equal(linkStopText("InUse", location), null);
});

test("an unrecovered update whose work folder is a link asks for that folder back, in every language", () => {
  const work = String.raw`D:\LizzieYzy Next\.lizzieyzy-update`;
  const inside = String.raw`D:\LizzieYzy Next\readboard`;
  for (const language of LANGUAGES) {
    setLanguage(language);
    const workFolder = linkStopText("UnrecoveredWorkFolder", work);
    const subfolder = linkStopText("Unrecovered", inside);
    assert.ok(workFolder?.includes(work) && !workFolder.includes("{"), `${language}: ${workFolder}`);
    // The folder to put back, by name, and where to get the program when it is gone.
    assert.ok(workFolder.split(".lizzieyzy-update").length > 2 && workFolder.includes("Release"), `${language}: ${workFolder}`);
    assert.ok(subfolder?.includes(inside), `${language}: ${subfolder}`);
    assert.notEqual(workFolder, linkStopText("Unrecovered", work), `${language}: the subfolder sentence is not used`);
  }
});
