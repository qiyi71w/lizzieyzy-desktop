// 选点列表 tables: the main window's SuggestionTableScrollPane (LizzieFrame.java:861-1041,
// 14665-15109) and the rows the 独立选点列表 shows (AnalysisFrame.java), with the interaction
// state both share: LizzieFrame.suggestionclick (the highlighted point), the shown variation
// (mouseOverCoordinate, through the board's hover) and each table's clickOrder / selectedorder.
// Values come from the core projections; nothing is converted by side here.
import { invoke } from "@tauri-apps/api/core";
import { navigate, run, state } from "../app";
import type { CandidateView, HistoryPoint, Navigation, Point, ShownValues, WorkbenchView } from "../contract/generated";
import { product, t } from "../i18n";
import { frameCoordinate, playouts, themeFonts } from "../workbench/paint";
import { appearance, frameMetrics } from "../appearance/state";
import { customFont } from "../appearance/model";
import { actualParts, bindColumnResize, cellBackground, layoutColumns, MIN_COLUMN, rankWidths, tableFaces, type FrameBar, type FrameCell, type FramePayload } from "./suggestionsFrame";
import { autoReplayed, setAutoReplayed } from "../display/autoplay";
import { replayLength, stopReplayOf } from "../display/replay";
import { changeFromBest, lossLevel, withChange } from "../workbench/wording";
import { drawRateName } from "./drawRate";
import { proofFirst } from "../tsumego/model";
import { readingActionKey, readingChoices, readingPreviewBlocked, type ReadingChoice } from "../tsumego/reading";
import { readingChoiceText } from "../tsumego/readingText";
import { guardReadingPress } from "../tsumego/wire";

/** One row of a table model (`data2`), as Java's MoveData. */
interface AnalysisRow {
  point: Point | null;
  /** Candidate rank; -100 for an actual move outside the candidates. */
  order: number;
  /** The actual move (isNextMove). */
  actual: boolean;
  visits: number;
  /** allocationVisits: edgeVisits when reported, else playouts. */
  allocation: number;
  /** Side to move, as reported; the actual row's differences use these. */
  winrate: number;
  score: number | null;
  /** 和棋率 (a Gomoku or Caro engine's), the same for both sides; shown in the score's column. */
  draw: number | null;
  /** The main table's values (总是显示黑胜率, 目差显示). */
  shown: ShownValues;
  /** The 独立选点列表's values (side to move, 盘面). */
  sideToMove: ShownValues;
  /** Unknown (`null`) shows "--", like Java's placeholder for the actual row's missing values. */
  lcb: number | null;
  prior: number | null;
  stdev: number | null;
  bestWinrate: number;
  bestScore: number | null;
}

type ProofRow = { proof: true; point: Point; actual: false };
type ReadingRow = { reading: ReadingChoice; version: string; locked: boolean; point: Point; actual: false };
type TableRow = AnalysisRow | ProofRow | ReadingRow;

function analysisRow(row: TableRow): row is AnalysisRow {
  return !("proof" in row || "reading" in row);
}

function readingRowText(row: ReadingRow, v: WorkbenchView): string {
  const point = frameCoordinate(row.point, v.settings.display.coordinateStyle, v.document.size.width, v.document.size.height);
  return product("readingListChoice", readingChoiceText(row.reading, point));
}

/** The 独立选点列表 windows: the primary engine's (AnalysisFrame index 1) and, in 双引擎模式, the
 *  secondary engine's (index 2). */
export type FrameId = "frame" | "sub";
type Table = "main" | FrameId;

/** A variation a board shows, with its displayed length (hasSelectedVariation). */
export interface ShownVariation {
  key: string;
  steps: number;
  length: number;
}

/** What the main window provides: the boards' variation (mouseOverCoordinate) and repainting. */
export interface TablesHost {
  /** Shows the boards' variation at `point` (mouseOverCoordinate): a candidate's, or the actual
   *  move's with the next position's variation; null shows none. */
  showVariation(point: Point | null, proof?: boolean): void;
  /** The variations the boards show: the main (left) board's and, in 双引擎模式, the right
   *  board's (boardRenderer2). */
  variations(): { left: ShownVariation | null; right: ShownVariation | null };
  repaint(): void;
}

let host: TablesHost | null = null;
/** LizzieFrame.suggestionclick. */
let suggestionClick: Point | null = null;
let suggestionIsProof = false;
/** clickOrder / selectedorder of each table (row indices, as Java keeps them). */
const selection: Record<Table, { click: number; selected: number }> = {
  main: { click: -1, selected: -1 },
  frame: { click: -1, selected: -1 },
  sub: { click: -1, selected: -1 },
};
/** Each window's sortnum (the header last released, -1 for the engine's order) and the rows and
 *  cells it last showed. */
const frames: Record<FrameId, { sort: number; rows: TableRow[]; cells: string[][] }> = {
  frame: { sort: -1, rows: [], cells: [] },
  sub: { sort: -1, rows: [], cells: [] },
};
/** The variation lengths the wheel set over a table (doBranch), each for its variation only. */
const branches = new Map<string, number>();
/** Bumped by every interaction, so the tables repaint. */
let revision = 0;
let mainRows: TableRow[] = [];
let mainCells: string[][] = [];

const samePoint = (a: Point | null, b: Point | null) => !!a && !!b && a.x === b.x && a.y === b.y;

function touched() {
  revision++;
  host?.repaint();
}

export function bindTables(h: TablesHost): void {
  host = h;
  void invoke<number[] | null>("main_list_columns").then((saved) => {
    if (saved?.length === 5) {
      mainPreferred = saved.map((w) => Math.max(MIN_COLUMN, w));
      mainStructure = "";
      touched();
    }
  });
}

/** Changes whenever a table's interaction state does. */
export function tablesRevision(): number {
  return revision;
}

/** The wheel-set displayed length of variation `key`, if any. */
export function tableBranchLength(key: string): number | null {
  return branches.get(key) ?? null;
}

