// The follows' statuses and the live list in each interface language: what the core sends (an
// `OnlineText` key and its arguments, a live game's status) becomes that language's sentence with
// the arguments in their places, never the key or another language's text.
// Run with `npm test`.
import assert from "node:assert/strict";
import { test } from "node:test";
import type { Language, LiveGameView, OnlineText } from "../src/contract/generated.ts";
import { productIn, setLanguage, tIn } from "../src/i18n/index.ts";
import { liveStatusText, onlineText } from "../src/online/text.ts";

Object.assign(globalThis, { document: { documentElement: {} } });

const LANGUAGES: Exclude<Language, "System">[] = ["ZhCn", "ZhTw", "EnUs", "JaJp", "KoKr", "ThTh"];
const HAN = /\p{Script=Han}/u;

type Shown = Exclude<Language, "System">;

/** Every key the core sends for the follows, the web window and the live list, with sample
 *  arguments, the sentence each language's tables give for it and the details it carries. A Java
 *  status (`java`: the Java texts it is made of) can miss a text in a language's table, which then
 *  falls back to zh-CN; this product's tables cannot (`registerProduct` requires all six). */
const SENT: { text: OnlineText; expected: (l: Shown) => string; details: string[]; source?: true; java?: string[] }[] = [];
function own(key: string, args: string[], source?: true): void {
  const [first, ...rest] = args;
  SENT.push({
    text: { key, args },
    expected: (l) => (source ? productIn(l, key, productIn(l, `Online.source.${first}`), ...rest) : productIn(l, key, ...args)),
    details: source ? rest : args,
    source,
  });
}
function java(parts: string[], args: string[], compose: (texts: string[]) => string): void {
  SENT.push({ text: { key: parts[0], args }, expected: (l) => compose(parts.map((p) => tIn(l, p))), details: args, java: parts });
}
const alone = ([text]: string[]) => text;
// This product's status keys (crates/lizzie-core/src/workbench/online.rs): the source code comes
// first and shows as the source's name.
own("Online.started", ["yikeLive"], true);
own("Online.startedInRoom", ["yikeUnite", "66304678"], true);
own("Online.startedInRoom", ["yikeNewLive", "186031"], true);
own("Online.startedInRoom", ["yikeLive", "92011"], true);
own("Online.startedInRoom", ["yikeGame", "15630642"], true);
own("Online.moveInRoom", ["yikeUnite", "66304678", "128"], true);
own("Online.uniteNeedsPage", []);
own("Online.urlUnrecognized", []);
own("Online.fetchFailed", ["connection reset by peer"]);
own("Online.httpStatus", ["502"]);
own("Online.parseFailed", ["expected value at line 1 column 1"]);
own("Online.stopped", []);
own("Online.noSyncTask", []);
// Java keys keep Java's composition (YikeLiveDialog.java, OnlineDialog.java).
java(["YikeLiveDialog.loading"], [], alone);
java(["YikeLiveDialog.loaded", "YikeLiveDialog.loadedSuffix"], ["12"], ([loaded, suffix]) => `${loaded} 12 ${suffix}`);
java(["YikeLiveDialog.loadFailed"], ["timed out"], ([text]) => `${text}: timed out`);
java(["YikeLiveDialog.syncNoSgf"], [], alone);
java(["YikeLiveDialog.syncFailed"], [], alone);
java(["YikeLiveDialog.syncFailed"], ["room closed"], ([text]) => `${text}: room closed`);
java(["YikeLiveDialog.curveCompleting"], ["7"], ([text]) => text.replace("%d", "7"));
java(["YikeLiveDialog.syncedWatching"], [], alone);
java(["YikeLiveDialog.syncedFinished"], [], alone);
java(["YikeLiveDialog.curveWaiting"], [], alone);
java(["YikeLiveDialog.curveUpdated"], [], alone);
java(["YikeLiveDialog.curveFailed"], [], alone);
java(["OnlineDialog.lblError.text"], [], alone);

test("each status the core sends is a sentence of the interface language with its details in place", () => {
  for (const language of LANGUAGES) {
    for (const sent of SENT) {
      setLanguage(language);
      const shown = onlineText(sent.text);
      const what = `${language} ${sent.text.key}(${sent.text.args.join(", ")})`;
      assert.equal(shown, sent.expected(language), what);
      assert.ok(!shown.includes(sent.text.key) && !/\b(Online|YikeLiveDialog|OnlineDialog)\./.test(shown), `${what}: no key shown`);
      assert.ok(!/\{\d\}|%[sd]/.test(shown), `${what}: every placeholder filled`);
      // The details appear as they came; the source's name is translated, never its code.
      for (const detail of sent.details) assert.ok(shown.includes(detail), `${what}: ${detail}`);
      if (sent.source) assert.ok(!shown.includes(sent.text.args[0]), `${what}: source named`);
      // No fallback to the Chinese tables: these languages show no Han characters here.
      if (language === "EnUs" || language === "KoKr" || language === "ThTh") assert.ok(!HAN.test(shown), `${what}: ${shown}`);
      if (language === "ZhCn") continue;
      if (sent.java) {
        // A Java text missing from this language falls back to zh-CN in the shown and the expected
        // sentence alike, so each text the status is made of must be this language's own.
        for (const part of sent.java) assert.notEqual(tIn(language, part), tIn("ZhCn", part), `${what}: ${part} is not the zh-CN text`);
      } else if (language !== "ZhTw") {
        // zh-TW may share a product text with zh-CN.
        setLanguage("ZhCn");
        assert.notEqual(shown, onlineText(sent.text), `${what}: not the zh-CN text`);
      }
    }
  }
});

test("the live list's status is the language's, with the pinned mark and the server's result as sent", () => {
  const row = (over: Partial<LiveGameView>): LiveGameView => ({
    pinned: false, status: "Live", result: null, time: "", game: "", black: "", white: "", hands: 0, rate: null, attention: "", room_url: null, ...over,
  });
  for (const language of LANGUAGES) {
    setLanguage(language);
    assert.equal(liveStatusText(row({ status: "Upcoming" })), productIn(language, "Online.live.upcoming"), language);
    assert.equal(liveStatusText(row({ status: "Live", pinned: true })), `*${productIn(language, "Online.live.live")}`, language);
    assert.equal(liveStatusText(row({ status: "Finished" })), productIn(language, "Online.live.finished"), language);
    assert.equal(liveStatusText(row({ status: "Finished", result: "黑中盘胜", pinned: true })), "*黑中盘胜", language);
    assert.equal(liveStatusText(row({ status: "Unknown" })), productIn(language, "Online.live.unknown"), language);
    if (language === "EnUs" || language === "KoKr" || language === "ThTh") {
      assert.ok(!HAN.test(liveStatusText(row({ status: "Upcoming" }))), language);
    }
  }
});
