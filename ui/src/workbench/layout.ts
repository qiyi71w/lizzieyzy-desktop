// The workbench geometry. Ports of the fixed Java geometry (cb53acc):
//  - InFrameLayout.layout with every panel flag and the persisted shares (InFrameLayout.java:262-472)
//  - the 放大胜率图 landscape layout of LizzieFrame.paintMianPanel (LizzieFrame.java:7255-7692)
//  - InFrameLeftoverDragHandles' hot zones (InFrameLeftoverDragHandles.java:61-162)
//  - BoardRenderer.calculatePixelMargins (BoardRenderer.java:3678-3746) and re-centering (:743)
//  - SubBoardRenderer.calculatePixelMargins (SubBoardRenderer.java:1353-1422)
// and this product's own layouts of 经典 (放大小棋盘), 思考, 四方图 and 双引擎模式 (DESIGN.md 布局模式).
import type { Point } from "../contract/generated";
import type { ArrangementDivider } from "./arrangement";

export interface Rect {
  x: number;
  y: number;
  w: number;
  h: number;
}

/** The in-frame panels of the Normal mode workbench. */
export type PanelId = "captured" | "stat" | "graph" | "comment" | "status" | "tree" | "table" | "sub";

export interface Panels {
  board: Rect;
  captured: Rect;
  stat: Rect;
  graph: Rect;
  comment: Rect;
  ponderingY: number;
  tree: Rect;
  table: Rect;
  sub: Rect;
  /** Frosted background containers (LizzieFrame.java:7491-7529), in Java's paint order. */
  glass: Rect[];
  /** Which panels Java draws for this request. */
  shown: Record<PanelId, boolean>;
  /** The separator drag zones; only the locked in-frame layout has them. */
  handles: Handles | null;
  /** The status lines' rectangle when it is not the strip left of the board (浮动棋盘模式). */
  status?: Rect;
  /** Set when a panel arrangement placed the panels (arrangement.ts): its in-column dividers.
   *  The sub board's rectangle is then already its section. */
  arranged?: { dividers: ArrangementDivider[] };
}

/** What the layout depends on (LizzieFrame.java:7164-7228). */
export interface LayoutRequest {
  cols: number;
  rows: number;
  showComment: boolean;
  showSubBoard: boolean;
  showVariationGraph: boolean;
  /** Config.showListPane(): the preference while the mode and 大胜率图 allow the list. */
  showListPane: boolean;
  showStatus: boolean;
  showCaptured: boolean;
  showWinrateGraph: boolean;
  /** Config.largeSubBoard and largeWinrateGraph, the stored flags. */
  largeSubBoard: boolean;
  largeWinrateGraph: boolean;
  boardPositionProportion: number;
  leftoverLeftShare: number | null;
  commentHeightShare: number | null;
  variationGraphShare: number | null;
  /** The width the 选点列表 needs to show its columns whole in the current language and faces
   *  (table.ts mainTableLeastWidth); the mode layouts' panel column keeps room for it. */
  listLeastWidth: number;
  /** The height of one of the status lines at the interface's font size (panels.ts). */
  statusLine: number;
}

/** The drag zones and the values a drag maps the pointer through (InFrameLeftoverDragHandles.update). */
export interface Handles {
  left: Rect | null;
  right: Rect | null;
  commentTop: Rect | null;
  variationList: Rect | null;
  leftoverWidth: number;
  boardX: number;
  boardWidth: number;
  commentSplitBottom: number;
  commentSplitH: number;
  commentSeamY: number;
  variationContainerH: number;
  variationTop: number;
  variationSeamY: number;
}

const i = Math.trunc;
const NONE: Rect = { x: 0, y: 0, w: 0, h: 0 };
const MIN_COMMENT_HEIGHT = 68;
const MIN_CANDIDATE_TABLE_HEIGHT = 36;

/** The Normal mode workbench: the locked in-frame layout unless 放大小棋盘 (经典模式's layout) or
 *  放大胜率图 shows (useLockedInFrameLayout, LizzieFrame.java:7176-7180); the drag zones exist in
 *  landscape only. `locked` is false outside Config.isNormalMode (简洁模式): the same geometry
 *  without the persisted drag shares or drag zones. */
export function workbenchLayout(width: number, height: number, r: LayoutRequest, locked = true): Panels {
  if (r.showSubBoard && r.largeSubBoard) return classicFrame(width, height, r).panels;
  if (r.showWinrateGraph && r.largeWinrateGraph) return largeWinrateLayout(width, height, r);
  if (!locked) return inFrameLayout(width, height, { ...r, leftoverLeftShare: null, commentHeightShare: null, variationGraphShare: null }, false);
  return inFrameLayout(width, height, r, width >= height);
}

/** The status lines' height: Java's share of the panel (InFrameLayout.java), which holds two lines,
 *  and one line more for the state under the engine's name; in a low window at least what those two
 *  take at 9 px (paintStatus) in a card. */
function statusHeight(width: number, height: number, r: LayoutRequest): number {
  const share = i(Math.min(width, height) * 0.023) + i(Math.max(width, height) * 0.04);
  return Math.max(share + r.statusLine, 2 * CARD_INSET + 20);
}

/** The in-frame layout's board and the two columns beside it (InFrameLayout.java:262-300): what an
 *  arrangement keeps of the Java geometry. The left column ends at the status lines
 *  (`ponderingY`); `statH` is the statistics strip's height. */
export interface InFrame {
  maxBound: number;
  maxSize: number;
  panelMargin: number;
  leftoverWidth: number;
  board: Rect;
  left: Rect;
  right: Rect;
  ponderingY: number;
  statH: number;
}