/** A new position (Board.java:3656-3692): no clicked row, point or variation length remains. */
export function resetTables(): void {
  if (suggestionClick === null && branches.size === 0 && Object.values(selection).every((s) => s.click === -1 && s.selected === -1)) return;
  suggestionClick = null;
  branches.clear();
  for (const s of Object.values(selection)) {
    s.click = -1;
    s.selected = -1;
  }
  revision++;
}

/** clearSuggestionTablePreview (LizzieFrame.java:10207-10216). */
function clearMainPreview() {
  selection.main.click = -1;
  selection.main.selected = -1;
  suggestionClick = null;
  host?.showVariation(null);
}

/** The board's popup press with a clicked main-table row only clears it (openRightClickMenu,
 *  LizzieFrame.java:3079-3083). Returns whether it did. */
export function clearTableSelection(): boolean {
  if (selection.main.click === -1) return false;
  clearMainPreview();
  touched();
  return true;
}

/** The pointer over the board with a clicked main-table row (onMouseMoved, LizzieFrame.java:
 *  10074-10079): off the grid the row keeps its preview (false: leave the hover as it is); on the
 *  grid the preview ends. */
export function boardPointerMoved(inBoard: boolean): boolean {
  if (selection.main.click === -1) return true;
  if (!inBoard) return false;
  clearMainPreview();
  touched();
  return true;
}

/** A new AnalysisFrame starts unsorted and unselected; closing one (toggleBestMoves, also when
 *  a box rebuilds it) clears the highlighted point. */
export function resetFrame(id: FrameId, closing: boolean): void {
  frames[id].sort = -1;
  selection[id].click = -1;
  selection[id].selected = -1;
  if (closing) suggestionClick = null;
  touched();
}

// ------------------------------------------------------------------ rows

/** The first child when it is a placed move (hasRealMoveCoordinates), with its analysis from
 *  `history` (the secondary engine's for the 副引擎 list). */
function nextMove(v: WorkbenchView, history: HistoryPoint[]): { point: Point; analysis: HistoryPoint | null } | null {
  const id = state.nodes.get(v.position.node)?.children[0];
  const child = id === undefined ? undefined : state.nodes.get(id);
  const point = v.position.next_moves[0];
  if (!child || child.pass || (child.kind !== "Black" && child.kind !== "White") || !point) return null;
  return { point, analysis: history.find((p) => p.node === id) ?? null };
}

function candidateRow(c: CandidateView): AnalysisRow {
  return {
    point: c.point,
    order: c.order,
    actual: false,
    visits: c.visits,
    allocation: c.allocation_visits,
    winrate: c.winrate,
    score: c.score_lead,
    draw: c.draw_rate,
    shown: c.shown,
    sideToMove: c.side_to_move,
    lcb: c.lcb,
    prior: c.prior,
    stdev: c.score_stdev,
    bestWinrate: 0,
    bestScore: 0,
  };
}

/** The table model's rows: the candidates in the engine's order, the actual move inserted first
 *  (LizzieFrame.java:14743-14814, AnalysisFrame.java:783-930). The frame keeps lcb, policy and
 *  stdev and counts an outside move with no visits; the main table does not show them. The
 *  secondary window takes its candidates and the next position's result from the secondary
 *  engine (bestMoves2, winrate2). */
function buildRows(v: WorkbenchView, table: Table): TableRow[] {
  const frame = table !== "main";
  // The secondary window lists the secondary engine's candidates (bestMoves2).
  const analysis = table === "sub" ? v.secondary?.analysis ?? null : v.analysis;
  const rows = (analysis?.candidates ?? []).map(candidateRow);
  if (v.tsumego?.mode === "Frame") {
    // A played continuation is not a problem recommendation.
    const proof = table === "sub" ? null : proofFirst(v.tsumego);
    const reading = table === "sub" ? null : v.tsumego.reading;
    const locked = reading !== null && readingPreviewBlocked(v.tsumego);
    const special: TableRow[] = proof ? [{ proof: true, point: proof, actual: false }] : [];
    if (reading) {
      for (const choice of readingChoices(reading)) {
        special.push({ reading: choice, version: reading.version, locked, point: choice.move.point, actual: false });
      }
    }
    return special.length ? special.concat(rows) : rows;
  }
  const next = frame && !v.settings.display.frameShowNext ? null : nextMove(v, table === "sub" ? v.secondary?.history ?? [] : v.history);
  if (!next || !rows.length) return rows;
  const best = rows[0];
  const actual = { actual: true, bestWinrate: best.winrate, bestScore: best.score };
  const fromNext = (h: HistoryPoint, order: number, visits: number, prior: number | null): AnalysisRow => ({
    point: next.point,
    order,
    visits,
    // A new MoveData has no edgeVisits: its playouts are its allocation.
    allocation: visits,
    winrate: h.as_candidate.winrate,
    score: h.as_candidate.score_lead,
    draw: h.draw_rate,
    shown: h.as_candidate.shown,
    sideToMove: h.as_candidate.side_to_move,
    // Java's -10000 (lcb, the outside move's policy): no value.
    lcb: null,
    prior,
    stdev: frame ? h.score_stdev : null,
    ...actual,
  });
  const move = rows.find((r) => samePoint(r.point, next.point));
  if (move) {
    if (move.order === 0) Object.assign(move, actual);
    else if (next.analysis && next.analysis.visits > move.visits)
      rows.unshift(fromNext(next.analysis, move.order, next.analysis.visits, frame ? move.prior : null));
    else
      rows.unshift({ ...move, ...actual, allocation: move.visits, lcb: frame ? move.lcb : null, stdev: frame ? move.stdev : null });
  } else if (next.analysis) {
    rows.unshift(fromNext(next.analysis, -100, frame ? 0 : next.analysis.visits, null));
  }
  return rows;
}

