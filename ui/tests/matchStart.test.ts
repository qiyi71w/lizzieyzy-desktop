// When the 引擎对局 dialog closes after 确定 (ui/src/match/start.ts): it closes once the game has
// started, also when the game ends as it starts (a Gomoku position the rules have already ended,
// alone or as a batch's first game); a start that fails keeps the form with 确定 enabled again
// (Java NewEngineGameDialog StartObserver.startFailed).
// Run with `npm test` (Node 22.18 or later runs the TypeScript directly).
import assert from "node:assert/strict";
import { test } from "node:test";
import type { MatchEnd, MatchOutcomeView } from "../src/contract/generated.ts";
import { startProgress } from "../src/match/start.ts";

const outcome = (end: MatchEnd, started: boolean): MatchOutcomeView => ({ end, started }) as unknown as MatchOutcomeView;

test("a playing game closes the dialog", () => {
  assert.equal(startProgress(true, "Playing", null), "started");
  assert.equal(startProgress(true, "Paused", null), "started");
});

test("a start still setting up waits", () => {
  assert.equal(startProgress(false, "Starting", null), "seen");
  assert.equal(startProgress(false, undefined, null), "waiting");
});

test("an engine of the wrong category refuses the start: the form stays", () => {
  assert.equal(startProgress(true, undefined, outcome("CategoryMismatch", false)), "failed");
  assert.equal(startProgress(false, undefined, outcome("Retired", false)), "failed");
  assert.equal(startProgress(true, undefined, null), "failed");
});

test("a game from a position the rules have already ended closes the dialog", () => {
  assert.equal(startProgress(true, undefined, outcome("Draw", true)), "started");
  assert.equal(startProgress(false, undefined, outcome("Five", true)), "started");
});

test("a batch whose first game ends as it starts closes the dialog between games", () => {
  assert.equal(startProgress(true, "BetweenGames", outcome("Draw", true)), "started");
  assert.equal(startProgress(true, "Ending", outcome("Five", true)), "started");
});
