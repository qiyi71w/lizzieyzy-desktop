// What the 死活分析 bar and the board show of the session projection (`WorkbenchView.tsumego`):
// pure functions of the core's view, so the bar, the board painter and the tests read one meaning.
import type { NodeAnalysisView, Point, Stone, TsumegoEnterOutcome, TsumegoSessionView, TsumegoStudyView } from "../contract/generated.ts";
import { frameFailureMessage, type ProductMessage } from "./validation.ts";

/** A proved first point from the current Frame projection, independent of the engine. */
export function proofFirst(session: TsumegoSessionView | null): Point | null {
  const target = session?.mode === "Frame" ? session.target : null;
  return target?.status === "Ready" && !target.picking ? target.proof?.first ?? null : null;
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

/** The bar's non-blocking notes for the session as it stands: in 改题 how to place the first stone,
 *  which 完成 needs; in 试下 that the engine offers no move, a ko threat side the wall found no room
 *  for, or, with 围墙预览 on (`previewing`), why there is no wall to draw; in 局部研究 with no region
 *  yet, how to mark one, and with one, that the second engine cannot be kept to it. */
export function sessionNotes(session: TsumegoSessionView, previewing: boolean): ProductMessage[] {
  if (session.study) {
    if (!session.study.regions.length) return [{ key: "tsumegoStudyHint", args: [] }];
    return session.study.secondary_unrestricted ? [{ key: "tsumegoStudySecondaryUnrestricted", args: [] }] : [];
  }
  if (session.phase === "Editing") return session.problem_stone_count ? [] : [{ key: "tsumegoEmptyProblem", args: [] }];
  const notes: ProductMessage[] = session.nothing_to_offer ? [{ key: "tsumegoNoLocal", args: [] }] : [];
  if (session.applied) return notes.concat(noRoom(session.applied.no_room));
  const preview = previewing ? session.preview : null;
  switch (preview?.status) {
    case "Ready":
      return notes.concat(noRoom(preview.no_room));
    case "AllEdgesTouched":
      return notes.concat(frameFailureMessage({ type: "AllEdgesTouched" }));
    case "InvalidWallDistance":
      return notes.concat(frameFailureMessage({ type: "InvalidWallDistance", min: preview.min, max: preview.max }));
    default:
      return notes;
  }
}

/** Whether a note the bar keeps from a refused action no longer holds for `session`: 请先框选 once
 *  the study has an area. */
export function noteOutlived(note: ProductMessage, session: TsumegoSessionView): boolean {
  return note.key === "tsumegoStudyNeedsRegion" && (session.study?.regions.length ?? 0) > 0;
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
