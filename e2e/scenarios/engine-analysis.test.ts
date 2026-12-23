// The configured KataGo starts with the application and analyses; Space (the 暂停分析 / 分析 key)
// switches the analysis off and on again, and the page follows: candidates on the board, the
// candidate list, the win-rate bar and the status lines' search speed under the engine's long name
// while it analyses. Structure only: no point, win rate or score is asserted.

import { scenario } from "../harness/scenario.ts";
import { ENGINE_ID, type Observation } from "../harness/session.ts";

const visits = (o: Observation) => o.view.analysis?.visits ?? 0;
const analyseLabel = (o: Observation) => o.ui.targets.find((t) => t.key === "analyse")?.text;

scenario("engine starts and analysis switches off and on", { engine: true }, async (s) => {
  // Start-up loads the default entry, selected by its id.
  const on = await s.waitFor(
    `engine entry ${ENGINE_ID} ready and analysing, its candidates shown, the analyse control shown`,
    (o) => {
      const fg = o.view.engine.foreground;
      return (
        fg?.ready &&
        o.view.settings.engine.engines[fg.index]?.id === ENGINE_ID &&
        o.view.engine.analysing &&
        o.ui.candidateCount > 0 &&
        analyseLabel(o) !== undefined &&
        o
      );
    },
    60_000,
  );
  const labelOn = analyseLabel(on);
  // The engine's name has its line whatever its length, the speed and the state the next one.
  const drawn = await s.waitFor("the search speed drawn although the engine's name is cut", (o) => {
    const status = o.ui.statusDrawn;
    return !!status?.speed && !!status.state && status.title.endsWith("...") && status.rows.length > 0 && status;
  });

  await s.input.key("space");
  // The analyse control stays on the page and shows its other state.
  const off = await s.waitFor("analysis switched off in the core and on the analyse control", (o) => {
    const e = o.view.engine;
    const label = analyseLabel(o);
    const status = o.ui.statusDrawn;
    const steady = !!status?.state && status.speed === null && status.rows.length === drawn.rows.length;
    return e.paused && !e.analysing && e.status === "Paused" && label !== undefined && label !== labelOn && steady && o;
  });
  // Off: the analysis stops growing. A result already on its way may still land, so it has to
  // stay put for a while.
  let still = { visits: visits(off), since: Date.now() };
  await s.waitFor("the analysis stays put while switched off", (o) => {
    if (visits(o) !== still.visits) still = { visits: visits(o), since: Date.now() };
    return o.view.engine.paused && Date.now() - still.since >= 1500;
  });

  await s.input.key("space");
  await s.waitFor("analysis switched on again: candidates on the board, the candidate list and the win-rate bar", (o) => {
    const e = o.view.engine;
    const pageVisits = o.ui.candidates.reduce((sum, c) => sum + c.visits, 0);
    return (
      !e.paused &&
      e.analysing &&
      e.status === "Analyzing" &&
      analyseLabel(o) === labelOn &&
      visits(o) > still.visits &&
      (o.view.analysis?.candidates.length ?? 0) > 0 &&
      // The page drew an analysis that arrived after switching on.
      pageVisits > still.visits &&
      o.ui.candidateCount > 0 &&
      o.ui.tableRowCount > 0 &&
      o.ui.display.information.stat?.bar != null
    );
  });
  await s.waitFor("the search speed drawn again", (o) => !!o.ui.statusDrawn?.speed);
});