/** MoveData.getAllocationVisits over the model, inserted rows included. */
const totalAllocation = (rows: TableRow[]) => rows.reduce((s, r) => s + (analysisRow(r) ? r.allocation : 0), 0);

function orderLabel(r: AnalysisRow, frame: boolean): string {
  if (r.order === -100) return t("AnalysisFrame.actual");
  if (r.actual) return `${r.order + 1}(${t("AnalysisFrame.actual")})`;
  return !frame && !r.point ? "Pass" : String(r.order + 1);
}

/** The actual row's changes against the best candidate as its cells write them, which colour the
 *  row (0 for every other row, for the best candidate itself and without a value). The 目数
 *  change counts only while that column shows a value. */
function rowChanges(r: TableRow, scoreShown: boolean): { winrate: number; score: number } {
  if (!r.actual || r.order === 0) return { winrate: 0, score: 0 };
  return { winrate: changeFromBest(r.winrate, r.bestWinrate), score: scoreShown ? changeFromBest(r.score, r.bestScore) : 0 };
}

/** Each table's actual row's loss level as last coloured (5 the best), null without one. */
const actualLevel: Record<Table, number | null> = { main: null, frame: null, sub: null };

/** Cell colours of one row: the highlighted point's rows (another colour where the clicked row
 *  moved away from it), the loss level on the actual row, stronger while it is the highlighted
 *  point; the 占比 cell draws its bar only. Both the main list and the 独立选点列表 take them from
 *  the design and stage tokens, so they follow the colour mode. */
function colourCells(v: WorkbenchView, table: Table, rows: TableRow[], cells: string[][], shareColumn: number, changes: { winrate: number; score: number }[]): FrameCell[][] {
  const d = v.settings.display;
  actualLevel[table] = null;
  return rows.map((r, k) => {
    if ("reading" in r) {
      const selected = r.reading.selected && !r.locked;
      return [{ text: cells[k][0], fg: selected ? "var(--ds-accent-text)" : "", bg: selected ? "var(--ds-accent-soft)" : "", bar: null }];
    }
    const isSelect = samePoint(r.point, suggestionClick) && ("proof" in r) === suggestionIsProof;
    const isChanged = isSelect && selection[table].selected >= 0 && selection[table].selected !== k;
    let fg = "proof" in r ? "var(--ds-accent-text)" : "", bg = "";
    if (isSelect) {
      fg = "var(--ds-accent-text)";
      bg = "var(--ds-accent-soft)";
    }
    if (isChanged) fg = "var(--ds-danger-text)";
    if (r.actual) {
      const level = (actualLevel[table] = lossLevel(changes[k].winrate, changes[k].score, d.winLossThresholds, d.scoreLossThresholds));
      bg = `var(--ws-rank-${level + 1}${isSelect ? "-strong" : ""})`;
    }
    return cells[k].map((text, column) =>
      column === shareColumn ? { text, fg: "", bg: "", bar: Number.parseFloat(text) } : { text, fg, bg, bar: null });
  });
}

// ------------------------------------------------------------------ interaction

/** handleTableClick (LizzieFrame.java:14665-14692, AnalysisFrame.java:719-745): a row shows its
 *  variation and highlights its point; clicking the clicked point again clears both. */
function leftClick(table: Table, row: number) {
  const r = (table === "main" ? mainRows : frames[table].rows)[row];
  if (!r || "reading" in r) return;
  // boardRenderer.startNormalBoard: the whole variation again.
  branches.clear();
  if (!r.point) return touched();
  const s = selection[table];
  const proof = "proof" in r;
  if (s.click !== -1 && s.selected >= 0 && samePoint(r.point, suggestionClick) && proof === suggestionIsProof) {
    if (table === "main") clearMainPreview();
    else {
      suggestionClick = null;
      host?.showVariation(null);
      s.selected = -1;
      s.click = -1;
    }
  } else {
    s.click = row;
    s.selected = row;
    suggestionClick = r.point;
    suggestionIsProof = proof;
    host?.showVariation(r.point, proof);
  }
  touched();
}

/** handleTableRightClick (LizzieFrame.java:14694-14707, AnalysisFrame.java:747-762): only the
 *  point is highlighted, no variation; again on the same row clears it. Java draws nothing on the
 *  board for it (LizzieFrame.isMouseOversub has no caller). */
function rightClick(table: Table, row: number) {
  const r = (table === "main" ? mainRows : frames[table].rows)[row];
  if (!r?.point || "reading" in r) return;
  const s = selection[table];
  if (s.selected !== row) {
    suggestionClick = r.point;
    suggestionIsProof = "proof" in r;
    host?.showVariation(null);
    s.selected = row;
  } else {
    suggestionClick = null;
    s.selected = -1;
  }
  touched();
}

/** The variations the boards show (BoardRenderer.hasSelectedVariation): a clicked row's or the
 *  hovered candidate's, on the main (left) board and 双引擎模式's right board. */
function shownVariations(): { left: ShownVariation | null; right: ShownVariation | null } {
  const shown = host?.variations();
  return { left: shown?.left ?? null, right: shown?.right ?? null };
}

/** A shown variation's displayedBranchLength: the `R` replay's current length, else the length
 *  the wheel or the browsing keys set, else the auto-replayed one; null is the whole variation
 *  (SHOW_NORMAL_BOARD). Same order as the board shows it. */
function displayedLength(shown: ShownVariation): number | null {
  return replayLength(shown.key) ?? tableBranchLength(shown.key) ?? autoReplayed(shown.key) ?? null;
}

/** Sets a shown variation's displayed length (setDisplayedBranchLength): a running `R` replay of
 *  it stops; an auto-replayed one grows on from it. */
function setDisplayedLength(shown: ShownVariation, length: number): void {
  stopReplayOf(shown.key);
  if (tableBranchLength(shown.key) === null && setAutoReplayed(shown.key, length)) return;
  branches.set(shown.key, length);
}

