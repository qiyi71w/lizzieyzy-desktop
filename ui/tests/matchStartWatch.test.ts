// The 引擎对局 dialog's 确定 (ui/src/match/start.ts StartWatch, as dialogs.ts drives it): from the
// moment the start is sent it watches this start once (Java StartObserver), whichever comes first,
// the start's reply or the views the core publishes while handling it. A game that started, also
// one the rules had already ended (alone or as a batch's first game), closes the form once and
// without a Stop; a start that failed keeps the form with 确定 enabled again; a refused start is
// not watched.
// Run with `npm test` (Node 22.18 or later runs the TypeScript directly).
import assert from "node:assert/strict";
import { test } from "node:test";
import type { CommandResult, MatchEnd, MatchOutcomeView } from "../src/contract/generated.ts";
import { StartWatch, type StartSight } from "../src/match/start.ts";

const outcome = (end: MatchEnd, started: boolean): MatchOutcomeView => ({ end, started }) as unknown as MatchOutcomeView;
const NOTHING: StartSight = { phase: undefined, outcome: null };
const DONE: CommandResult = { type: "Done" };

/** One 确定: `views` are published, in order, before (`viewsFirst`) or after the reply. */
async function submit(views: StartSight[], viewsFirst: boolean, reply: CommandResult | null = DONE) {
  const seen = { started: 0, failed: 0 };
  const watch = new StartWatch({ started: () => seen.started++, failed: () => seen.failed++ });
  // The latest view: an outcome is delivered with one view only, the next ones have none.
  let latest: StartSight = NOTHING;
  const publish = (v: StartSight) => {
    latest = v;
    watch.view(v);
    latest = { phase: v.phase, outcome: null };
  };
  await watch.submit(
    async () => {
      if (viewsFirst) views.forEach(publish);
      return reply;
    },
    () => latest,
  );
  if (!viewsFirst) views.forEach(publish);
  return { ...seen, pending: watch.pending };
}

for (const viewsFirst of [true, false]) {
  const order = viewsFirst ? "views before the reply" : "the reply before the views";

  test(`a game from a position the rules have already ended closes the form once (${order})`, async () => {
    for (const end of ["Draw", "Five"] as const) {
      const r = await submit([{ phase: "Starting", outcome: null }, { phase: undefined, outcome: outcome(end, true) }], viewsFirst);
      assert.deepEqual(r, { started: 1, failed: 0, pending: false }, end);
    }
  });

  test(`a batch whose first game ends as it starts closes the form between games (${order})`, async () => {
    const r = await submit([{ phase: "Starting", outcome: null }, { phase: "BetweenGames", outcome: outcome("Draw", true) }], viewsFirst);
    assert.deepEqual(r, { started: 1, failed: 0, pending: false });
  });

  test(`an engine of the wrong category refuses the start: the form stays with 确定 enabled (${order})`, async () => {
    const r = await submit([{ phase: "Starting", outcome: null }, { phase: undefined, outcome: outcome("CategoryMismatch", false) }], viewsFirst);
    assert.deepEqual(r, { started: 0, failed: 1, pending: false });
  });

  test(`a game that starts playing closes the form once (${order})`, async () => {
    const r = await submit([{ phase: "Starting", outcome: null }, { phase: "Playing", outcome: null }, { phase: "Playing", outcome: null }], viewsFirst);
    assert.deepEqual(r, { started: 1, failed: 0, pending: false });
  });
}

test("a start still setting up when the reply comes stays pending", async () => {
  assert.deepEqual(await submit([{ phase: "Starting", outcome: null }], true), { started: 0, failed: 0, pending: true });
});

test("a refused start is not watched: 确定 is enabled again", async () => {
  for (const reply of [{ type: "Refused", message_key: "product.chosenEngineGone" } as CommandResult, null]) {
    const r = await submit([{ phase: undefined, outcome: outcome("Draw", true) }], false, reply);
    assert.deepEqual(r, { started: 0, failed: 1, pending: false });
  }
});