export function inFrame(width: number, height: number, r: LayoutRequest): InFrame {
  const maxBound = Math.max(width, height);
  const maxSize = Math.max(Math.min(width, height), Math.max(r.cols, r.rows) + 5);
  const panelMargin = i(maxSize * 0.02);
  const leftoverWidth = width - maxSize;
  let boardX = i(leftoverWidth / 8) * r.boardPositionProportion;
  if (r.leftoverLeftShare !== null) {
    const minBoardX = panelMargin;
    const maxBoardX = width - maxSize - panelMargin;
    const raw = Math.round(leftoverWidth * r.leftoverLeftShare);
    if (minBoardX <= maxBoardX) boardX = Math.max(minBoardX, Math.min(maxBoardX, raw));
  }
  const boardY = i((height - maxSize) / 2);
  const vx = boardX + maxSize + panelMargin;
  let ponderingY = Math.max(0, height);
  if (r.showStatus) ponderingY -= statusHeight(width, height, r);
  return {
    maxBound,
    maxSize,
    panelMargin,
    leftoverWidth,
    board: { x: boardX, y: boardY, w: maxSize, h: maxSize },
    left: { x: 0, y: 0, w: boardX - panelMargin, h: ponderingY },
    right: { x: vx, y: 0, w: width - vx, h: height },
    ponderingY,
    statH: i(maxSize / 10),
  };
}

function inFrameLayout(width: number, height: number, r: LayoutRequest, handles: boolean): Panels {
  const frame = inFrame(width, height, r);
  const { maxSize, leftoverWidth, ponderingY } = frame;
  const boardX = frame.board.x;
  const boardY = frame.board.y;
  const capx = 0;
  const capy = 0;
  const capw = frame.left.w;
  let caph = boardY + i(maxSize / 8);
  const statx = capx;
  let staty = capy + caph;
  const statw = capw;
  let stath = frame.statH;
  let gry = staty + stath;
  let grh = i(maxSize / 3);
  const vx = frame.right.x;
  const vy = capy;
  const vw = frame.right.w;
  const vh = height - vy;

  let subBoardY = gry + grh;
  const subBoardWidth = statw;
  const subBoardHeight = ponderingY - subBoardY;
  let subBoardLength = Math.min(subBoardWidth, subBoardHeight);
  let subBoardX = statx + i((statw - subBoardLength) / 2);

  let treeh = vh;
  let cx = vx;
  let cy = vy;
  let cw = vw;
  let ch = vh;
  const variations = r.showVariationGraph || r.showListPane;
  if (r.showComment) {
    // The comment takes the left slot; the sub board moves to the right column.
    if (variations) {
      treeh = i(vh / 2);
      cy = vy + treeh;
      ch = treeh;
    }
    const [tempx, tempy, tempw, temph] = [cx, cy, cw, ch];
    cx = subBoardWidth > subBoardHeight ? subBoardX - i((subBoardWidth - subBoardHeight) / 2) : subBoardX;
    cy = subBoardY;
    cw = subBoardWidth;
    ch = subBoardHeight;
    subBoardX = tempx;
    subBoardY = tempy;
    subBoardLength = Math.min(tempw, temph);
  }
  if (r.showSubBoard && r.showComment) {
    treeh = treeh + i(vh / 2) - subBoardLength;
    subBoardY = variations ? subBoardY + i(vh / 2) - subBoardLength : subBoardY + vh - subBoardLength;
    subBoardY = Math.max(subBoardY, vy);
  }
  if (variations && r.showSubBoard !== r.showComment) treeh = vh;

  const treeContainerH = treeh;
  let table = NONE;
  if (r.showListPane) {
    if (r.showVariationGraph) {
      const containerH = treeh;
      const maxVar = containerH - MIN_CANDIDATE_TABLE_HEIGHT;
      if (r.variationGraphShare !== null && maxVar >= 0) {
        treeh = Math.max(0, Math.min(maxVar, Math.round(containerH * r.variationGraphShare)));
        table = { x: vx, y: vy + treeh, w: vw, h: containerH - treeh };
      } else {
        // tree and candidate table each take half (LizzieFrame.java:7613-7616)
        treeh = i(containerH / 2);
        table = { x: vx, y: vy + treeh, w: vw, h: treeh };
      }
    } else table = { x: vx, y: vy, w: vw, h: treeh };
  }

  if (r.showComment && r.commentHeightShare !== null && ch > 0) {
    const splitBottom = cy + ch;
    const splitH = splitBottom - capy;
    if (MIN_COMMENT_HEIGHT <= splitH) {
      ch = Math.max(MIN_COMMENT_HEIGHT, Math.min(splitH, Math.round(splitH * r.commentHeightShare)));
      cy = splitBottom - ch;
      const aboveH = cy - capy;
      caph = Math.min(caph, Math.max(0, aboveH));
      stath = Math.min(stath, Math.max(0, aboveH - caph));
      grh = Math.max(0, aboveH - caph - stath);
      staty = capy + caph;
      gry = staty + stath;
    }
  }

  const board = { x: boardX, y: boardY, w: maxSize, h: maxSize };
  const comment = r.showComment ? { x: cx, y: cy, w: cw, h: ch } : NONE;
  const tree = r.showVariationGraph ? { x: vx, y: vy, w: vw, h: treeh } : NONE;
  const captured = { x: capx, y: capy, w: capw, h: caph };
  const glass: Rect[] = [];
  if (r.showWinrateGraph) glass.push({ x: statx, y: staty, w: statw, h: stath + grh });
  if (variations) glass.push({ x: vx, y: vy, w: vw, h: treeContainerH });
  if (r.showComment) glass.push(comment);
  if (r.showCaptured) glass.push(captured);
  return {
    board,
    captured,
    stat: { x: statx, y: staty, w: statw, h: stath },
    graph: { x: statx, y: gry, w: statw, h: grh },
    comment,
    ponderingY,
    tree,
    table,
    sub: r.showSubBoard ? { x: subBoardX, y: subBoardY, w: subBoardLength, h: subBoardLength } : NONE,
    glass,
    shown: {
      captured: r.showCaptured,
      stat: r.showWinrateGraph,
      graph: r.showWinrateGraph,
      comment: r.showComment,
      status: r.showStatus,
      tree: r.showVariationGraph,
      table: r.showListPane && table.w >= 10 && table.h >= 5,
      sub: r.showSubBoard,
    },
    handles: handles
      ? dragHandles(r, board, { x: capx, y: capy, w: capw, h: height - capy }, { x: vx, y: vy, w: vw, h: vh }, comment, tree, table, captured, leftoverWidth)
      : null,
  };
}

