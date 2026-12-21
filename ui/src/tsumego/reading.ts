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
  const selected = reading.selected;
  const choices: ReadingChoice[] = reading.candidates.map((move, index) => ({
    move,
    label: String.fromCharCode(65 + index),
    selected: selected !== null && sameReadingPoint(move.point, selected.point),
    target: index === 0 && reading.ranking === "Target",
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

/** Drawing state only: visits, source and other text don't repaint the board. */
export function readingBoardSignature(reading: ReadingView | null): string {
  return reading ? JSON.stringify([reading.from, reading.to, reading.candidates.map((move) => move.point), reading.selected?.pv]) : "";
}
