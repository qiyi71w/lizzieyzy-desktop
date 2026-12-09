// A start-up notice (the unfinished move of version 0.1.0's data, ui/src/dataMove.ts) and the
// first-use guide due at one start: the notice shows first and the guide opens only once it is
// closed (ui/src/startNotices.ts, as main.ts opens the guide). Run with `npm test`.
import assert from "node:assert/strict";
import { test } from "node:test";
import { startNotice, startNoticesClosed } from "../src/startNotices.ts";

test("with no notice the guide opens at once", async () => {
  const shown: string[] = [];
  await startNoticesClosed().then(() => void shown.push("guide"));
  assert.deepEqual(shown, ["guide"]);
});

test("the guide waits until the notice is closed", async () => {
  const shown: string[] = [];
  const notice = Promise.withResolvers<void>();
  shown.push("notice");
  startNotice(notice.promise);
  const guide = startNoticesClosed().then(() => void shown.push("guide"));
  // Every pending promise job runs before the next turn of the event loop.
  const turn = Promise.withResolvers<void>();
  setImmediate(turn.resolve);
  await turn.promise;
  assert.deepEqual(shown, ["notice"], "the guide is not over the notice");
  notice.resolve();
  await guide;
  assert.deepEqual(shown, ["notice", "guide"]);
});