/** doBranch (LizzieFrame.java:12036-12073) on both boards at once: forward from the left board's
 *  whole variation shows 2 moves on each board, then one more on each with room; back, the left
 *  board shows all but the last, then one less, and the right board goes from its whole variation
 *  to its replay length (Java's getReplayBranch), then one less. With no variation on the left
 *  board the right board's own length decides the first step forward, as Java's left cursor only
 *  leaves SHOW_NORMAL_BOARD at that step. */
function doBranch(left: ShownVariation | null, right: ShownVariation | null, down: boolean): void {
  const leftLength = left ? displayedLength(left) : null;
  const rightLength = right ? displayedLength(right) : null;
  if (down) {
    if (left ? leftLength === null : rightLength === null) {
      if (left) setDisplayedLength(left, 2);
      if (right) setDisplayedLength(right, 2);
    } else {
      if (left && leftLength !== null && left.steps > leftLength) setDisplayedLength(left, leftLength + 1);
      if (right && rightLength !== null && right.steps > rightLength) setDisplayedLength(right, rightLength + 1);
    }
  } else {
    if (left && leftLength === null) setDisplayedLength(left, left.steps - 1);
    else if (left && leftLength !== null && leftLength > 1) setDisplayedLength(left, leftLength - 1);
    if (right && rightLength === null) setDisplayedLength(right, right.steps);
    else if (right && rightLength !== null && rightLength > 1) setDisplayedLength(right, rightLength - 1);
  }
  touched();
}

/** BoardRenderer.incrementDisplayedBranchLength (BoardRenderer.java:4617-4637) on one board: the
 *  whole variation becomes 2 moves; 1 move becomes 2 with 自动回放 or 1 + n moves; otherwise n more
 *  (or fewer), up to one past the variation's end. */
function incrementBranch(shown: ShownVariation, n: number): void {
  const length = displayedLength(shown);
  if (length === null) setDisplayedLength(shown, 2);
  else if (length === 1) {
    if (state.view?.settings.display.autoReplayBranch) setDisplayedLength(shown, 2);
    else if (n > 0) setDisplayedLength(shown, Math.min(1 + n, shown.steps + 1));
  } else setDisplayedLength(shown, Math.min(Math.max(0, length + n), shown.steps + 1));
  touched();
}

/** A table's wheel with a clicked row steps its variation (doBranch). */
function wheel(table: Table, down: boolean): boolean {
  if (selection[table].click === -1) return false;
  const { left, right } = shownVariations();
  if (left || right) doBranch(left, right, down);
  return true;
}

/** Shows one step of the given boards' variations (doBranch), else one move of the record
 *  (navigateHistoryNoRefresh). */
function stepOrMove(left: ShownVariation | null, right: ShownVariation | null, down: boolean): void {
  if (left || right) doBranch(left, right, down);
  else navigate({ op: down ? "Forward" : "Back", count: 1 });
}

/** Up / Down and the workbench wheel (Input.java:374-429, 863-893): either board's variation
 *  (hasSelectedVariation: a clicked row's or the hovered candidate's). */
export function stepVariationOrMove(down: boolean): void {
  const { left, right } = shownVariations();
  stepOrMove(left, right, down);
}

/** The 浮动主棋盘's wheel (IndependentMainBoard.processMouseWheelMoved and doBranch,
 *  IndependentMainBoard.java:649-688): its own board only, the main board's variation. */
export function stepMainVariationOrMove(down: boolean): void {
  stepOrMove(shownVariations().left, null, down);
}

/** PageDown / PageUp (Input.java:398-406, 503-511): with the main board's variation shown one
 *  step of it (doBranch), else redo / undo of 10 moves. */
export function pageStep(down: boolean): void {
  const { left, right } = shownVariations();
  if (left) doBranch(left, right, down);
  else if (down) redo(10);
  else undo(10);
}

/** LizzieFrame.redo / redoNoRefresh (LizzieFrame.java:20599-20647): nothing in a game against the
 *  engine; the main board's shown variation, else 双引擎模式's right board's, grows by `count`
 *  moves (incrementDisplayedBranchLength); without one the record goes forward (`browse`, by
 *  default `count` moves). */
export function redo(count: number, browse: Navigation = { op: "Forward", count }): void {
  if (state.view?.game) return;
  const { left, right } = shownVariations();
  if (left) incrementBranch(left, count);
  else if (right) incrementBranch(right, count);
  else navigate(browse);
}

/** LizzieFrame.undo / undoNoRefresh (LizzieFrame.java:20649-20695): nothing in a game against the
 *  engine; with a variation shown on either board one step back of it whatever `count` is
 *  (doBranch(-count) only takes the direction); without one the record goes back (`browse`, by
 *  default `count` moves). */
export function undo(count: number, browse: Navigation = { op: "Back", count }): void {
  if (state.view?.game) return;
  const { left, right } = shownVariations();
  if (left || right) doBranch(left, right, false);
  else navigate(browse);
}

/** AnalysisFrame mouseMoved with 鼠标悬停 and no clicked row: the row under the pointer shows its
 *  variation; the empty area clears it (AnalysisFrame.java:319-363). */
export function frameHover(v: WorkbenchView, id: FrameId, row: number): void {
  const s = selection[id];
  if (!v.settings.display.frameMouseMove || s.click !== -1) return;
  const r = frames[id].rows[row];
  if (!r) {
    if (suggestionClick !== null) {
      suggestionClick = null;
      host?.showVariation(null);
      s.selected = -1;
      s.click = -1;
      touched();
    }
    return;
  }
  if ("reading" in r) return;
  const proof = "proof" in r;
  if (!r.point || (s.selected >= 0 && samePoint(r.point, suggestionClick) && proof === suggestionIsProof)) return;
  s.selected = row;
  suggestionClick = r.point;
  suggestionIsProof = proof;
  host?.showVariation(r.point, proof);
  touched();
}

