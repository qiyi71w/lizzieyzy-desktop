// 引擎对战 presentation state the core does not own: the batch title LizzieFrame keeps between
// games (enginePkTitile) and the match values of the last projection, which the one-shot outcome
// needs after the match view is gone.
import { state } from "../app";
import type { MatchPhase, MatchSessionSettings, MatchSettings, MatchView, WorkbenchView } from "../contract/generated";

export const matchUi = {
  /** LizzieFrame.hasEnginePkTitile / enginePkTitile: null when off; "" or the batch score title. */
  pkTitle: null as string | null,
  /** The match of the latest view that had one. */
  last: null as MatchView | null,
};

/** EngineGameSnapshot.playing(): a game of the batch is on (running or paused). */
export function matchPlaying(v: WorkbenchView | null = state.view): boolean {
  const phase: MatchPhase | undefined = v?.engine_match?.phase;
  return phase === "Playing" || phase === "Paused";
}

/** EngineGameDesktop.batchActive(): a batch exists (any phase until it is idle). */
export function matchActive(v: WorkbenchView | null = state.view): boolean {
  return !!v?.engine_match;
}

/** The side's engine name this game: the first engine plays Black unless the colours changed. */
export function sideName(m: MatchView, black: boolean): string {
  return m.first_is_black === black ? m.first_name : m.second_name;
}

/** The chosen catalog entry as the match settings remember it: by its id, and by its command and
 *  name like EnginePkIdentity.persistSide (the engine view's command is masked). */
export function engineIdentity(index: number): MatchSettings["first"] {
  const e = state.view?.settings.engine.engines[index];
  return { id: e?.id ?? "", commands: e?.command ?? "", name: e?.name ?? "" };
}

/** Match SetValues with one change over the saved values (Java's immediate saves and toolbar edits). */
export function matchValues(change: { settings?: Partial<MatchSettings>; session?: Partial<MatchSessionSettings> }) {
  const m = state.view!.settings.matches;
  return {
    type: "Match" as const,
    op: {
      type: "SetValues" as const,
      settings: { ...m.settings, ...change.settings },
      session: { ...m.session, ...change.session },
    },
  };
}
