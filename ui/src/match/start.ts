import type { MatchOutcomeView, MatchPhase } from "../contract/generated";

/** Where the 引擎对局 dialog's start stands after a view (NewEngineGameDialog StartObserver). */
export type StartProgress = "waiting" | "seen" | "started" | "failed";

/**
 * `seen`: an earlier view of this start had a phase. Started: the dialog closes; failed: it stays
 * with 确定 enabled again (StartObserver.startFailed).
 */
export function startProgress(seen: boolean, phase: MatchPhase | undefined, outcome: MatchOutcomeView | null | undefined): StartProgress {
  // A game whose position the rules have already ended finishes as it starts, without a Playing
  // phase: its outcome says it started, also when a batch goes on to its next game.
  if (phase === "Playing" || phase === "Paused" || outcome?.started) return "started";
  if (phase) return "seen";
  return seen || outcome ? "failed" : "waiting";
}
