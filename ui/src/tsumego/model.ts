// What the 死活分析 panel and the board show of the session projection (`WorkbenchView.tsumego`):
// pure functions of the core's view, so the panel, the board painter and the tests read one meaning.
import type { NodeAnalysisView, Point, ProofBranch, Stone, TsumegoAnalysis, TsumegoEnterOutcome, TsumegoSessionView, TsumegoStudyView, TsumegoTargetView } from "../contract/generated.ts";
import { frameFailureMessage, type ProductMessage } from "./validation.ts";

/** A proved first point from the current Frame projection, independent of the engine. */
export function proofFirst(session: TsumegoSessionView | null): Point | null {
  const target = session?.mode === "Frame" ? session.target : null;
  return target?.status === "Ready" && !target.picking ? target.proof?.first ?? null : null;
}

/** What the verification concluded for the shown position, as the message that says it (the side to
 *  play and the selected colour are its arguments): the result, or while `proved` is false why it is
 *  undecided and what to do. Null before it ends, and while groups are being chosen. */
export function proofResult(target: TsumegoTargetView): { proved: boolean; key: string } | null {
  const { proof, status, picking, anchors } = target;
  if (!proof || status !== "Ready" || picking || proof.status === "Running") return null;
  const several = anchors.length > 1 ? "Many" : "";
  switch (proof.status) {
    case "Alive":
    case "Dead":
      return { proved: true, key: `tsumegoProof${proof.status}${several}` };
    case "Seki":
      return { proved: true, key: "tsumegoProofSeki" };
    default:
      return { proved: false, key: `tsumegoProof${proof.status}` };
  }
}

/** The branch of 回看证明 on show; 选棋块 puts it aside. */
export function openBranch({ picking, proof }: TsumegoTargetView): ProofBranch | null {
  return picking ? null : proof?.branch ?? null;
}

/** What the verification's button does, and so what it says; null while it has nothing to do. */
export function proofAction(target: TsumegoTargetView): { op: "StartProof" | "StopProof" } | { op: "TryBranch"; path: number[]; point: Point } | null {
  if (target.status !== "Ready" || !target.anchors.length) return null;
  if (target.proof?.status === "Running") return { op: "StopProof" };
  const branch = openBranch(target);
  if (branch) return branch.trial && { op: "TryBranch", path: branch.path, point: branch.trial };
  return proofResult(target)?.proved ? null : { op: "StartProof" };
}

/** The states in which no engine analyses the shown board and none is on its way to. */
const ENGINE_UNUSABLE: Partial<Record<TsumegoAnalysis, true>> = {
  NoEngine: true, Failed: true, Rejected: true, Unsuitable: true, Rules: true, Unrestricted: true,
};

/** Whether the verification stands on 试下's first page: the engine cannot analyse the shown board.
 *  Once it `stands` there it stays until 选棋块 or 回看证明 begun in it is over. */
export function verifiesFirst({ analysis, target }: TsumegoSessionView, stands: boolean): boolean {
  return (!!analysis && !!ENGINE_UNUSABLE[analysis]) || (stands && !!(target?.picking || target?.proof?.branch));
}

/** Keep the frozen PV for each surviving move, not the entire stale analysis. */
export function frozenFrameMoves(frozen: NodeAnalysisView | null, current: NodeAnalysisView | null): NodeAnalysisView | null {
  if (!current?.candidates.length || !frozen?.candidates.length || frozen === current ||
    current.engine !== frozen.engine || current.to_play !== frozen.to_play) return current;
  const previous = frozen.candidates;
  const live = current.candidates;
  if (previous.length === live.length && previous.every((c, i) =>
    c.point?.x === live[i].point?.x && c.point?.y === live[i].point?.y && c.order === live[i].order &&
    !!c.pv.length === !!live[i].pv.length)) return frozen;
  const candidates = live.map((move) => {
    const held = previous.find((c) => c.point?.x === move.point?.x && c.point?.y === move.point?.y);
    return held?.pv.length && move.pv.length ? { ...held, order: move.order } : move;
  });
  return { ...current, candidates };
}

/** The 死活围墙 drawn translucently over a problem without one: the stones it would add (wall,
 *  territory and ko threats), row-major like the position, and which of them are ko threats. */
export interface FrameGhost {
  stones: (Stone | null)[];
  koThreats: Point[];
}