/** mouseExited (AnalysisFrame.java:384-395). */
export function frameLeave(v: WorkbenchView, id: FrameId): void {
  const s = selection[id];
  if (!v.settings.display.frameMouseMove || s.click !== -1 || suggestionClick === null) return;
  suggestionClick = null;
  host?.showVariation(null);
  s.selected = -1;
  touched();
}

export function frameClick(id: FrameId, row: number, right: boolean): void {
  if (right) rightClick(id, row);
  else leftClick(id, row);
}

export function selectReadingRow(id: Table, row: number, action: string): void {
  const r = (id === "main" ? mainRows : frames[id].rows)[row];
  const session = state.view?.tsumego;
  if (!r || !("reading" in r) || r.locked || !session || readingPreviewBlocked(session) || r.version !== session.reading?.version) return;
  const { version, point } = r;
  if (action === readingActionKey(version, "SelectReading", point)) {
    void run({ type: "Tsumego", op: { op: "SelectReading", version, point } });
  }
}

export function frameWheel(id: FrameId, down: boolean): void {
  wheel(id, down);
}

/** header.mouseReleased. */
export function frameSortBy(id: FrameId, column: number): void {
  frames[id].sort = column;
  touched();
}

// ------------------------------------------------------------------ main window table

/** The list's rows and header at a 12 px font (DESIGN.md 选点列表: 22 px rows). */
const ROW = 22;
const HEADER = 24;

/** refreshSuggestionTableStyle (LizzieFrame.java:2697-2721): the list takes
 *  workspaceFont(PLAIN, frameFontSize) — the theme's UI font when one is named — at the
 *  interface's body step of that size (DESIGN.md Typography). Rows are 22 px and the header 24 px
 *  at a 12 px font; larger fonts add their own height difference, and the row never drops below
 *  Java's menuHeight - 4. */
function mainTableStyle(table: HTMLTableElement): { row: number; header: number } {
  const { menuHeight, type } = frameMetrics();
  const a = appearance();
  table.style.fontFamily = a && customFont(a.theme.uiFontName) ? themeFonts().ui : "";
  table.style.fontSize = `${type.size}px`;
  const family = getComputedStyle(table).fontFamily;
  const c = document.createElement("canvas").getContext("2d")!;
  const height = (size: number) => {
    c.font = `${size}px ${family}`;
    const m = c.measureText("Hg");
    return Math.ceil(m.fontBoundingBoxAscent + m.fontBoundingBoxDescent);
  };
  const grow = type.size === 12 ? 0 : height(type.size) - height(12);
  return { row: Math.max(menuHeight - 4, ROW + grow), header: HEADER + grow };
}
let mainRowHeight = ROW;
/** Widths of 序号, 胜率, 计算量, 占比, 目数 from a border drag or the saved list layout; until then
 *  the content widths (contentWidths). Java's own 15 / 30 / 30 / 45 / 30 (LizzieFrame.java:
 *  907-912) gave the widest share to 占比. */
let mainPreferred: number[] | null = null;
let mainWidths: number[] = [];
let mainStructure = "";

/** The five columns' content widths in the table's faces, with the cells' padding (`last` is the
 *  rightmost shown column): `fit` holds each header (Label), the widest usual figure and the actual
 *  move's row on one line; `least` the actual row with its smaller change under its value. 序号
 *  holds "Pass" and the actual move's smaller 实战 note under its rank (rankWidths). */
function contentWidths(table: HTMLTableElement, heads: string[], last: number): { fit: number[]; least: number[] } {
  const faces = tableFaces(table);
  const { body, caption, width } = faces;
  const figures = [["88.8"], ["9.9k", "99k"], ["88.8"], ["-88.8"]];
  // The change after 胜率's and 目数's values ("99.2 ↓0.1"), with the 4 px before it (.actual-note).
  const change = width("↓88.8", caption) + 4;
  // 序号: 8 px before and a 6 px gap after.
  const rank = rankWidths(faces, heads[0], ["20", "Pass"], t("AnalysisFrame.actual"), 14);
  const fit: number[] = [rank.fit], least: number[] = [rank.least];
  heads.slice(1).forEach((head, i) => {
    const k = i + 1;
    const figure = Math.max(width(head, caption), ...figures[i].map((f) => width(f, body)));
    // The right-aligned columns: their right padding.
    const pad = k === last ? 12 : 8;
    const note = k === 1 || k === 4 ? change : 0;
    fit.push(Math.ceil(figure + note) + pad);
    least.push(Math.ceil(Math.max(figure, note)) + pad);
  });
  return { fit, least };
}

/** The main list's widths across `width`. 序号 keeps its `preferred` width between its stacked
 *  (`least`) and one-line (`fit`) content width, never wider, as it holds nothing longer. The
 *  others start from `preferred`, no narrower than their one-line content where the list has
 *  room, else than the stacked actual row, and share the room left over. A list too narrow even
 *  for `least` keeps it and scrolls sideways, so its header and figures stay whole. */
function mainLayout(preferred: number[], width: number, fit: number[], least: number[]): number[] {
  const rank = Math.max(least[0], Math.min(preferred[0], fit[0]));
  const atLeast = (floor: number[]) => preferred.slice(1).map((w, k) => Math.max(w, floor[k + 1]));
  const levels: [number, number[]][] = [[rank, atLeast(fit)], [rank, atLeast(least)], [least[0], least.slice(1)]];
  for (const [first, rest] of levels) {
    if (first + rest.reduce((s, w) => s + w, 0) <= width) return [first, ...layoutColumns(rest, width - first)];
  }
  return least;
}

/** The i18n keys of the main list's five headers: 序号, 胜率, 计算量, 占比, 目数. */
const MAIN_HEADS = ["AnalysisFrame.column1", "LizzieFrame.listColumn2", "AnalysisFrame.column5", "LizzieFrame.listColumn4", "AnalysisFrame.column8"];

/** The main list's scroll bar down its side (styles.css #table: overflow-y scroll, 8 px bar). */
const SCROLL_BAR = 8;
let leastFor: { key: string; width: number } | null = null;

