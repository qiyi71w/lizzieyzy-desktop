// The follow's status line and the live list's 状态 in each interface language: what the core
// sends (an `Online.*` key and its arguments, a live game's status) becomes that language's
// sentence with the arguments in its places, never the key or another language's text.
// Run with `npm test`.
import assert from "node:assert/strict";
import { test } from "node:test";
import type { Language, LiveGameView, OnlineText } from "../src/contract/generated.ts";
import { productIn, setLanguage } from "../src/i18n/index.ts";
import { liveStatusText, onlineText } from "../src/online/text.ts";

Object.assign(globalThis, { document: { documentElement: {} } });

const LANGUAGES: Exclude<Language, "System">[] = ["ZhCn", "ZhTw", "EnUs", "JaJp", "KoKr", "ThTh"];
const HAN = /\p{Script=Han}/u;

/** Every status the core sends for the web window and the follows, with sample arguments; the
 *  `source` ones start with the source's name. */
const SENT: { text: OnlineText; source?: true }[] = [
  { text: { key: "Online.started", args: ["yikeLive"] }, source: true },
  { text: { key: "Online.startedInRoom", args: ["yikeUnite", "66304678"] }, source: true },
  { text: { key: "Online.startedInRoom", args: ["yikeNewLive", "186031"] }, source: true },
  { text: { key: "Online.startedInRoom", args: ["yikeGame", "15630642"] }, source: true },
  { text: { key: "Online.moveInRoom", args: ["yikeUnite", "66304678", "128"] }, source: true },
  { text: { key: "Online.urlUnrecognized", args: [] } },
  { text: { key: "Online.fetchFailed", args: ["connection reset by peer"] } },
  { text: { key: "Online.httpStatus", args: ["502"] } },
  { text: { key: "Online.parseFailed", args: ["expected value at line 1 column 1"] } },
  { text: { key: "Online.stopped", args: [] } },
  { text: { key: "Online.noSyncTask", args: [] } },
];

/** The sentence a language's table gives for `sent`, its source named in that language. */
function expected(language: Exclude<Language, "System">, sent: (typeof SENT)[number]): string {
  const { key, args } = sent.text;
  if (!sent.source) return productIn(language, key, ...args);
  const [source, ...rest] = args;
  return productIn(language, key, productIn(language, `Online.source.${source}`), ...rest);
}

test("each status the core sends is a sentence of the interface language with its details in place", () => {
  for (const language of LANGUAGES) {
    setLanguage(language);
    for (const sent of SENT) {
      const shown = onlineText(sent.text);
      const what = `${language} ${sent.text.key}(${sent.text.args.join(", ")})`;
      assert.equal(shown, expected(language, sent), what);
      assert.ok(!shown.includes(sent.text.key) && !shown.includes("Online."), `${what}: no key shown`);
      assert.ok(!/\{\d\}/.test(shown), `${what}: every placeholder filled`);
      // The details appear as they came; the source's name is translated, never its code.
      const details = sent.source ? sent.text.args.slice(1) : sent.text.args;
      for (const detail of details) assert.ok(shown.includes(detail), `${what}: ${detail}`);
      if (sent.source) assert.ok(!shown.includes(sent.text.args[0]), `${what}: source named`);
      // No fallback to the Chinese tables: these languages show no Han characters here.
      if (language === "EnUs" || language === "KoKr" || language === "ThTh") assert.ok(!HAN.test(shown), `${what}: ${shown}`);
      if (language !== "ZhCn" && language !== "ZhTw") {
        setLanguage("ZhCn");
        const chinese = onlineText(sent.text);
        setLanguage(language);
        assert.notEqual(shown, chinese, `${what}: not the Chinese text`);
      }
    }
  }
});

test("the zh-CN statuses read as before", () => {
  setLanguage("ZhCn");
  assert.equal(onlineText({ key: "Online.startedInRoom", args: ["yikeUnite", "66304678"] }), "弈客对弈 房间 66304678 已启动");
  assert.equal(onlineText({ key: "Online.moveInRoom", args: ["yikeUnite", "66304678", "12"] }), "弈客对弈 房间 66304678 第 12 手");
  assert.equal(onlineText({ key: "Online.started", args: ["yikeLive"] }), "弈客直播 已启动");
  assert.equal(onlineText({ key: "Online.fetchFailed", args: ["HTTP 503"] }), "拉取异常: HTTP 503");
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
