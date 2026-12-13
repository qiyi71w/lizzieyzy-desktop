// A running download's source, speed, time left and source switches (ui/src/downloadProgress.ts),
// and what a failed download says (ui/src/setup/setupText.ts), in each language. Run with
// `npm test`.
import assert from "node:assert/strict";
import { mock, test } from "node:test";
import type { DownloadSourceInfo, DownloadSwitchNotice, DownloadSwitchReason, LocalFailure } from "../src/contract/generated.ts";
import { setLanguage } from "../src/i18n/index.ts";
import { recentSwitch, switchText, transferText } from "../src/downloadProgress.ts";
import { localFailureText, sourcesFailedText } from "../src/setup/setupText.ts";

// setLanguage also sets the document language.
Object.assign(globalThis, { document: { documentElement: {} } });

const LANGUAGES = ["ZhCn", "ZhTw", "EnUs", "JaJp", "KoKr", "ThTh"] as const;
const GITHUB: DownloadSourceInfo = { kind: { kind: "github" }, label: "GitHub", destination: "github.com" };
const SITE: DownloadSourceInfo = { kind: { kind: "site", id: "alpha" }, label: "Alpha Mirror", destination: "alpha.test" };
const CUSTOM: DownloadSourceInfo = { kind: { kind: "custom" }, label: "", destination: "mirror.example.test:8443" };
const notice = (reason: DownloadSwitchReason, from: DownloadSourceInfo | null = GITHUB, seq = 1): DownloadSwitchNotice => ({ from, to: SITE, reason, seq });

test("a transfer without a measured speed or time left shows none", () => {
  for (const language of LANGUAGES) {
    setLanguage(language);
    assert.deepEqual(transferText({}), { source: null, speed: null, remaining: null }, language);
    const started = transferText({ source: GITHUB, bytesPerSec: 0 });
    assert.equal(started.remaining, null, language);
    assert.ok(started.source?.includes("GitHub") && started.speed?.startsWith("0 B"), `${language}: ${JSON.stringify(started)}`);
  }
});

test("time left reads as a clock in every language", () => {
  for (const language of LANGUAGES) {
    setLanguage(language);
    const { remaining, speed } = transferText({ bytesPerSec: 2.5 * 1024 * 1024, etaSecs: 80 });
    assert.ok(remaining?.includes("01:20") && !remaining.includes("{"), `${language}: ${remaining}`);
    assert.equal(speed, "2.5 MB/s", language);
    assert.ok(transferText({ etaSecs: 3725 }).remaining?.includes("1:02:05"), language);
  }
});

test("a custom accelerator is named with its host", () => {
  for (const language of LANGUAGES) {
    setLanguage(language);
    const source = transferText({ source: CUSTOM }).source;
    assert.ok(source?.includes("mirror.example.test:8443") && !source.includes("{"), `${language}: ${source}`);
  }
});

test("each reason to switch says which sources and why, and a first source is no switch", () => {
  const reasons: DownloadSwitchReason[] = ["slowConnect", "slowSpeed", "stalled", "failed"];
  for (const language of LANGUAGES) {
    setLanguage(language);
    const texts = reasons.map((reason) => switchText(notice(reason)));
    for (const text of texts) assert.ok(text?.includes("GitHub") && text.includes("Alpha Mirror") && !text.includes("{"), `${language}: ${text}`);
    assert.equal(new Set(texts).size, texts.length, `${language}: ${texts.join(" | ")}`);
    assert.ok(switchText(notice("selected"))?.includes("Alpha Mirror"), language);
    assert.equal(switchText(notice("selected", null)), null, language);
  }
});

test("a switch is told for a moment, then the place is drawn again without it", () => {
  setLanguage("EnUs");
  mock.timers.enable({ apis: ["setTimeout", "Date"], now: 1_000_000 });
  try {
    let repaints = 0;
    const repaint = () => { repaints++; };
    const switched = notice("stalled");
    assert.ok(recentSwitch("test:1", switched, repaint));
    mock.timers.tick(7_000);
    assert.ok(recentSwitch("test:1", switched, repaint), "still told within the moment");
    mock.timers.tick(1_100);
    assert.equal(repaints, 1, "drawn again once the moment is over");
    assert.equal(recentSwitch("test:1", switched, repaint), null);
    // The next switch of the same download is told again.
    assert.ok(recentSwitch("test:1", notice("failed", SITE, 2), repaint));
    // A new transfer that has not switched forgets the last one: its own identical switch is told.
    mock.timers.tick(9_000);
    assert.equal(recentSwitch("test:1", undefined, repaint), null);
    assert.ok(recentSwitch("test:1", notice("failed", SITE, 2), repaint));
  } finally {
    mock.timers.reset();
  }
});

test("a download this computer could not write says what to fix, by cause", () => {
  const causes: LocalFailure[] = ["Space", "Permission", "Other"];
  for (const language of LANGUAGES) {
    setLanguage(language);
    const texts = causes.map(localFailureText);
    for (const text of texts) assert.ok(text && !text.includes("{"), `${language}: ${text}`);
    assert.equal(new Set(texts).size, texts.length, `${language}: ${texts.join(" | ")}`);
  }
});

test("a download no address delivered adds why the last one failed, and offers a source change only for a file that follows it", () => {
  for (const language of LANGUAGES) {
    setLanguage(language);
    const text = sourcesFailedText({ type: "Http", status: 503 }, true);
    assert.ok(text.split("\n").length === 2 && text.includes("503"), `${language}: ${text}`);
    assert.equal(sourcesFailedText({ type: "Other" }, true).split("\n").length, 1, language);
    const direct = sourcesFailedText({ type: "Other" }, false);
    assert.ok(direct && direct !== sourcesFailedText({ type: "Other" }, true), `${language}: ${direct}`);
  }
});