/** One of the two zones on the board's sides (InFrameLeftoverDragHandles.place at zoom 1), present
 *  while its column holds a shown panel. */
export function edgeZone(present: boolean, leftEdge: boolean, column: Rect, board: Rect, leftoverWidth: number): Rect | null {
  if (!present || leftoverWidth <= 0) return null;
  let x: number;
  let w: number;
  if (leftEdge) {
    const hot = Math.max(6, board.x - (column.x + column.w) + 4);
    x = Math.max(column.x, board.x - hot);
    w = board.x - x;
  } else {
    const boardRight = board.x + board.w;
    x = boardRight;
    w = Math.min(Math.max(6, column.x - boardRight + 4), column.x + column.w - x);
  }
  return w < 1 || board.h < 1 ? null : { x, y: board.y, w, h: board.h };
}

/** InFrameLeftoverDragHandles.update / place / placeHorizontal at zoom 1, in panel coordinates. */
function dragHandles(r: LayoutRequest, board: Rect, leftColumn: Rect, rightColumn: Rect, comment: Rect, tree: Rect, table: Rect, captured: Rect, leftoverWidth: number): Handles {
  const leftOccupied = r.showCaptured || r.showWinrateGraph || r.showComment || r.showSubBoard;
  const rightOccupied = r.showVariationGraph || r.showListPane || (r.showSubBoard && r.showComment);
  const seam = (dividerY: number | null, along: Rect): Rect | null => {
    if (dividerY === null || along.w < 1) return null;
    let y = dividerY - 2;
    let h = 6;
    if (y < 0) {
      h += y;
      y = 0;
    }
    return h < 1 ? null : { x: along.x, y, w: along.w, h };
  };
  return {
    left: edgeZone(leftOccupied, true, leftColumn, board, leftoverWidth),
    right: edgeZone(rightOccupied, false, rightColumn, board, leftoverWidth),
    commentTop: seam(comment.h > 0 ? comment.y : null, comment),
    variationList: seam(r.showVariationGraph && r.showListPane ? table.y : null, table),
    leftoverWidth,
    boardX: board.x,
    boardWidth: board.w,
    commentSplitBottom: comment.y + comment.h,
    commentSplitH: comment.h > 0 ? comment.y + comment.h - captured.y : 0,
    commentSeamY: comment.y,
    variationContainerH: tree.h + table.h,
    variationTop: tree.h > 0 ? tree.y : table.y,
    variationSeamY: table.y,
  };
}

/** 放大胜率图 in landscape (LizzieFrame.java:7255-7300, 7385-7414, 7491-7692): the board moves to
 *  the right edge and the panels share the space on its left, the graph taking the most of it.
 *  Laid out only while the graph shows; the persisted shares belong to the locked layout only. */
function largeWinrateLayout(width: number, height: number, r: LayoutRequest): Panels {
  const maxSize = Math.max(Math.min(width, height), Math.max(r.cols, r.rows) + 5);
  const boardY = i((height - maxSize) / 2);
  const panelMargin = i(maxSize * 0.02);
  const boardX = width - maxSize - panelMargin;
  const spaceW = boardX - panelMargin;
  const panelW = i(spaceW / 2);
  const panelH = i(height / 4);
  let ponderingY = height;
  if (r.showStatus) ponderingY -= statusHeight(width, height, r);
  const capy = panelH + 1;
  const caph = i((ponderingY - panelH) * 0.15);
  const staty = capy + caph;
  const stath = caph;
  const gry = staty + stath;
  const grh = ponderingY - gry;
  const [vx, vy, vw, vh] = [panelW, 0, panelW, panelH];
  let subBoardX = i((vw - Math.min(panelW, panelH)) / 2);
  let subBoardY = 0;
  let subBoardLength = Math.min(panelW, panelH);
  const variations = r.showVariationGraph || r.showListPane;
  let treeh = vh;
  let [cx, cy, cw, ch] = [vx, vy, vw, vh];
  if (r.showComment) {
    if (variations) {
      treeh = i(vh / 2);
      cy = vy + treeh;
      ch = treeh;
    }
    // The comment takes the sub board's place; the sub board moves to the comment's.
    const [tempx, tempy, tempw, temph] = [cx, cy, cw, ch];
    cx = panelW > panelH ? subBoardX - i((panelW - panelH) / 2) : subBoardX;
    cy = subBoardY;
    cw = panelW;
    ch = panelH;
    subBoardX = tempx;
    subBoardY = tempy;
    subBoardLength = Math.min(tempw, temph);
  }
  // Background containers, in paint order (7491-7529).
  const glass: Rect[] = [{ x: 0, y: staty, w: spaceW, h: stath + grh }];
  if (variations) {
    if (!r.showSubBoard && r.showComment) treeh = vh;
    glass.push({ x: vx, y: vy, w: vw, h: treeh });
  }
  if (r.showComment) glass.push({ x: cx, y: cy, w: cw, h: ch });
  const captured = { x: 0, y: capy, w: spaceW, h: caph };
  if (r.showCaptured) glass.push(captured);
  // The variation tree and the list (7607-7625); 大胜率图 never shows the list (showListPane()).
  let table: Rect | null = null;
  let tree = NONE;
  if (variations) {
    if (r.showListPane) {
      if (r.showVariationGraph) {
        treeh = i(treeh / 2);
        table = { x: vx, y: vy + treeh, w: vw, h: treeh };
      } else table = { x: vx, y: vy, w: vw, h: treeh };
    }
    if (r.showVariationGraph) tree = r.showCaptured ? { x: vx, y: vy, w: vw, h: treeh } : { x: vx - vw, y: vy, w: vw * 2, h: treeh };
  }
  return {
    board: { x: boardX, y: boardY, w: maxSize, h: maxSize },
    captured,
    stat: { x: 0, y: staty, w: spaceW, h: stath },
    graph: { x: 0, y: gry, w: spaceW, h: grh },
    comment: r.showComment ? { x: cx, y: cy, w: cw, h: ch } : NONE,
    ponderingY,
    tree,
    table: table ?? NONE,
    sub: r.showSubBoard ? { x: subBoardX, y: subBoardY, w: subBoardLength, h: subBoardLength } : NONE,
    glass,
    shown: {
      captured: r.showCaptured,
      stat: true,
      graph: true,
      comment: r.showComment,
      status: r.showStatus,
      tree: r.showVariationGraph,
      table: table !== null,
      sub: r.showSubBoard,
    },
    handles: null,
  };
}