/** The width the main 选点列表 needs to show all five columns without scrolling sideways: their
 *  `least` content widths (contentWidths) and its scroll bar. The figures measured are fixed
 *  samples, so it follows the language and the list's faces only, never the analysis; it is
 *  measured once per language and face on a header row put in the list's host for the moment. */
export function mainTableLeastWidth(): number {
  const heads = MAIN_HEADS.map((k) => t(k));
  const key = `${heads.join("\n")}\n${t("AnalysisFrame.actual")}\n${appearance()?.theme.uiFontName}\n${frameMetrics().type.size}`;
  if (leastFor?.key === key) return leastFor.width;
  const probe = document.createElement("table");
  const row = probe.createTHead().insertRow();
  for (const h of heads) row.append(Object.assign(document.createElement("th"), { textContent: h }));
  document.getElementById("table")!.append(probe);
  mainTableStyle(probe);
  const width = contentWidths(probe, heads, heads.length - 1).least.reduce((s, w) => s + w, 0) + SCROLL_BAR;
  probe.remove();
  leastFor = { key, width };
  return width;
}

/** The main 选点列表 (getRowCount / getValueAt, LizzieFrame.java:14725-14916): at most 20 rows;
 *  the coordinate column stays hidden and the 目数 column shows with score data only, a Gomoku
 *  engine's 和棋率 in its place. */
export function renderMainTable(host: HTMLElement, v: WorkbenchView): void {
  const hasScore = !!v.analysis?.candidates.some((c) => c.score_lead !== null);
  const hasDraw = !hasScore && !!v.analysis?.candidates.some((c) => c.draw_rate !== null);
  const columns = hasScore || hasDraw ? 5 : 4;
  const structure = `${host.clientWidth}:${columns}:${hasDraw}:${t("AnalysisFrame.column1")}:${appearance()?.theme.uiFontName}`;
  if (mainStructure !== structure) {
    mainStructure = structure;
    const allHeads = MAIN_HEADS.map((k) => t(k));
    if (hasDraw) allHeads[4] = drawRateName();
    const heads = allHeads.slice(0, columns);
    const table = document.createElement("table");
    const colgroup = document.createElement("colgroup");
    const thead = document.createElement("thead"), body = document.createElement("tbody");
    const headRow = thead.insertRow();
    for (const h of heads) {
      const th = document.createElement("th");
      th.textContent = h;
      headRow.append(th);
      colgroup.append(document.createElement("col"));
    }
    const apply = (widths: number[]) => {
      mainWidths = widths;
      table.style.width = `${widths.reduce((s, w) => s + w, 0)}px`;
      [...colgroup.children].forEach((col, k) => ((col as HTMLElement).style.width = `${widths[k]}px`));
    };
    // Java writes the widths only while the score column shows (Config.persist); the 和棋率
    // column is the same column.
    const report = () => void invoke("set_main_list_columns", { columns: columns === 5 ? mainWidths : null });
    let content = { fit: [] as number[], least: [] as number[] };
    // 序号 is dragged no wider than its one-line content (mainLayout keeps it there too).
    bindColumnResize(headRow, () => mainWidths, apply, (widths) => {
      // A hidden 目数 column keeps the width it had (listTableColum5Width).
      mainPreferred = columns === 5 ? widths : [...widths, (mainPreferred ?? content.fit)[4]];
      apply(widths);
      report();
    }, (column) => (column === 0 ? content.fit[0] : Infinity));
    const rowAt = (ev: MouseEvent) => (ev.target as HTMLElement).closest<HTMLTableRowElement>("tbody tr")?.sectionRowIndex ?? -1;
    guardReadingPress(body, () => true);
    body.addEventListener("click", (ev) => {
      const row = rowAt(ev);
      const action = body.rows[row]?.dataset.action;
      if (action) selectReadingRow("main", row, action);
      else if (row >= 0) leftClick("main", row);
    });
    body.addEventListener("auxclick", (ev) => {
      const row = rowAt(ev);
      if (row >= 0 && ev.button === 1) leftClick("main", row);
    });
    body.addEventListener("contextmenu", (ev) => {
      ev.preventDefault();
      const row = rowAt(ev);
      if (row >= 0) rightClick("main", row);
    });
    // With a clicked row the wheel steps its variation; otherwise the list scrolls.
    table.addEventListener("wheel", (ev) => {
      if (ev.deltaY !== 0 && wheel("main", ev.deltaY > 0)) ev.preventDefault();
    }, { passive: false });
    table.append(colgroup, thead, body);
    host.replaceChildren(table);
    // Measured once attached, so the stylesheet's font family applies.
    const style = mainTableStyle(table);
    mainRowHeight = style.row;
    headRow.style.height = `${style.header}px`;
    content = contentWidths(table, allHeads, columns - 1);
    const shown = (w: number[]) => w.slice(0, columns);
    apply(mainLayout(shown(mainPreferred ?? content.fit), host.clientWidth, shown(content.fit), shown(content.least)));
    report();
  }
  const all = buildRows(v, "main");
  const total = totalAllocation(all);
  const firstAnalysis = all.findIndex(analysisRow);
  mainRows = firstAnalysis < 0 ? all : all.slice(0, 20 + firstAnalysis);
  const changes = mainRows.map((r) => rowChanges(r, hasScore && analysisRow(r) && r.shown.score_lead !== null));
  mainCells = mainRows.map((r, k) => {
    if ("proof" in r) return [`${product("tsumegoProofSource")} · ${frameCoordinate(r.point, v.settings.display.coordinateStyle, v.document.size.width, v.document.size.height)}`];
    if ("reading" in r) return [readingRowText(r, v)];
    const cells = [
      orderLabel(r, false),
      withChange(r.shown.winrate, changes[k].winrate),
      playouts(r.visits),
      (total > 0 ? (r.allocation / total) * 100 : 0).toFixed(1),
    ];
    if (hasScore) {
      const shown = r.shown.score_lead;
      cells.push(shown === null ? "--" : withChange(shown, changes[k].score));
    }
    if (hasDraw) cells.push(r.draw === null ? "--" : r.draw.toFixed(1));
    return cells;
  });
  const coloured = colourCells(v, "main", mainRows, mainCells, 3, changes);
  const body = host.querySelector("tbody")!;
  while (body.rows.length > coloured.length) body.deleteRow(body.rows.length - 1);
  coloured.forEach((cells, k) => {
    const row = body.rows[k] ?? body.insertRow();
    const r = mainRows[k];
    // The hidden 坐标 column.
    row.dataset.point = r.point ? `${r.point.x},${r.point.y}` : "pass";
    row.style.height = `${mainRowHeight}px`;
    row.classList.toggle("actual", r.actual);
    const proof = "proof" in r;
    row.classList.toggle("proof", proof);
    const reading = "reading" in r;
    row.classList.toggle("reading", reading);
    if (reading) {
      row.dataset.key = `tsumego.reading.list.${r.point.x}.${r.point.y}`;
      row.dataset.action = r.locked ? "" : readingActionKey(r.version, "SelectReading", r.point);
      row.setAttribute("aria-selected", String(r.reading.selected && !r.locked));
    } else {
      delete row.dataset.key;
      delete row.dataset.action;
      row.removeAttribute("aria-selected");
    }
    while (row.cells.length > cells.length) row.deleteCell(row.cells.length - 1);
    cells.forEach((c, column) => {
      const cell = row.cells[column] ?? row.insertCell();
      if (column === 0) cell.colSpan = proof || reading ? columns : 1;
      if (cell.dataset.text !== c.text) {
        cell.dataset.text = c.text;
        cell.replaceChildren(...(r.actual ? actualParts(c.text, column === 0) : [c.text]));
      }
      // The actual row's cells carry their text as a tooltip.
      cell.title = r.actual ? c.text : "";
      cell.style.color = c.fg;
      // 占比: its share underline over the row's own tint (cellBackground).
      Object.assign(cell.style, cellBackground(c, cells[0].bg));
    });
  });
}