/** The frame preview to draw: only in 试下 without a wall, with 围墙预览 on and a frame that can be
 *  built. */
export function frameGhost(session: TsumegoSessionView | null, shown: boolean): FrameGhost | null {
  const preview = session?.phase === "Analyzing" ? session.preview : null;
  if (!shown || preview?.status !== "Ready") return null;
  return { stones: preview.ghost_stones, koThreats: preview.ko_threat_points };
}

const noRoom = (sides: Stone[]): ProductMessage[] =>
  sides.map((side) => ({ key: side === "Black" ? "tsumegoNoRoomBlack" : "tsumegoNoRoomWhite", args: [] }));

/** What the wall section says of the wall in place, or with 围墙预览 on (`previewing`) of the one it
 *  would add: a side whose ko threats found no room, or why there is no wall. */
export function wallNotes(session: TsumegoSessionView, previewing: boolean): ProductMessage[] {
  if (session.applied) return noRoom(session.applied.no_room);
  const preview = previewing ? session.preview : null;
  switch (preview?.status) {
    case "Ready":
      return noRoom(preview.no_room);
    case "AllEdgesTouched":
      return [frameFailureMessage({ type: "AllEdgesTouched" })];
    case "InvalidWallDistance":
      return [frameFailureMessage({ type: "InvalidWallDistance", min: preview.min, max: preview.max })];
    default:
      return [];
  }
}

/** In 局部研究 why nothing is analysed, else how to mark the first region, or that the second
 *  engine cannot be kept to the marked ones. */
export function studyNotes(session: TsumegoSessionView, study: TsumegoStudyView): ProductMessage[] {
  const stopped = NOT_ANALYSED[session.analysis ?? "Running"];
  const notes: ProductMessage[] = stopped ? [{ key: session.analysis === "Unrestricted" ? "tsumegoStudyUnrestricted" : stopped, args: [] }] : [];
  if (!study.regions.length) notes.push({ key: "tsumegoStudyHint", args: [] });
  else if (study.secondary_unrestricted) notes.push({ key: "tsumegoStudySecondaryUnrestricted", args: [] });
  return notes;
}

/** The states in which the engine does not analyse and 开始 would not change it. */
const NOT_ANALYSED: Partial<Record<TsumegoAnalysis, string>> = {
  Rejected: "tsumegoRejected",
  Unsuitable: "tsumegoUnsuitable",
  Rules: "tsumegoRules",
  Unrestricted: "tsumegoUnrestricted",
  NoMoves: "tsumegoNoMoves",
  Busy: "tsumegoBusy",
};

/** Why 试下 lists no suggested move, in the list's place. */
export function analysisReason(session: TsumegoSessionView): ProductMessage | null {
  const { analysis } = session;
  if (!analysis) return null;
  const stopped = NOT_ANALYSED[analysis];
  if (stopped) return { key: stopped, args: [] };
  if (session.nothing_to_offer) return { key: "tsumegoNoLocal", args: [] };
  switch (analysis) {
    case "NoEngine":
    case "Failed":
      return { key: "tsumegoWithoutEngine", args: [] };
    case "Starting":
      return { key: "tsumegoEngineFirst", args: [] };
    case "Running":
      return { key: "tsumegoWaiting", args: [] };
    default:
      return { key: "tsumegoPressStart", args: [] };
  }
}

export const samePoint = (a: Point, b: Point): boolean => a.x === b.x && a.y === b.y;

/** How many moves of a suggestion the panel writes out, its first included. */
export const CONTINUATION = 7;

const ROWS = 3;

/** A row: what the engine offers there now, null when it no longer does (it cannot be played), and
 *  the offer whose continuation the row writes out. */
export interface CandidateRow<T> {
  offer: T | null;
  line: T;
}

/** The rows of suggested moves. While the list is `held` by the pointer or the keyboard, those
 *  shown keep their places and lines with the engine's new figures, and a new move only takes a free
 *  place below. Otherwise they are the engine's. */
export function candidateRows<T extends { point: Point }>(shown: CandidateRow<T>[], offers: T[], held: boolean): CandidateRow<T>[] {
  if (!held) return offers.map((offer) => ({ offer, line: offer }));
  const rows = shown.map(({ line }) => ({ line, offer: offers.find((o) => samePoint(o.point, line.point)) ?? null }));
  for (const offer of offers) {
    if (rows.length < ROWS && !rows.some((r) => samePoint(r.line.point, offer.point))) rows.push({ offer, line: offer });
  }
  return rows;
}