/** A panel in a column of the mode layouts below: a fixed height, or a share of what is left. */
interface Slot {
  id: PanelId;
  h?: number;
}

/** The panels of a column, top to bottom: those with a height keep it and the others share the
 *  rest equally (the last of them takes the rounding); with none to share it the last panel
 *  takes the rest, so that the column is always filled. */
function stack(x: number, y: number, w: number, h: number, slots: readonly Slot[]): Map<PanelId, Rect> {
  const flexible = slots.filter((s) => s.h === undefined);
  const shared = flexible.length ? flexible : slots.slice(-1);
  const rest = Math.max(0, h - slots.filter((s) => !shared.includes(s)).reduce((sum, s) => sum + s.h!, 0));
  const each = shared.length ? i(rest / shared.length) : 0;
  const out = new Map<PanelId, Rect>();
  let at = y;
  for (const s of slots) {
    const sh = !shared.includes(s) ? s.h! : s === shared[shared.length - 1] ? rest - each * (shared.length - 1) : each;
    out.set(s.id, { x, y: at, w, h: sh });
    at += sh;
  }
  return out;
}

/** The 对局信息 and 胜率 panels of the mode layouts take the default mode's heights at this panel
 *  height (inFrame with a board as high as the panel), so their text is drawn at the same size. */
const capturedHeight = (height: number) => i(height / 8);
const statHeight = (height: number) => i(height / 10);

/** The width a column of panels keeps beside the boards of the mode layouts: 0.4 of the panel's
 *  height, 280 to 380 px, wide enough for the default mode's text of the 对局信息 and 胜率 panels;
 *  with the 选点列表 shown at least its card around the list's whole columns too (a language that
 *  needs more than 380 px scrolls the list sideways). The boards take the rest; what they leave
 *  when the height limits them goes to the column too. */
function panelColumnWidth(height: number, r: LayoutRequest): number {
  const list = r.showListPane ? r.listLeastWidth + 2 * CARD_INSET : 0;
  return Math.min(380, Math.max(280, list, i(height * 0.4)));
}

/** The least height of the win-rate graph laid across under or beside the boards. */
function graphStripHeight(height: number): number {
  return Math.max(120, i(height / 6));
}

/** A board's rectangle in its share of the panel: CARD_INSET in, in line with the cards. */
function inset(r: Rect): Rect {
  return { x: r.x + CARD_INSET, y: r.y + CARD_INSET, w: Math.max(0, r.w - 2 * CARD_INSET), h: Math.max(0, r.h - 2 * CARD_INSET) };
}

/** 经典模式's layout, shown whenever the sub board is shown large (放大小棋盘): the main board at the
 *  panel's full height at the right; beside it the win-rate graph above the large sub board, and
 *  on the far left one column of the other panels (对局信息, 胜率, the tree, 选点列表, the comment
 *  and the status lines, as shown) at the default mode's heights. The column keeps a readable
 *  width first, the main board takes the rest; the boards' edges line up with the cards. The
 *  middle keeps 0.4 of the height while the main board is at least as wide; narrower, the middle
 *  gives way first and the two share what the column leaves equally, as 思考模式's squares do,
 *  the main board taking an odd pixel.
 *  Without a panel in the column taking a share of its height, the graph goes into the column
 *  under 胜率 and the sub board has the middle to itself. The 停靠栏 an arrangement uses is the
 *  panel column above the status lines, or above the graph where it goes into the column; empty
 *  (no width) without the column. */
export function classicFrame(width: number, height: number, r: LayoutRequest): { panels: Panels; dock: Rect } {
  const least = Math.max(r.cols, r.rows) + 5;
  const column: Slot[] = [];
  if (r.showCaptured) column.push({ id: "captured", h: capturedHeight(height) });
  if (r.showWinrateGraph) column.push({ id: "stat", h: statHeight(height) });
  if (r.showVariationGraph) column.push({ id: "tree" });
  if (r.showListPane) column.push({ id: "table" });
  if (r.showComment) column.push({ id: "comment" });
  if (r.showStatus) column.push({ id: "status", h: statusHeight(width, height, r) });
  const graphInColumn = r.showWinrateGraph && column.every((s) => s.h !== undefined);
  if (graphInColumn) column.splice(column.findIndex((s) => s.id === "stat") + 1, 0, { id: "graph" });
  const columnW = column.length ? panelColumnWidth(height, r) : 0;
  const graphMin = r.showWinrateGraph && !graphInColumn ? graphStripHeight(height) : 0;
  const rest = width - columnW;
  const board = Math.max(least, Math.min(height, Math.max(rest - i(height * 0.4), rest - i(rest / 2))));
  const left = width - board;
  // The middle: the sub board's square as wide as the column leaves it, under the graph.
  const middleW = Math.max(0, column.length ? Math.min(left - columnW, height - graphMin) : left);
  const columnRight = left - middleW;
  const graphH = graphMin ? Math.max(graphMin, height - middleW) : 0;
  const slots = stack(0, 0, columnRight, height, column);
  const at = (id: PanelId) => slots.get(id) ?? NONE;
  const status = at("status");
  const dockBottom = graphInColumn ? at("graph").y : r.showStatus ? status.y : height;
  const panels: Panels = {
    board: inset({ x: left, y: i((height - board) / 2), w: board, h: board }),
    captured: at("captured"),
    stat: at("stat"),
    graph: graphInColumn ? at("graph") : graphMin ? { x: columnRight, y: 0, w: middleW, h: graphH } : NONE,
    comment: at("comment"),
    ponderingY: r.showStatus ? status.y : height,
    tree: at("tree"),
    table: at("table"),
    sub: { x: columnRight, y: graphH, w: middleW, h: height - graphH },
    glass: [],
    shown: {
      captured: r.showCaptured,
      stat: r.showWinrateGraph,
      graph: r.showWinrateGraph,
      comment: r.showComment,
      status: r.showStatus,
      tree: r.showVariationGraph,
      table: r.showListPane,
      sub: true,
    },
    handles: null,
    status: r.showStatus ? status : undefined,
  };
  return { panels, dock: { x: 0, y: 0, w: columnRight, h: dockBottom } };
}