/** Everything the main table draws from besides the view's analysis and history. */
export function mainTableSignature(v: WorkbenchView): string {
  const d = v.settings.display;
  const proof = proofFirst(v.tsumego);
  const session = v.tsumego;
  const reading = session?.reading;
  const readingSig = session && reading ? JSON.stringify([reading.version, reading.ranking, reading.candidates, reading.selected, readingPreviewBlocked(session)],
    (key, value) => key === "pv" || key === "end" ? undefined : value) : "";
  return `${revision}:${d.winLossThresholds.join(",")}:${d.scoreLossThresholds.join(",")}:${v.tsumego?.mode === "Frame"}:${proof?.x},${proof?.y}:${proof || reading ? d.coordinateStyle : ""}:${readingSig}`;
}

// ------------------------------------------------------------------ 独立选点列表 rows

/** Preferred column widths until the user drags a border; the window's width is shared out from
 *  them. At the default window size every header and the actual move's row show in full inside
 *  the cells' padding in each language (Java's own: AnalysisFrame.java:249-259). */
export const FRAME_WIDTHS = [42, 26, 38, 60, 34, 44, 44, 58, 48];

/** getColumnCount (AnalysisFrame.java:769-781): 9 with a KataGo engine or when a main-line node
 *  holds score data (Board.isContainsKataData / isContainsKataData2, Board.java:5854-5870: from
 *  the start, the line's last node not checked), each window from its own engine. Java's Sai
 *  engine also gives 9; the core does not report Sai. */
export function frameNine(v: WorkbenchView, id: FrameId): boolean {
  if (id === "sub" ? v.engine.secondary?.katago : v.engine.foreground?.katago) return true;
  const history = id === "sub" ? v.secondary?.history ?? [] : v.history;
  const scored = new Set(history.filter((p) => p.score_lead !== null).map((p) => p.node));
  for (let id: number | undefined = state.root; id !== undefined; ) {
    const next: number | undefined = state.nodes.get(id)?.children[0];
    if (next === undefined) break;
    if (scored.has(id)) return true;
    id = next;
  }
  return false;
}

/** Collections.sort by sortnum, descending and stable (AnalysisFrame.java:948-989); a missing
 *  value sorts last, as Java's -10000 placeholder does. */
const SORT_KEYS: Record<number, (r: AnalysisRow) => number | null> = {
  2: (r) => r.lcb,
  3: (r) => r.winrate,
  4: (r) => r.visits,
  5: (r) => r.visits,
  6: (r) => r.prior,
  7: (r) => r.score ?? r.draw,
  8: (r) => r.stdev,
};

