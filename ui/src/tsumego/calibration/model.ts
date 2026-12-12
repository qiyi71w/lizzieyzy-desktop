// The calibration of a board picture, shared by every source of a problem picture (打开图片, 粘贴图片
// 识图 and the screen capture): where the board's grid lies on the picture. It starts from the grid
// the core found in the picture, or from the improved three-point marking (the corner point, the
// next point along the diagonal, the far corner), and ends in 调整 (adjust), where the four corners
// of the grid are dragged until its lines lie on the board's. A right click goes back one step.
// Pure geometry in picture pixels (and, for where the picture and the bar lie on the screen, CSS
// pixels): no DOM, no Tauri, so the tests run it as it is.
import type { CalibrationGrid, DetectedGrid } from "../../contract/generated.ts";

export type Pixel = [number, number];

/** The steps: three points to mark, then adjusting the grid. */
export type CalibrationStep = "corner" | "diagonal" | "extent" | "adjust";

/** The most lines a grid may have each way (the largest board). */
export const MAX_LINES = 52;

export interface CalibrationState {
  step: CalibrationStep;
  /** The board corner the problem goes in: 1 upper left, 2 upper right, 3 lower left, 4 lower right. */
  direction: number;
  /** The first point (step 1), and the spacing and quadrant step 2 gave. */
  origin: Pixel | null;
  spacing: Pixel | null;
  /** The grid being adjusted (null before step 3 is done). */
  grid: CalibrationGrid | null;
  /** Whether the grid came from the picture itself rather than the three points. */
  detected: boolean;
}

/** The start: adjusting the grid found in the picture, or marking the first point. */
export function startCalibration(found: DetectedGrid | null): CalibrationState {
  return found
    ? { step: "adjust", direction: found.direction, origin: null, spacing: null, grid: found.grid, detected: true }
    : markFirst();
}

function markFirst(): CalibrationState {
  return { step: "corner", direction: 1, origin: null, spacing: null, grid: null, detected: false };
}

/** Marking from the first point again (重新标定). */
export const restartCalibration = markFirst;

/** Step 2's quadrant from the corner point: where the board lies from it. */
function quadrant(origin: Pixel, at: Pixel): number {
  const right = at[0] > origin[0];
  const down = at[1] > origin[1];
  return right ? (down ? 1 : 3) : down ? 2 : 4;
}

/** Step 3's grid from the corner point to `at`, its spacing fitted to whole squares of about
 *  step 2's spacing; null while it is less than half a square either way or more lines than a
 *  board has. */
export function extentGrid(origin: Pixel, spacing: Pixel, at: Pixel): CalibrationGrid | null {
  const fit = (span: number, gap: number) => {
    const squares = Math.round(span / gap);
    return squares >= 1 && squares + 1 <= MAX_LINES ? { squares, cell: span / squares } : null;
  };
  const across = fit(Math.abs(at[0] - origin[0]), spacing[0]);
  const down = fit(Math.abs(at[1] - origin[1]), spacing[1]);
  if (!across || !down) return null;
  return {
    left: Math.min(origin[0], at[0]),
    top: Math.min(origin[1], at[1]),
    cell_width: across.cell,
    cell_height: down.cell,
    columns: across.squares + 1,
    rows: down.squares + 1,
  };
}

/** A left click at `at` while marking: the next step, or the same state when the click marks
 *  nothing (the diagonal point on the corner's own line, an extent under half a square). */
export function clickCalibration(s: CalibrationState, at: Pixel): CalibrationState {
  switch (s.step) {
    case "corner":
      return { ...s, step: "diagonal", origin: at };
    case "diagonal": {
      const origin = s.origin!;
      const spacing: Pixel = [Math.abs(at[0] - origin[0]), Math.abs(at[1] - origin[1])];
      if (spacing[0] < 2 || spacing[1] < 2) return s;
      return { ...s, step: "extent", spacing, direction: quadrant(origin, at) };
    }
    case "extent": {
      const grid = extentGrid(s.origin!, s.spacing!, at);
      return grid ? { ...s, step: "adjust", grid, detected: false } : s;
    }
    case "adjust":
      return s;
  }
}

/** A right click: one step back. Adjusting a found grid goes back to marking it by hand. */
export function backCalibration(s: CalibrationState): CalibrationState {
  switch (s.step) {
    case "corner":
      return s;
    case "diagonal":
      return markFirst();
    case "extent":
      return { ...s, step: "diagonal", spacing: null, direction: 1 };
    case "adjust":
      return s.detected || !s.origin || !s.spacing ? markFirst() : { ...s, step: "extent", grid: null };
  }
}

