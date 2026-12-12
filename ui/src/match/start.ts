import type { CommandResult, MatchOutcomeView, MatchPhase } from "../contract/generated";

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

/** What the dialog sees of the match in a view. */
export interface StartSight {
  phase: MatchPhase | undefined;
  outcome: MatchOutcomeView | null | undefined;
}

/**
 * The 引擎对局 dialog's side of one 确定 (pendingEngineGameStart, StartObserver): it watches the
 * start from the moment it is sent, since the core may publish the start's views (its outcome
 * among them, delivered once) before the reply comes, and settles once.
 */
export class StartWatch {
  /** Sent and not settled yet: closing the dialog stops the start. */
  pending = false;
  private seen = false;

  private readonly settled: { started(): void; failed(): void };

  constructor(settled: { started(): void; failed(): void }) {
    this.settled = settled;
  }

  /** Sends the start; `now` is the latest view once the reply is in. A refusal, or declining to
   *  drop a 死活分析 session's unsaved 原题面, started nothing. */
  async submit(send: () => Promise<CommandResult | null>, now: () => StartSight): Promise<void> {
    this.pending = true;
    this.seen = false;
    const r = await send();
    if (!this.pending) return;
    if (r && r.type !== "Refused" && r.type !== "TsumegoNeedsDiscardConfirmation") this.view(now());
    else {
      this.pending = false;
      this.settled.failed();
    }
  }

  /** A view published while the start is pending. */
  view(sight: StartSight): void {
    if (!this.pending) return;
    const progress = startProgress(this.seen, sight.phase, sight.outcome);
    if (progress === "started") {
      this.pending = false;
      this.settled.started();
    } else if (progress === "seen") this.seen = true;
    else if (progress === "failed") {
      this.pending = false;
      this.settled.failed();
    }
  }
}
