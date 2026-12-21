import type { Point, ReadingMove, ReadingStatus, ReadingView, TsumegoSessionView } from "../contract/generated.ts";

export function sameReadingPoint(a: Point, b: Point): boolean {
  return a.x === b.x && a.y === b.y;
}

export function readingAction(status: ReadingStatus): "ReadPosition" | "StopReading" | null {
  switch (status) {
    case "Idle":
    case "Complete":
    case "Stopped":
    case "Failed":
    case "Empty": return "ReadPosition";
    case "Running": return "StopReading";
    default: return null;
  }
}

export function readingPreviewBlocked(session: TsumegoSessionView): boolean {
  return !!(session.target?.picking || session.target?.proof?.branch);
}

export interface ReadingChoice {
  move: ReadingMove;
  /** Letter shared by panel, list and board; null for a formerly listed move. */
  label: string | null;
  selected: boolean;
  target: boolean;
}

export function readingChoices(reading: ReadingView): ReadingChoice[] {
  return choicesFor(reading.candidates, reading.selected, reading.ranking === "Target");
}

export function readingReplyChoices(reading: ReadingView): ReadingChoice[] {
  return choicesFor(reading.replies, reading.reply, false);
}

function choicesFor(candidates: ReadingMove[], selected: ReadingMove | null, targetFirst: boolean): ReadingChoice[] {
  const choices: ReadingChoice[] = candidates.map((move, index) => ({
    move,
    label: String.fromCharCode(65 + index),
    selected: selected !== null && sameReadingPoint(move.point, selected.point),
    target: index === 0 && targetFirst,
  }));
  if (selected && !choices.some((choice) => choice.selected)) {
    choices.push({ move: selected, label: null, selected: true, target: false });
  }
  return choices;
}

export interface ReadingStepLabel {
  point: Point;
  numbers: number[];
}

/** Repeated coordinates in a legal line share one badge, without hiding any numbered step. */
export function readingSteps(pv: Point[]): ReadingStepLabel[] {
  const steps: ReadingStepLabel[] = [];
  pv.forEach((point, index) => {
    const step = steps.find((step) => sameReadingPoint(step.point, point));
    if (step) step.numbers.push(index + 1);
    else steps.push({ point, numbers: [index + 1] });
  });
  return steps;
}

export function readingActionKey(version: string, action: string, point?: Point): string {
  return point ? `${version}:${action}:${point.x},${point.y}` : `${version}:${action}`;
}

export const READING_VISITS = 1_000;
export const DEEP_VISITS = [5_000, 20_000, 50_000, 100_000] as const;

export type ReadingRequest = { op: "ReadPosition" } | { op: "ReadReplies" } | { op: "DeepRead"; visits: number; afterFirst: boolean };

export function readingStart(request: ReadingRequest): boolean {
  return request.op === "ReadReplies" || request.op === "DeepRead" && request.afterFirst;
}

export function readingRequestKey(reading: ReadingView, request: ReadingRequest): string {
  if (readingAction(reading.status) !== "ReadPosition") return "";
  if (request.op === "ReadReplies" && reading.afterFirst && reading.budget === READING_VISITS && reading.status === "Complete") return "";
  const afterFirst = readingStart(request);
  const point = afterFirst ? reading.selected?.point : undefined;
  if (afterFirst && !point) return "";
  const action = request.op === "DeepRead" ? `${request.op}:${request.visits}:${afterFirst}` : request.op;
  return readingActionKey(reading.version, action, point);
}

export function readingSelectionKey(reading: ReadingView, op: "SelectReading" | "SelectReply" | "TryReading", point: Point): string {
  if (op !== "SelectReply") return readingActionKey(reading.version, op, point);
  const first = reading.selected?.point;
  return first ? readingActionKey(reading.version, `${op}:${first.x},${first.y}`, point) : "";
}

/** Drawing state only: visits, source and other text don't repaint the board. */
export function readingBoardSignature(reading: ReadingView | null): string {
  return reading ? JSON.stringify([reading.from, reading.to, reading.candidates.map((move) => move.point), reading.selected?.pv]) : "";
}