/** 双引擎模式's main panel: the board size and the two boards' rectangles. */
export interface DualPanels {
  size: number;
  left: Rect;
  right: Rect;
}

/** 双引擎模式: the two largest square boards that fit side by side with their status strips
 *  (`strip` high, painted right under each board), centred in the panel CARD_INSET from its
 *  edges and from each other; the primary engine's on the left. */
export function doubleEngineLayout(width: number, height: number, cols: number, rows: number, strip: number): DualPanels {
  const size = Math.max(Math.min(i((width - 3 * CARD_INSET) / 2), height - strip - 2 * CARD_INSET), Math.max(cols, rows) + 5);
  const x = Math.max(0, i((width - 2 * size - CARD_INSET) / 2));
  const y = Math.max(0, i((height - size - strip) / 2));
  return { size, left: { x, y, w: size, h: size }, right: { x: x + size + CARD_INSET, y, w: size, h: size } };
}

/** 思考模式 / 四方图模式's main panel: the in-frame panels plus the left square (`aux`): 思考模式's
 *  raw board, or 四方图模式's four sub boards (`quadrants`, in renderer order 1-4). */
export interface SidePanels extends Panels {
  aux: Rect;
  quadrants: Rect[];
}

/** 四方图模式 and 思考模式 share one geometry: the left square (思考模式's raw board, 四方图模式's four
 *  sub boards) and the main board side by side, equal and top-aligned; the win-rate graph across
 *  under both; and one full-height column on the right of 对局信息 with 胜率, the tree and the list
 *  (else the comment) at the default mode's heights. The column keeps a readable width first and
 *  the squares take the rest; their edges line up with the cards. Without a panel in the column
 *  taking a share of its height, the graph goes to the column's foot; without the column the
 *  squares are centred across the panel, and without the graph down it. No status lines show. */
export function sideLayout(width: number, height: number, r: LayoutRequest): SidePanels {
  return sideFrame(width, height, r).panels;
}

/** sideLayout and the 停靠栏 an arrangement uses: the column right of the squares, above the
 *  graph where it goes to the column's foot; empty (no width) without the column. */
export function sideFrame(width: number, height: number, r: LayoutRequest): { panels: SidePanels; dock: Rect } {
  const least = Math.max(r.cols, r.rows) + 5;
  // The list (setListScrollpane) or else the comment (drawComment) takes the slot under the tree.
  const comment = r.showComment && !r.showListPane;
  const column: Slot[] = [];
  if (r.showCaptured) column.push({ id: "captured", h: capturedHeight(height) }, { id: "stat", h: statHeight(height) });
  if (r.showVariationGraph) column.push({ id: "tree" });
  if (r.showListPane) column.push({ id: "table" });
  else if (comment) column.push({ id: "comment" });
  const graphInColumn = r.showWinrateGraph && column.length > 0 && column.every((s) => s.h !== undefined);
  if (graphInColumn) column.push({ id: "graph" });
  const strip = r.showWinrateGraph && !graphInColumn;
  const columnW = column.length ? panelColumnWidth(height, r) : 0;
  const s = Math.max(least, Math.min(height - (strip ? graphStripHeight(height) : 0), i((width - columnW) / 2)));
  const x = column.length ? 0 : Math.max(0, i((width - 2 * s) / 2));
  const y = strip ? 0 : Math.max(0, i((height - s) / 2));
  const slots = stack(2 * s, 0, width - 2 * s, height, column);
  const at = (id: PanelId) => slots.get(id) ?? NONE;
  const aux = inset({ x, y, w: s, h: s });
  // The four sub boards CARD_INSET apart, filling the square.
  const half = i((aux.w - CARD_INSET) / 2);
  const far = aux.w - half;
  const quadrants = [
    { x: aux.x, y: aux.y, w: half, h: half },
    { x: aux.x + far, y: aux.y, w: half, h: half },
    { x: aux.x, y: aux.y + far, w: half, h: half },
    { x: aux.x + far, y: aux.y + far, w: half, h: half },
  ];
  const table = at("table");
  const panels: SidePanels = {
    board: inset({ x: x + s, y, w: s, h: s }),
    captured: at("captured"),
    stat: at("stat"),
    graph: strip ? { x, y: s, w: 2 * s, h: height - s } : at("graph"),
    comment: at("comment"),
    ponderingY: height,
    tree: at("tree"),
    table,
    sub: NONE,
    glass: [],
    shown: {
      captured: r.showCaptured,
      stat: r.showCaptured,
      graph: r.showWinrateGraph,
      comment,
      status: false,
      tree: r.showVariationGraph,
      table: r.showListPane && table.w >= 10 && table.h >= 5,
      sub: false,
    },
    handles: null,
    aux,
    quadrants,
  };
  const dock = { x: 2 * s, y: 0, w: column.length ? width - 2 * s : 0, h: graphInColumn ? at("graph").y : height };
  return { panels, dock };
}

/** 浮动棋盘模式's main window (LizzieFrame.java:6963-7153): the main board is in its own window;
 *  the frame keeps the captured / statistics panel, the graph and the comment on the left
 *  (`BoardPositionProportion` eighths wide) and the sub board, tree and list on the right, one
 *  frosted container behind them all and the status lines across the bottom, under the left
 *  column and as wide as it while that shows a panel. */