/** The grid's corners: upper left, upper right, lower left, lower right. */
export function gridCorners(g: CalibrationGrid): [Pixel, Pixel, Pixel, Pixel] {
  const right = g.left + g.cell_width * (g.columns - 1);
  const bottom = g.top + g.cell_height * (g.rows - 1);
  return [
    [g.left, g.top],
    [right, g.top],
    [g.left, bottom],
    [right, bottom],
  ];
}

/** Whether two grids lie on the same lines (a reading made at one holds for the other). */
export function sameGrid(a: CalibrationGrid | null, b: CalibrationGrid | null): boolean {
  return a === b || (a !== null && b !== null && a.left === b.left && a.top === b.top && a.cell_width === b.cell_width
    && a.cell_height === b.cell_height && a.columns === b.columns && a.rows === b.rows);
}

/** The corner of `g` within `reach` picture pixels of `at`, the nearest, or null. */
export function cornerAt(g: CalibrationGrid, at: Pixel, reach: number): number | null {
  let best: number | null = null;
  let distance = reach;
  gridCorners(g).forEach(([x, y], k) => {
    const d = Math.hypot(x - at[0], y - at[1]);
    if (d <= distance) {
      distance = d;
      best = k;
    }
  });
  return best;
}

/** `from` (the grid as the drag began) with corner `corner` dragged to `at`, the opposite corner
 *  staying: a drag of about a square adds or drops a line, a shorter one stretches the spacing to
 *  line the grid up. The number of lines each way stays between 2 and the largest board. */
export function dragCorner(from: CalibrationGrid, corner: number, at: Pixel): CalibrationGrid {
  const [fixedX, fixedY] = gridCorners(from)[3 - corner];
  const fit = (span: number, cell: number) => {
    const squares = Math.min(MAX_LINES - 1, Math.max(1, Math.round(span / cell)));
    return { squares, cell: Math.max(span, 1) / squares };
  };
  const across = fit(Math.abs(at[0] - fixedX), from.cell_width);
  const down = fit(Math.abs(at[1] - fixedY), from.cell_height);
  return {
    left: Math.min(fixedX, at[0]),
    top: Math.min(fixedY, at[1]),
    cell_width: across.cell,
    cell_height: down.cell,
    columns: across.squares + 1,
    rows: down.squares + 1,
  };
}

/** The product message key of the step's on-picture guide. */
export function stepGuide(s: CalibrationState): string {
  switch (s.step) {
    case "corner":
      return "calibStepCorner";
    case "diagonal":
      return "calibStepDiagonal";
    case "extent":
      return "calibStepExtent";
    case "adjust":
      return s.detected ? "calibAdjustFound" : "calibAdjust";
  }
}

/** Black and white stones in a row-major reading (1 black, 2 white). */
export function stoneCounts(stones: readonly number[]): { black: number; white: number } {
  let black = 0;
  let white = 0;
  for (const s of stones) {
    if (s === 1) black++;
    else if (s === 2) white++;
  }
  return { black, white };
}

/** A rectangle in CSS pixels. */
export interface Box {
  x: number;
  y: number;
  w: number;
  h: number;
}

/** Picture pixel to CSS pixel of the stage: `stage = offset + picture * scale`. */
export interface Fit {
  scale: number;
  x: number;
  y: number;
}

/** A screen capture's picture on its overlay: the display's own picture fills the overlay, so a
 *  picture pixel is a physical pixel of the display and a CSS pixel is the display's scale of
 *  them (at 150 %, 2880 picture pixels across a 1920-pixel-wide overlay). Kept whole and centred
 *  should the two disagree. */
export function screenFit(stage: { width: number; height: number }, picture: { width: number; height: number }): Fit {
  const scale = Math.min(stage.width / picture.width, stage.height / picture.height);
  return { scale, x: (stage.width - picture.width * scale) / 2, y: (stage.height - picture.height * scale) / 2 };
}

export type Edge = "top" | "bottom";

/** The edge of a screen picture the floating bar sits at: it keeps `edge` until the pointer or
 *  the grid comes under it there (`zones`: where it sits at each edge, with room round it), then
 *  moves to the other edge if that one is clear. */
export function dockEdge(edge: Edge, zones: Record<Edge, Box>, pointer: Pixel | null, grid: Box | null): Edge {
  const inside = (p: Pixel, z: Box) => p[0] >= z.x && p[0] <= z.x + z.w && p[1] >= z.y && p[1] <= z.y + z.h;
  const overlaps = (a: Box, b: Box) => a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
  const busy = (z: Box) => (pointer !== null && inside(pointer, z)) || (grid !== null && overlaps(grid, z));
  if (!busy(zones[edge])) return edge;
  const other: Edge = edge === "top" ? "bottom" : "top";
  return busy(zones[other]) ? edge : other;
}