/** A window's contents for its layout (`nine` columns), `widths` when the layout is new. */
export function framePayload(v: WorkbenchView, id: FrameId, nine: boolean, layout: number, widths: number[] | null): FramePayload {
  const d = v.settings.display;
  const rows = buildRows(v, id);
  const key = SORT_KEYS[frames[id].sort];
  if (key) rows.sort((a, b) => analysisRow(a) && analysisRow(b)
    ? (key(b) ?? -Infinity) - (key(a) ?? -Infinity) || 0
    : Number(analysisRow(a)) - Number(analysisRow(b)));
  frames[id].rows = rows;
  const total = totalAllocation(rows);
  const { width, height } = v.document.size;
  const changes = rows.map((r) => rowChanges(r, nine && analysisRow(r) && r.sideToMove.score_lead !== null));
  const cells = (frames[id].cells = rows.map((r, k) => {
    if ("proof" in r) return [`${product("tsumegoProofSource")} · ${frameCoordinate(r.point, d.coordinateStyle, width, height)}`];
    if ("reading" in r) return [readingRowText(r, v)];
    const cells = [
      orderLabel(r, true),
      frameCoordinate(r.point, d.coordinateStyle, width, height),
      r.lcb === null ? "--" : r.lcb.toFixed(1),
      withChange(r.sideToMove.winrate, changes[k].winrate),
      r.order === -100 ? t("AnalysisFrame.exclude") : playouts(r.visits),
      (total > 0 ? (r.allocation / total) * 100 : 0).toFixed(1),
      r.prior === null ? "--" : r.prior.toFixed(2),
    ];
    if (nine) {
      // A Gomoku engine's 和棋率 in the 目数 column; it has no uncertainty.
      const shown = r.sideToMove.score_lead ?? r.draw;
      const change = r.sideToMove.score_lead === null ? 0 : changes[k].score;
      cells.push(shown === null ? "--" : withChange(shown, change), r.stdev === null ? "--" : r.stdev.toFixed(1));
    }
    return cells;
  }));
  const draws = rows.some((r) => analysisRow(r) && r.draw !== null);
  const headers = [
    t("AnalysisFrame.column1"), t("AnalysisFrame.column2"), t("AnalysisFrame.column3"), t("AnalysisFrame.column4"),
    t("AnalysisFrame.column5"), t("AnalysisFrame.column6"), t("AnalysisFrame.column7"),
  ];
  if (nine) headers.push(draws ? drawRateName() : t("AnalysisFrame.column8"), t("AnalysisFrame.column9"));
  // paintBottomPanel (AnalysisFrame.java:485-555): the candidates themselves, no actual row.
  const analysis = id === "sub" ? v.secondary?.analysis ?? null : v.analysis;
  const best = analysis?.candidates ?? [];
  let stats: string | null = null;
  const bars: FrameBar[] = [];
  if (best.length) {
    const allocation = best.reduce((s, c) => s + c.allocation_visits, 0);
    const maxAllocation = Math.max(...best.map((c) => c.allocation_visits));
    const maxVisits = Math.max(...best.map((c) => c.visits));
    let spread = 0;
    for (let i = 0; i < 11; i++) {
      const gap = maxAllocation - (i < best.length ? best[i].allocation_visits : 0);
      spread += gap * gap;
    }
    const concentration = Math.sqrt(allocation > 0 ? spread / 10 / allocation / allocation : 0) * 100;
    stats = `${t("AnalysisFrame.totalVisits")}${playouts(analysis!.visits)} ${t("AnalysisFrame.maxVisits")}${playouts(maxVisits)} ${t("AnalysisFrame.concentration")}${concentration.toFixed(2)}%`;
    for (const c of best)
      bars.push({
        ratio: maxAllocation > 0 ? c.allocation_visits / maxAllocation : 0,
        text: `${(allocation > 0 ? (c.allocation_visits / allocation) * 100 : 0).toFixed(2)}%`,
      });
  }
  return {
    document: v.document.id,
    headers,
    sorted: frames[id].sort in SORT_KEYS ? frames[id].sort : null,
    widths,
    layout,
    rows: colourCells(v, id, rows, cells, 5, changes),
    actualRow: rows.findIndex((r) => r.actual),
    proofRow: rows.findIndex((r) => "proof" in r),
    readingRows: id === "frame" && v.tsumego?.reading ? rows.map((r) => "reading" in r ? {
      key: `tsumego.reading.list.${r.point.x}.${r.point.y}`,
      action: r.locked ? "" : readingActionKey(r.version, "SelectReading", r.point),
      selected: r.reading.selected && !r.locked,
    } : null) : undefined,
    actualNote: t("AnalysisFrame.actual"),
    list: d.bestMovesList,
    graph: d.bestMovesGraph,
    boxes: [
      { key: "list", label: t("AnalysisFrame.checkList"), checked: d.bestMovesList },
      { key: "graph", label: t("AnalysisFrame.checkGraph"), checked: d.bestMovesGraph },
      { key: "showNext", label: t("AnalysisFrame.checkShowNext"), checked: d.frameShowNext },
      { key: "mouseMove", label: t("AnalysisFrame.checkUseMouseMove"), checked: d.frameMouseMove },
    ],
    stats,
    bars,
    uiFont: themeFonts().ui,
    menuHeight: frameMetrics().menuHeight,
    frameFontSize: frameMetrics().frameFontSize,
  };
}

/** What the acceptance probe reports of the tables. */
export function tablesReport() {
  const list = document.getElementById("table");
  return {
    suggestionClick,
    branchLength: branches.values().next().value ?? null,
    // rowMiddles: each body row's vertical middle in the window, where a probe's click lands on it.
    // actualLevel: the actual row's loss level (5 the best), null without one; actualOverflow:
    // whether each of its cells is wider than its column. leastWidth: mainTableLeastWidth;
    // sideways: whether the list is wider than its host and scrolls sideways; heads: the header
    // row as drawn.
    main: { rows: mainCells, heads: [...document.querySelectorAll<HTMLTableCellElement>("#table thead th")].map((th) => th.textContent ?? ""), selectedRow: selection.main.selected, clickedRow: selection.main.click, columns: mainWidths, actualLevel: actualLevel.main, actualOverflow: [...document.querySelectorAll<HTMLTableCellElement>("#table tbody tr.actual td")].map((td) => td.scrollWidth > td.clientWidth), rowMiddles: [...document.querySelectorAll<HTMLTableRowElement>("#table tbody tr")].map((row) => { const box = row.getBoundingClientRect(); return Math.round(box.top + box.height / 2); }), leastWidth: leastFor?.width ?? null, sideways: !!list && list.scrollWidth > list.clientWidth },
    frame: { rows: frames.frame.cells, selectedRow: selection.frame.selected, clickedRow: selection.frame.click, sort: frames.frame.sort, actualLevel: actualLevel.frame },
    sub: { rows: frames.sub.cells, selectedRow: selection.sub.selected, clickedRow: selection.sub.click, sort: frames.sub.sort, actualLevel: actualLevel.sub },
  };
}