export function floatBoardLayout(width: number, height: number, r: LayoutRequest): Panels {
  const noBasic = !r.showCaptured;
  const noWinrate = !r.showWinrateGraph;
  const noComment = !r.showComment;
  const noVariation = !r.showVariationGraph;
  const noListPane = !r.showListPane;
  const noSubBoard = !r.showSubBoard;
  const eighths = i(width / 8) * r.boardPositionProportion;
  let vh = height;
  const vw = noVariation && noListPane && noSubBoard ? width : eighths;
  let ponderingY = height;
  if (r.showStatus) {
    ponderingY -= statusHeight(width, height, r);
    vh = ponderingY;
  }
  let captured = NONE;
  let stat = NONE;
  if (!noBasic) {
    const stath = noComment && noWinrate ? vh : noComment || noWinrate ? i(vh / 2) : i(vh / 3);
    stat = { x: 0, y: i(stath / 2), w: vw, h: i(stath / 2) };
    captured = { x: 0, y: 0, w: vw, h: i(stath / 2) };
  }
  let graph = NONE;
  if (!noWinrate) {
    if (noComment && noBasic) graph = { x: 0, y: 0, w: vw, h: vh };
    else if (noComment) graph = { x: 0, y: i(vh / 2), w: vw, h: i(vh / 2) };
    else if (noBasic) graph = { x: 0, y: 0, w: vw, h: i(vh / 2) };
    else graph = { x: 0, y: i(vh / 3), w: vw, h: i(vh / 3) };
  }
  let comment = NONE;
  if (!noComment) {
    if (noWinrate && noBasic) comment = { x: 0, y: 0, w: vw, h: vh };
    else if (noWinrate || noBasic) comment = { x: 0, y: i(vh / 2), w: vw, h: i(vh / 2) };
    else comment = { x: 0, y: i((vh * 2) / 3), w: vw, h: i(vh / 3) };
  }
  const rh = height;
  const rw = noBasic && noWinrate && noComment ? width : width - eighths;
  const rx = width - rw;
  let sub = NONE;
  let subLength = 0;
  if (!noSubBoard) {
    subLength = Math.min(rw, i((rh * 3) / 4));
    sub = { x: rx, y: rh - subLength, w: subLength, h: subLength };
  }
  const above = rh - subLength;
  let tree = NONE;
  if (!noVariation) tree = { x: rx, y: 0, w: rw, h: noListPane ? above : i(above / 2) };
  let table = NONE;
  if (!noListPane) table = noVariation ? { x: rx, y: 0, w: rw, h: above } : { x: rx, y: i(above / 2), w: rw, h: i(above / 2) };
  return {
    board: NONE,
    captured,
    stat,
    graph,
    comment,
    ponderingY,
    tree,
    table,
    sub,
    glass: [{ x: 0, y: 0, w: width, h: height }],
    shown: {
      captured: !noBasic,
      stat: !noBasic,
      graph: !noWinrate,
      comment: !noComment,
      status: r.showStatus,
      tree: !noVariation,
      table: !noListPane && table.w >= 10 && table.h >= 5,
      sub: !noSubBoard,
    },
    handles: null,
    status: { x: 0, y: ponderingY, w: noBasic && noWinrate && noComment ? width : vw, h: height - ponderingY },
  };
}

/** The workbench as cards (DESIGN.md 工作台卡片) over the result of any layout above. */
export interface CardLayout {
  /** The cards: each group's bounds inset by CARD_INSET, drawn with CARD_RADIUS corners. */
  cards: Rect[];
  /** 1 px section dividers between neighbouring panels of a card. */
  dividers: Rect[];
  /** The layout with every shown panel clipped to its card, the sub board as the square centred
   *  SUB_CLEAR inside its section, the status strip set and the seams along the clipped panels. */
  panels: Panels;
  /** CSS border-radius of each shown panel but the sub board: the card's radius at the corners it
   *  shares with its card. */
  radii: Partial<Record<PanelId, string>>;
}

export const CARD_INSET = 8;
export const CARD_RADIUS = 10;
/** The clear space around the sub board inside its section. */
export const SUB_CLEAR = 12;

const near = (a: number, b: number) => Math.abs(a - b) <= 1;
const overlapX = (a: Rect, b: Rect) => Math.min(a.x + a.w, b.x + b.w) - Math.max(a.x, b.x);
const overlapY = (a: Rect, b: Rect) => Math.min(a.y + a.h, b.y + b.h) - Math.max(a.y, b.y);

function intersect(a: Rect, b: Rect): Rect {
  const x = Math.max(a.x, b.x);
  const y = Math.max(a.y, b.y);
  return { x, y, w: Math.max(0, Math.min(a.x + a.w, b.x + b.w) - x), h: Math.max(0, Math.min(a.y + a.h, b.y + b.h) - y) };
}

/** The cards of a layout. A card is a run of shown panels that share x and width and touch each
 *  other, joined with the panels the layout puts in one background container (`glass`), and inset
 *  CARD_INSET from their bounds; every panel is clipped to its card. Before grouping, the status
 *  strip takes the width of the panel it continues, and the sub board's section spans the panels
 *  it continues and reaches down to the next panel below it, wherever that overlaps no other
 *  panel. An arrangement places the sub board's section and the status strip itself, so they are
 *  left as they are, and a background container it keeps bounds its card whatever its docks hold.
 *  The layout functions above stay Java's geometry; this is the one place the inset applies. */