/** Whether what the last action said no longer holds for `session`: 请先框选 once the study has an
 *  area, 试下已清除 once a move is played on the line it was `cleared` from, 请重新验证 once that began
 *  with the ko threats it names. The answer to an action comes before the view that shows its effect. */
export function noteOutlived(note: ProductMessage, session: TsumegoSessionView, cleared = false): boolean {
  if (note.key === "tsumegoStudyNeedsRegion") return (session.study?.regions.length ?? 0) > 0;
  if (note.key === "tsumegoProofThreatsTaken") {
    const target = session.target;
    return !target || (!!target.proof && target.black_threats === note.args[0] && target.white_threats === note.args[1]);
  }
  return cleared && (note.key === "tsumegoTrialCleared" || note.key === "tsumegoVariationsReset") && !!session.trail?.steps.length;
}

/** The attacker 自动检测 resolved to for the wall in place, for the 自动（黑攻） badge; null with a
 *  chosen attacker or without a wall. */
export function autoAttacker(session: TsumegoSessionView): Stone | null {
  return session.frame.attacker === "Auto" ? session.applied?.attacker ?? null : null;
}

/** What 死活题 (Shift+E, the menu, the toolbar button) says instead of entering 死活分析; null when
 *  the outcome entered a session. */
export function enterRefusal(outcome: TsumegoEnterOutcome): ProductMessage | null {
  switch (outcome.kind) {
    case "BoardTooSmall":
      return frameFailureMessage({ type: "InvalidWallDistance", min: outcome.min, max: outcome.max });
    case "EditingEmpty":
    case "Trial":
    case "LocalStudy":
      return null;
  }
}

/** 局部研究's 手数深度 presets; 999 binds the regions for the whole search. */
export const STUDY_DEPTHS = [1, 4, 8, 999] as const;
export const MIN_STUDY_DEPTH = 1;
export const MAX_STUDY_DEPTH = 999;
/** The komi range the core takes (`lizzie_core::tsumego::MAX_FRAME_KOMI`). */
export const MAX_STUDY_KOMI = 150;

/** A typed 手数深度: a whole number from 1 to 999, else why not. */
export function readStudyDepth(raw: string): { ok: true; value: number } | { ok: false; note: ProductMessage } {
  const text = raw.trim();
  const value = Number(text);
  if (/^\+?\d+$/.test(text) && value >= MIN_STUDY_DEPTH && value <= MAX_STUDY_DEPTH) return { ok: true, value };
  return { ok: false, note: { key: "tsumegoDepthRange", args: [MIN_STUDY_DEPTH, MAX_STUDY_DEPTH] } };
}

/** A typed komi: a multiple of 0.5 within the core's range, else why not. */
export function readStudyKomi(raw: string): { ok: true; value: number } | { ok: false; note: ProductMessage } {
  const text = raw.trim();
  const value = Number(text);
  if (/^[+-]?(\d+(\.\d*)?|\.\d+)$/.test(text) && Math.abs(value) <= MAX_STUDY_KOMI && Number.isInteger(value * 2)) return { ok: true, value };
  return { ok: false, note: { key: "tsumegoKomiRange", args: [-MAX_STUDY_KOMI, MAX_STUDY_KOMI] } };
}

/** The 平衡贴目 badge of the first line, `平衡贴目 26.5（原 7.5）`: shown while a komi other than
 *  the game's is locked; null with the game komi. */
export function studyKomiBadge(study: TsumegoStudyView, originKomi: number): ProductMessage | null {
  return study.komi_locked ? { key: "tsumegoBalancedKomi", args: [String(study.komi), String(originKomi)] } : null;
}

/** Why 平衡贴目 is greyed: no engine ready, or one that gives no score lead; null while it works. */
export function balanceRefusal(study: TsumegoStudyView): string | null {
  switch (study.balance_unavailable) {
    case "NoEngine":
      return "tsumegoBalanceNoEngine";
    case "NotKataGo":
      return "tsumegoBalanceNotKataGo";
    default:
      return null;
  }
}
