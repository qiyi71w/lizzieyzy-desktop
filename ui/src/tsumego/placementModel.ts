import type { CapturedProblem } from "../contract/generated.ts";

/** Count crossings before the first visible one, including any empty lines in the
 *  picture in its extent. An empty draft is not the edge. */
export function offset(known: number | null, draft: string, max: number): number | null {
  const n = known ?? (/^[0-9]+$/.test(draft) ? Number(draft) : null);
  return n !== null && Number.isInteger(n) && n >= 0 && n <= max ? n : null;
}

export function placedProblem(problem: CapturedProblem, left: string, top: string): CapturedProblem | null {
  const x = offset(problem.x, left, problem.size.width - problem.width);
  const y = offset(problem.y, top, problem.size.height - problem.height);
  return x === null || y === null ? null : { ...problem, x, y };
}