export function cardLayout(p: Panels, height: number): CardLayout {
  const raw = (id: PanelId): Rect =>
    id === "status" ? p.status ?? { x: 0, y: p.ponderingY, w: p.board.x, h: height - p.ponderingY } : p[id];
  const slots = new Map<PanelId, Rect>();
  for (const id of Object.keys(p.shown) as PanelId[]) {
    const r = raw(id);
    if (p.shown[id] && r.w > 0 && r.h > 0) slots.set(id, { ...r });
  }
  const others = (id: PanelId) => [...slots].filter(([k]) => k !== id).map(([, r]) => r);
  const sub = slots.get("sub");
  if (sub && !p.arranged) {
    const rest = others("sub");
    const free = (r: Rect) => rest.every((q) => overlapX(q, r) <= 0 || overlapY(q, r) <= 0);
    let touching = rest.filter((q) => near(q.y + q.h, sub.y) && overlapX(q, sub) > 0);
    if (!touching.length) touching = rest.filter((q) => near(sub.y + sub.h, q.y) && overlapX(q, sub) > 0);
    if (touching.length) {
      const left = Math.min(...touching.map((q) => q.x));
      const right = Math.max(...touching.map((q) => q.x + q.w));
      const wide = { ...sub, x: left, w: right - left };
      if (left <= sub.x && right >= sub.x + sub.w && free(wide)) Object.assign(sub, wide);
    }
    const below = rest.filter((q) => overlapX(q, sub) > 0 && q.y >= sub.y + sub.h).map((q) => q.y);
    const tall = { ...sub, h: Math.min(...below) - sub.y };
    if (below.length && free(tall)) Object.assign(sub, tall);
  }
  const status = slots.get("status");
  if (status && !p.arranged) {
    const column = others("status").find((q) => near(q.y + q.h, status.y) && near(q.x, status.x) && q.w < status.w);
    if (column) [status.x, status.w] = [column.x, column.w];
  }

  const ids = [...slots.keys()];
  const root = new Map(ids.map((id) => [id, id]));
  const find = (id: PanelId): PanelId => {
    while (root.get(id) !== id) id = root.get(id)!;
    return id;
  };
  const join = (a: PanelId, b: PanelId) => root.set(find(a), find(b));
  for (const a of ids)
    for (const b of ids) {
      const ra = slots.get(a)!, rb = slots.get(b)!;
      if (a !== b && near(ra.x, rb.x) && near(ra.w, rb.w) && near(ra.y + ra.h, rb.y)) join(a, b);
    }
  const held = p.glass.map((container) =>
    ids.filter((id) => {
      const r = slots.get(id)!;
      const common = intersect(r, container);
      return common.w * common.h * 2 >= r.w * r.h;
    }),
  );
  for (const inside of held) for (const id of inside.slice(1)) join(inside[0], id);
  const groups = new Map<PanelId, PanelId[]>();
  for (const id of ids) groups.set(find(id), [...(groups.get(find(id)) ?? []), id]);
  // 浮动棋盘's container behind the whole window stays one card when a dock is left empty.
  const spans = new Map<PanelId, Rect[]>();
  if (p.arranged) for (const [k, inside] of held.entries()) if (inside.length) spans.set(find(inside[0]), [...(spans.get(find(inside[0])) ?? []), p.glass[k]]);
  const cards: Rect[] = [];
  const cardOf = new Map<PanelId, Rect>();
  for (const [root, members] of groups) {
    const rs = [...members.map((id) => slots.get(id)!), ...(spans.get(root) ?? [])];
    const x = Math.min(...rs.map((r) => r.x));
    const y = Math.min(...rs.map((r) => r.y));
    const w = Math.max(...rs.map((r) => r.x + r.w)) - x - 2 * CARD_INSET;
    const h = Math.max(...rs.map((r) => r.y + r.h)) - y - 2 * CARD_INSET;
    if (w <= 0 || h <= 0) continue;
    const card = { x: x + CARD_INSET, y: y + CARD_INSET, w, h };
    cards.push(card);
    for (const id of members) cardOf.set(id, card);
  }
  const clipped = new Map<PanelId, Rect>();
  for (const [id, r] of slots) {
    const card = cardOf.get(id);
    clipped.set(id, card ? intersect(r, card) : r);
  }
  // Under an arrangement the statistics strip keeps its height wherever 胜率 is in its column: an
  // inset at the card's top comes out of the graph right below it in the same card. (The 胜率条 of
  // 经典, 思考 and 四方图 is a panel of its own, mostly away from the graph.)
  const stat = clipped.get("stat");
  const graph = clipped.get("graph");
  if (p.arranged && stat && graph && cardOf.get("stat") === cardOf.get("graph") && near(p.stat.y + p.stat.h, p.graph.y) && stat.h < p.stat.h) {
    const bottom = graph.y + graph.h;
    const h = Math.min(p.stat.h, bottom - stat.y);
    clipped.set("stat", { ...stat, h });
    clipped.set("graph", { ...graph, y: stat.y + h, h: bottom - stat.y - h });
  }

  const dividers: Rect[] = [];
  for (const a of ids)
    for (const b of ids) {
      if (a === b || !cardOf.has(a) || cardOf.get(a) !== cardOf.get(b)) continue;
      const [sa, sb, ca, cb] = [slots.get(a)!, slots.get(b)!, clipped.get(a)!, clipped.get(b)!];
      if (near(sa.y + sa.h, sb.y) && overlapX(ca, cb) > 0) dividers.push({ x: Math.max(ca.x, cb.x), y: cb.y - 1, w: overlapX(ca, cb), h: 1 });
      if (near(sa.x + sa.w, sb.x) && overlapY(ca, cb) > 0) dividers.push({ x: cb.x - 1, y: Math.max(ca.y, cb.y), w: 1, h: overlapY(ca, cb) });
    }

  const radii: Partial<Record<PanelId, string>> = {};
  for (const [id, r] of clipped) {
    const c = cardOf.get(id);
    if (!c || id === "sub") continue;
    const [left, right] = [near(r.x, c.x), near(r.x + r.w, c.x + c.w)];
    const [top, bottom] = [near(r.y, c.y), near(r.y + r.h, c.y + c.h)];
    const corner = (a: boolean, b: boolean) => (a && b ? `${CARD_RADIUS}px` : "0");
    radii[id] = `${corner(left, top)} ${corner(right, top)} ${corner(right, bottom)} ${corner(left, bottom)}`;
  }

  const pick = (id: PanelId) => clipped.get(id) ?? raw(id);
  const section = clipped.get("sub");
  const size = section ? Math.max(1, Math.min(section.w, section.h) - 2 * SUB_CLEAR) : 0;
  const comment = pick("comment");
  const table = pick("table");
  const seam = (r: Rect | null, along: Rect) => r && { ...r, x: along.x, w: along.w };
  const panels: Panels = {
    ...p,
    captured: pick("captured"),
    stat: pick("stat"),
    graph: pick("graph"),
    comment,
    tree: pick("tree"),
    table,
    sub: section ? { x: section.x + i((section.w - size) / 2), y: section.y + i((section.h - size) / 2), w: size, h: size } : p.sub,
    status: pick("status"),
    handles: p.handles && { ...p.handles, commentTop: seam(p.handles.commentTop, comment), variationList: seam(p.handles.variationList, table) },
  };
  return { cards, dividers, panels, radii };
}

/** Star points of the standard sizes (BoardStylePainter). 15 lines take the 4-4 points and the
 *  centre (BoardStylePainter.standardStarPoints, the Renju board), 20 lines the four 4-4 points
 *  (an even board has no centre point); other sizes have none. */
export function hoshi(cols: number, rows: number): [number, number][] {
  if (cols !== rows) return [];
  const n = cols;
  if (n === 15) return [[3, 3], [11, 3], [7, 7], [3, 11], [11, 11]];
  if (n === 20) return [[3, 3], [16, 3], [3, 16], [16, 16]];
  const pts = n === 19 ? [3, 9, 15] : n === 13 ? [3, 6, 9] : n === 9 ? [2, 4, 6] : [];
  const out: [number, number][] = [];
  for (const a of pts) for (const b of pts) if (!(n === 9 && (a === 4) !== (b === 4))) out.push([a, b]);
  return out;
}

export interface BoardGeom {
  /** Wood rectangle relative to the panel the board was laid out in. */
  x: number;
  y: number;
  size: number;
  margin: number;
  square: number;
  stoneRadius: number;
  /** Larger board dimension; the grid spacing is computed from it. */
  n: number;
  cols: number;
  rows: number;
  /** A board whose rows are spaced apart from its columns (棋盘同步工具's float board,
   *  FloatBoardRenderer.setupSizeParameters): the wood height, the top margin and the row
   *  spacing. Absent, they are `size`, `margin` and `square`. */
  sizeY?: number;
  marginY?: number;
  squareY?: number;
}

function pixelMargins(length: number, n: number, ratio: number): { size: number; margin: number; avail: number } {
  const marginRatio = (ratio / n) * 19.0;
  let size = length + 1;
  let margin: number;
  let avail: number;
  do {
    size--;
    margin = i(marginRatio * size);
    avail = size - 2 * margin;
  } while ((avail - 1) % (n - 1) !== 0);
  return { size, margin, avail };
}

/** BoardRenderer.isBigMargin (BoardRenderer.java:3653-3665): coordinates, names under the board, or
 *  the pure network's line take the 0.055 margin, otherwise 0.03 (calculatePixelMargins). Shown
 *  coordinates at `labelScale` times their usual size widen the 0.055 margin by 60% of their
 *  growth (CoordinateLabels.margin): 1.24 times at 140%, 1.6 times at 200%. */
export function mainMarginRatio(bigMargin: boolean, labelScale = 1): number {
  return bigMargin ? 0.055 * (1 + (labelScale - 1) * 0.6) : 0.03;
}

/** The sub board's margin (SubBoardRenderer.calculatePixelMargins). */
export const SUB_MARGIN_RATIO = 0.035;

/** Board geometry for a margin ratio (main board `mainMarginRatio`, sub board `SUB_MARGIN_RATIO`).
 *  Rectangular boards use the spacing of their larger dimension. */
export function boardGeom(r: Rect, cols: number, rows: number, ratio: number): BoardGeom {
  const n = Math.max(cols, rows);
  const { size, margin, avail } = pixelMargins(Math.min(r.w, r.h), n, ratio);
  const square = i((avail - 1) / (n - 1));
  const stoneRadius = square < 4 ? 1 : i(square / 2) - 1;
  return { x: r.x + i((r.w - size) / 2), y: r.y + i((r.h - size) / 2), size, margin, square, stoneRadius, n, cols, rows };
}

/** BoardRenderer.convertScreenToCoordinatesForSelect: the intersections inside the rectangle between
 *  two corners, given relative to the panel `geo` was laid out in. The corners are clamped to the
 *  grid (or just before it); the result runs from the intersection after the low corner to the
 *  high one, and is null when both corners are in the same column or row of squares. */
export function selectRange(geo: BoardGeom, x1: number, y1: number, x2: number, y2: number): { from: Point; to: Point } | null {
  const span = (a: number, b: number, origin: number, n: number) => {
    const clamp = (c: number) => Math.min(Math.max(c - origin, -1), geo.square * (n - 1));
    const lo = clamp(Math.min(a, b));
    const hi = clamp(Math.max(a, b));
    if (Math.floor(lo / geo.square) === Math.floor(hi / geo.square)) return null;
    return [Math.floor((lo + geo.square) / geo.square), Math.floor(hi / geo.square)] as const;
  };
  const xs = span(x1, x2, geo.x + geo.margin, geo.cols);
  const ys = span(y1, y2, geo.y + geo.margin, geo.rows);
  if (!xs || !ys || xs[0] > xs[1] || ys[0] > ys[1]) return null;
  return { from: { x: xs[0], y: ys[0] }, to: { x: xs[1], y: ys[1] } };
}

/** WinrateGraph.java:585-678,2755-2761: the plot width and height inside the graph panel and its
 *  move slots for `moves` (the larger of the main trunk's and the current line's last move number
 *  minus one), at least 50. Shared by painting and graph hit testing. */
export function graphGeom(width: number, height: number, moves: number) {
  return { width: i((width - 6) * 0.98), height: height - 4, slots: Math.max(50, moves) };
}
