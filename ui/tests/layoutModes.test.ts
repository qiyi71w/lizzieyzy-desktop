// The layout modes' geometry (ui/src/workbench/layout.ts): 经典, 思考 / 四方图 and 双引擎模式 fill the
// workbench with their boards and cards, edges lined up and no wallpaper strip left over, and the
// panels keep the default mode's heights so their text is drawn at its size.
// Run with `npm test` (Node 22.18 or later runs the TypeScript directly).
import assert from "node:assert/strict";
import { test } from "node:test";
import { CARD_INSET, boardGeom, cardLayout, doubleEngineLayout, mainMarginRatio, sideLayout, workbenchLayout, type LayoutRequest, type Rect } from "../src/workbench/layout.ts";
import { workbenchGeometry } from "../src/workbench/geometry.ts";
import type { PanelArrangement } from "../src/contract/generated.ts";
import { MIN_HEIGHT, moveDivider } from "../src/workbench/arrangement.ts";

/** Workbench sizes of a 1500x900 and a 1920x1080 window, and a narrower and a taller one. */
const SIZES: [number, number][] = [[1500, 746], [1920, 926], [1240, 746], [1500, 1000]];

const BASE: LayoutRequest = {
  cols: 19,
  rows: 19,
  showComment: true,
  showSubBoard: true,
  showVariationGraph: true,
  showListPane: true,
  showStatus: true,
  showCaptured: true,
  showWinrateGraph: true,
  largeSubBoard: false,
  largeWinrateGraph: false,
  boardPositionProportion: 4,
  leftoverLeftShare: null,
  commentHeightShare: null,
  variationGraphShare: null,
  listLeastWidth: 0,
  statusLine: 20,
};
/** The panels each format's initial definition turns on (Rust Format::initial); 经典 hides the status. */
const SIDE: LayoutRequest = { ...BASE, showComment: false };
const CLASSIC: LayoutRequest = { ...BASE, showVariationGraph: false, showComment: false, showStatus: false, largeSubBoard: true };

const right = (r: Rect) => r.x + r.w;
const bottom = (r: Rect) => r.y + r.h;
const GAP = 2 * CARD_INSET;

test("思考 / 四方图: the squares are equal and top-aligned, the column and the graph meet their edges", () => {
  for (const [W, H] of SIZES) {
    const p = sideLayout(W, H, SIDE);
    const { cards } = cardLayout(p, H);
    assert.equal(cards.length, 2, `${W}x${H}: the column and the graph are one card each`);
    const column = cards.find((c) => c.x > p.board.x)!;
    const graph = cards.find((c) => c !== column)!;
    assert.deepEqual([p.aux.y, p.aux.w, p.aux.h], [p.board.y, p.board.w, p.board.h], `${W}x${H}: squares equal and level`);
    // Top and bottom: the squares and the column start at the card inset; the graph and the column
    // end at it.
    assert.deepEqual([p.aux.y, column.y, bottom(column), bottom(graph)], [CARD_INSET, CARD_INSET, H - CARD_INSET, H - CARD_INSET], `${W}x${H}: tops and bottoms`);
    // Across: the left square, the board and the column card GAP apart, the column at the edge;
    // the graph as wide as the two squares.
    assert.deepEqual([p.aux.x, p.board.x - right(p.aux), column.x - right(p.board), right(column)], [CARD_INSET, GAP, GAP, W - CARD_INSET], `${W}x${H}: across`);
    assert.deepEqual([graph.x, right(graph), graph.y - bottom(p.board)], [p.aux.x, right(p.board), GAP], `${W}x${H}: the graph under both squares`);
    // The four sub boards fill the left square, CARD_INSET apart (a pixel more when it is odd).
    const [q0, q1, q2, q3] = p.quadrants;
    assert.deepEqual([q0.x, q0.y, right(q1), bottom(q3)], [p.aux.x, p.aux.y, right(p.aux), bottom(p.aux)], `${W}x${H}: quadrants`);
    for (const gap of [q1.x - right(q0), q2.y - bottom(q0)]) assert.ok(gap === CARD_INSET || gap === CARD_INSET + 1, `${W}x${H}: quadrant gap ${gap}`);
  }
});

test("经典: the panel column at the left, the graph over the sub board beside the full-height board", () => {
  for (const [W, H] of SIZES) {
    const p = workbenchLayout(W, H, CLASSIC);
    const { cards, panels } = cardLayout(p, H);
    assert.equal(cards.length, 2, `${W}x${H}: the column, and the graph with the sub board`);
    const [column, middle] = [...cards].sort((a, b) => a.x - b.x);
    for (const c of cards) assert.deepEqual([c.y, bottom(c)], [CARD_INSET, H - CARD_INSET], `${W}x${H}: cards top to bottom`);
    assert.deepEqual([column.x, middle.x - right(column), p.board.x - right(middle)], [CARD_INSET, GAP, GAP], `${W}x${H}: across`);
    assert.ok(right(p.board) === W - CARD_INSET || p.board.h === H - GAP, `${W}x${H}: the board reaches the right edge or the full height`);
    assert.ok(panels.graph.y < panels.sub.y && right(panels.sub) <= right(middle), `${W}x${H}: the graph above the sub board in the middle card`);
    for (const id of ["captured", "stat", "table"] as const) assert.ok(panels[id].x === column.x && panels.shown[id], `${W}x${H}: ${id} in the column`);
  }
});

test("经典 in a narrow workbench: the main board stays playable, no smaller than 思考's nor narrower than the graph", () => {
  // Workbenches of the smallest window (520x400, with and without the toolbar on one row), of
  // 浮动双棋盘's narrowest window, one pixel wider (an odd width beside the column) and wider.
  for (const [W, H] of [[520, 250], [520, 368], [520, 613], [521, 613], [600, 613], [700, 613]] as const) {
    const p = workbenchLayout(W, H, CLASSIC);
    const geo = boardGeom(p.board, 19, 19, mainMarginRatio(false));
    assert.ok(geo.square > 0, `${W}x${H}: the main board's grid spacing ${geo.square}`);
    const side = sideLayout(W, H, SIDE).board.w;
    assert.ok(p.board.w >= side, `${W}x${H}: the main board ${p.board.w} against 思考's ${side}`);
    const graph = cardLayout(p, H).panels.graph.w;
    assert.ok(p.board.w >= graph, `${W}x${H}: the main board ${p.board.w} against the graph's ${graph}`);
  }
  // Wide workbenches keep their geometry.
  const rects = (W: number, H: number) => {
    const p = workbenchLayout(W, H, CLASSIC);
    return Object.fromEntries((["board", "captured", "stat", "table", "graph", "sub"] as const).map((id) => [id, [p[id].x, p[id].y, p[id].w, p[id].h]]));
  };
  assert.deepEqual(rects(1500, 746), { board: [762, 8, 730, 730], captured: [0, 0, 298, 93], stat: [0, 93, 298, 74], table: [0, 167, 298, 579], graph: [298, 0, 456, 290], sub: [298, 290, 456, 456] });
  assert.deepEqual(rects(1920, 926), { board: [1002, 8, 910, 910], captured: [0, 0, 370, 115], stat: [0, 115, 370, 92], table: [0, 207, 370, 719], graph: [370, 0, 624, 302], sub: [370, 302, 624, 624] });
});

test("经典 and 思考 / 四方图 keep the default mode's 对局信息 and 胜率 heights", () => {
  for (const [W, H] of SIZES) {
    const normal = workbenchLayout(W, H, BASE);
    for (const p of [workbenchLayout(W, H, CLASSIC), sideLayout(W, H, SIDE)]) {
      assert.equal(p.captured.h, normal.captured.h - normal.board.y, `${W}x${H}: 对局信息`);
      assert.equal(p.stat.h, normal.stat.h, `${W}x${H}: 胜率`);
    }
  }
});

test("双引擎: the two boards are centred, CARD_INSET apart, with room for the strips under them", () => {
  const strip = 22;
  for (const [W, H] of SIZES) {
    const d = doubleEngineLayout(W, H, 19, 19, strip);
    const [left, end] = [d.left.x, right(d.right)];
    assert.equal(d.right.x - right(d.left), CARD_INSET, `${W}x${H}: between`);
    assert.ok(Math.abs(left - (W - end)) <= 1 && left >= CARD_INSET, `${W}x${H}: centred across`);
    assert.ok(bottom(d.left) + strip <= H - CARD_INSET + 1 && Math.abs(d.left.y - (H - bottom(d.left) - strip)) <= 1, `${W}x${H}: centred down with the strips`);
    // The boards are as large as the panel allows: one of the two directions is tight.
    assert.ok(left <= CARD_INSET + 1 || d.left.y <= CARD_INSET + 1, `${W}x${H}: the largest squares`);
  }
});

test("a column without a panel taking the rest of its height has the graph at its foot, filled", () => {
  const H = 746;
  for (const p of [sideLayout(1500, H, { ...SIDE, showVariationGraph: false, showListPane: false }), workbenchLayout(1500, H, { ...CLASSIC, showListPane: false })]) {
    assert.equal(bottom(p.graph), H, "the graph reaches the bottom");
    assert.equal(p.graph.x, p.stat.x, "the graph is in the column");
  }
});

test("the panel column keeps room for the list's whole columns, up to 380 px", () => {
  for (const [W, H] of SIZES) {
    const layouts = [(least: number) => workbenchLayout(W, H, { ...CLASSIC, listLeastWidth: least }), (least: number) => sideLayout(W, H, { ...SIDE, listLeastWidth: least })];
    for (const layout of layouts) {
      // 思考 / 四方图's column also takes what the squares leave when the height limits them.
      const plain = cardLayout(layout(0), H).panels.table.w;
      for (const least of [plain - 40, plain + 40, 500]) {
        const { cards, panels } = cardLayout(layout(least), H);
        const column = cards.find((c) => c.x === panels.table.x)!;
        assert.equal(panels.table.w, Math.max(plain, Math.min(380 - GAP, least)), `${W}x${H}, list ${least}: the list's width`);
        // The column stays at its edge of the workbench.
        assert.ok(column.x === CARD_INSET || right(column) === W - CARD_INSET, `${W}x${H}, list ${least}: the column at an edge`);
      }
    }
    // Without the list shown its width asks for nothing.
    const hidden = { ...CLASSIC, showListPane: false, listLeastWidth: 500 };
    assert.equal(workbenchLayout(W, H, hidden).captured.w, workbenchLayout(W, H, { ...hidden, listLeastWidth: 0 }).captured.w, `${W}x${H}: no list`);
  }
});

/** Every panel beside the board in two columns, as a user might arrange them. */
const TWO_COLUMNS: PanelArrangement = {
  left: [{ panel: "Winrate", weight: 1 }, { panel: "Captured", weight: 0.6 }, { panel: "CandidateList", weight: 1 }, { panel: "SubBoard", weight: 1.4 }],
  right: [{ panel: "VariationGraph", weight: 1 }, { panel: "Comment", weight: 1 }],
};
const geometry = (format: Parameters<typeof workbenchGeometry>[0]["format"], request: LayoutRequest, arrangement: PanelArrangement | null) =>
  workbenchGeometry({ width: 1500, height: 746, request, format, arrangement, dualStrip: 22 });

test("the geometry entry lays a format out as it is without an arrangement", () => {
  const g = geometry("Default", BASE, null);
  assert.deepEqual(g.panels, cardLayout(workbenchLayout(1500, 746, BASE), 746).panels);
  assert.deepEqual([g.applied, g.fallback], [null, null]);
  const classic = geometry("Classic", CLASSIC, null);
  assert.deepEqual(classic.panels, cardLayout(workbenchLayout(1500, 746, CLASSIC), 746).panels);
  const side = geometry("Thinking", SIDE, null);
  assert.deepEqual(side.panels, cardLayout(sideLayout(1500, 746, SIDE), 746).panels);
  assert.deepEqual(side.side, sideLayout(1500, 746, SIDE));
});

test("the geometry entry applies an arrangement where it fits, and reports why it does not", () => {
  const arranged = geometry("Default", BASE, TWO_COLUMNS);
  assert.deepEqual([arranged.applied, arranged.fallback], [TWO_COLUMNS, null]);
  assert.ok(arranged.panels.graph.x < arranged.panels.board.x && arranged.panels.comment.x > arranged.panels.board.x, "the graph left of the board, the comment right of it");
  assert.notDeepEqual(arranged.panels, geometry("Default", BASE, null).panels);
  // 放大小棋盘 shows the format as it is.
  const enlarged = geometry("Default", { ...BASE, largeSubBoard: true }, TWO_COLUMNS);
  assert.deepEqual([enlarged.applied, enlarged.fallback], [null, "enlarged"]);
  assert.deepEqual(enlarged.panels, geometry("Default", { ...BASE, largeSubBoard: true }, null).panels);
  // An arrangement of another format's panels keeps the format's own rectangles.
  const classic = geometry("Classic", CLASSIC, TWO_COLUMNS);
  assert.deepEqual([classic.applied, classic.fallback], [null, "mode"]);
  assert.deepEqual(classic.panels, geometry("Classic", CLASSIC, null).panels);
});

test("the geometry entry's 双引擎 is its two boards, without cards", () => {
  const g = geometry("DoubleEngine", BASE, null);
  const d = doubleEngineLayout(1500, 746, 19, 19, 22);
  assert.equal(g.cards, null);
  assert.deepEqual([g.dual, g.panels.board], [d, d.left]);
});

// ---- arrangements of 经典, 思考, 四方图 and 浮动棋盘

const entry = (panel: string, weight: number) => ({ panel, weight }) as PanelArrangement["left"][number];
const ARRANGED = ["captured", "stat", "comment", "tree", "table"] as const;
/** The rectangle of each panel an arrangement of 经典 / 思考 / 四方图 places (the 胜率条 is `stat`). */
const placed = (p: { [K in (typeof ARRANGED)[number]]: Rect }, shown: Record<string, boolean>) =>
  ARRANGED.filter((id) => shown[id]).map((id) => [id, p[id]] as const);
const inside = (r: Rect, dock: Rect) => r.x >= dock.x && r.y >= dock.y && right(r) <= right(dock) && bottom(r) <= bottom(dock);
/** What an arrangement keeps where the format has it. */
const fixed = (p: { board: Rect; graph: Rect; sub: Rect; status?: Rect }) => ({ board: p.board, graph: p.graph, sub: p.sub, status: p.status ?? null });

test("经典: an arrangement of the left column moves only its panels; the middle and the main board stay", () => {
  const request = { ...CLASSIC, showComment: true, showVariationGraph: true, showStatus: true };
  const a: PanelArrangement = { left: [entry("Comment", 1.5), entry("WinrateBar", 0.6), entry("CandidateList", 2), entry("Captured", 1), entry("VariationGraph", 1)], right: [] };
  for (const [W, H] of SIZES) {
    const own = workbenchGeometry({ width: W, height: H, request, format: "Classic", arrangement: null, dualStrip: 22 });
    const g = workbenchGeometry({ width: W, height: H, request, format: "Classic", arrangement: a, dualStrip: 22 });
    assert.deepEqual([g.applied, g.fallback], [a, null], `${W}x${H}: applies`);
    // The 停靠栏: the panel column left of the middle, above the status lines.
    const dock = { x: 0, y: 0, w: own.layout.sub.x, h: own.layout.status!.y };
    const rects = placed(g.layout, g.layout.shown);
    assert.equal(rects.length, 5, `${W}x${H}: every panel shown`);
    for (const [id, r] of rects) assert.ok(inside(r, dock), `${W}x${H}: ${id} ${JSON.stringify(r)} in the column ${JSON.stringify(dock)}`);
    for (const [id, r] of placed(g.panels, g.panels.shown)) assert.ok(inside(r, dock), `${W}x${H}: ${id} as drawn in the column`);
    // In the arrangement's order, top to bottom.
    assert.deepEqual([...rects].sort((p, q) => p[1].y - q[1].y).map(([id]) => id), ["comment", "stat", "table", "captured", "tree"], `${W}x${H}: order`);
    assert.deepEqual(fixed(g.layout), fixed(own.layout), `${W}x${H}: middle, board and status lines`);
    assert.deepEqual(fixed(g.panels), fixed(own.panels), `${W}x${H}: as drawn`);
  }
  // Without its large sub board 经典 shows as Java lays it out, the arrangement kept for later.
  const small = { ...request, largeSubBoard: false };
  const off = geometry("Classic", small, a);
  assert.deepEqual([off.applied, off.fallback], [null, "mode"]);
  assert.deepEqual(off.panels, geometry("Classic", small, null).panels);
  // 放大胜率图 does not stop it while the large sub board shows; a portrait window does.
  assert.equal(geometry("Classic", { ...request, largeWinrateGraph: true }, a).fallback, null);
  assert.equal(workbenchGeometry({ width: 700, height: 900, request, format: "Classic", arrangement: a, dualStrip: 22 }).fallback, "portrait");
});

for (const format of ["Thinking", "FourSub"] as const) {
  test(`${format}: an arrangement of the right column shows the comment with the list; the squares and the graph stay`, () => {
    const request = { ...SIDE, showComment: true };
    const a: PanelArrangement = { left: [], right: [entry("CandidateList", 1), entry("WinrateBar", 0.4), entry("Comment", 1), entry("VariationGraph", 0.8), entry("Captured", 0.5)] };
    for (const [W, H] of SIZES) {
      const own = workbenchGeometry({ width: W, height: H, request, format, arrangement: null, dualStrip: 22 });
      const g = workbenchGeometry({ width: W, height: H, request, format, arrangement: a, dualStrip: 22 });
      assert.deepEqual([g.applied, g.fallback], [a, null], `${W}x${H}: applies`);
      // The format alone hides the comment beside the list; the arrangement shows both.
      assert.deepEqual([own.panels.shown.comment, g.panels.shown.comment, g.panels.shown.table], [false, true, true], `${W}x${H}: comment and list`);
      // The 停靠栏: the column right of the squares, the whole height.
      const column = own.layout.table;
      const dock = { x: column.x, y: 0, w: W - column.x, h: H };
      const rects = placed(g.layout, g.layout.shown);
      assert.equal(rects.length, 5, `${W}x${H}: every panel shown`);
      for (const [id, r] of rects) assert.ok(inside(r, dock), `${W}x${H}: ${id} in the column`);
      for (const [id, r] of placed(g.panels, g.panels.shown)) assert.ok(inside(r, dock), `${W}x${H}: ${id} as drawn in the column`);
      assert.deepEqual([...rects].sort((p, q) => p[1].y - q[1].y).map(([id]) => id), ["table", "stat", "comment", "tree", "captured"], `${W}x${H}: order`);
      assert.deepEqual(fixed(g.panels), fixed(own.panels), `${W}x${H}: board and graph strip`);
      assert.deepEqual(g.side, own.side, `${W}x${H}: the left square`);
    }
    // 放大胜率图 shows the format as it is; 放大小棋盘 (思考's own) changes nothing here.
    const enlarged = geometry(format, { ...request, largeWinrateGraph: true }, a);
    assert.deepEqual([enlarged.applied, enlarged.fallback], [null, "enlarged"]);
    assert.deepEqual(enlarged.panels, geometry(format, { ...request, largeWinrateGraph: true }, null).panels);
    assert.equal(geometry(format, { ...request, largeSubBoard: !request.largeSubBoard }, a).fallback, null);
    assert.equal(workbenchGeometry({ width: 700, height: 900, request, format, arrangement: a, dualStrip: 22 }).fallback, "portrait");
  });
}

test("浮动棋盘: two columns as wide as 主棋盘/界面位置偏移 says, above the status strip; a column may be empty", () => {
  const request = { ...BASE, showSubBoard: true };
  const a: PanelArrangement = {
    left: [entry("SubBoard", 1), entry("Comment", 1), entry("CandidateList", 1)],
    right: [entry("Captured", 0.5), entry("Winrate", 1.5), entry("VariationGraph", 1)],
  };
  // 浮动棋盘's window is portrait: its main window has no board, so that does not stop it.
  for (const [W, H] of [[520, 613], [900, 700], [1500, 746]] as const) {
    for (const position of [3, 4, 5]) {
      const r = { ...request, boardPositionProportion: position };
      const own = workbenchGeometry({ width: W, height: H, request: r, format: "FloatBoard", arrangement: null, dualStrip: 22 });
      const g = workbenchGeometry({ width: W, height: H, request: r, format: "FloatBoard", arrangement: a, dualStrip: 22 });
      assert.deepEqual([g.applied, g.fallback], [a, null], `${W}x${H} at ${position}: applies`);
      const split = Math.trunc(W / 8) * position;
      const top = own.layout.ponderingY;
      const docks = { left: { x: 0, y: 0, w: split, h: top }, right: { x: split, y: 0, w: W - split, h: H } };
      const L = g.layout;
      for (const [id, side] of [["sub", "left"], ["comment", "left"], ["table", "left"], ["captured", "right"], ["stat", "right"], ["graph", "right"], ["tree", "right"]] as const) {
        assert.ok(inside(L[id], docks[side]), `${W}x${H} at ${position}: ${id} ${JSON.stringify(L[id])} in the ${side} column`);
        assert.ok(inside(g.panels[id], docks[side]), `${W}x${H} at ${position}: ${id} as drawn in the ${side} column`);
      }
      assert.deepEqual(L.status, own.layout.status, `${W}x${H} at ${position}: the status strip stays`);
      // As in Java the left column ends at the status strip and the right one at the foot.
      assert.deepEqual([bottom(L.table), bottom(L.tree)], [top, H], `${W}x${H} at ${position}: the columns' feet`);
    }
  }
  // A column dragged empty stays, its width kept.
  const empty: PanelArrangement = { left: [], right: [...a.right, ...a.left] };
  const g = workbenchGeometry({ width: 1500, height: 900, request: { ...request, boardPositionProportion: 4 }, format: "FloatBoard", arrangement: empty, dualStrip: 22 });
  assert.deepEqual([g.applied, g.fallback], [empty, null]);
  assert.ok(g.layout.captured.x === 748 && right(g.layout.captured) === 1500, "the right column keeps its half");
  // 放大小棋盘 shows the format as it is.
  assert.equal(workbenchGeometry({ width: 520, height: 613, request: { ...request, largeSubBoard: true }, format: "FloatBoard", arrangement: a, dualStrip: 22 }).fallback, "enlarged");
});

test("浮动棋盘: the status strip as drawn stays the format's own whatever the arrangement, and no panel covers it", () => {
  const java: PanelArrangement = {
    left: [entry("Captured", 1), entry("Winrate", 1), entry("Comment", 1)],
    right: [entry("VariationGraph", 1), entry("CandidateList", 1), entry("SubBoard", 1)],
  };
  const arrangements: [string, PanelArrangement][] = [
    ["Java's order", java],
    ["crossed", { left: [entry("SubBoard", 1), entry("Comment", 1), entry("CandidateList", 1)], right: [entry("Captured", 0.5), entry("Winrate", 1.5), entry("VariationGraph", 1)] }],
    ["left empty", { left: [], right: [...java.left, ...java.right] }],
    ["right empty", { left: [...java.left, ...java.right], right: [] }],
    ["one left", { left: [entry("Comment", 1)], right: [entry("Captured", 1), entry("Winrate", 1), ...java.right] }],
  ];
  const requests: [string, LayoutRequest][] = [
    ["all shown", BASE],
    ["nothing the format puts at the right", { ...BASE, showSubBoard: false, showVariationGraph: false, showListPane: false }],
    ["nothing the format puts at the left", { ...BASE, showCaptured: false, showWinrateGraph: false, showComment: false }],
  ];
  const overlaps = (a: Rect, b: Rect) => Math.min(right(a), right(b)) > Math.max(a.x, b.x) && Math.min(bottom(a), bottom(b)) > Math.max(a.y, b.y);
  let applied = 0;
  for (const [W, H] of [[1500, 746], [1500, 900], [900, 700]] as const) {
    for (const [what, request] of requests) {
      const own = workbenchGeometry({ width: W, height: H, request, format: "FloatBoard", arrangement: null, dualStrip: 22 }).panels.status!;
      for (const [how, a] of arrangements) {
        const g = workbenchGeometry({ width: W, height: H, request, format: "FloatBoard", arrangement: a, dualStrip: 22 });
        if (g.fallback) continue;
        applied++;
        const at = `${W}x${H}, ${what}, ${how}`;
        assert.deepEqual(g.panels.status, own, `${at}: the status strip as drawn`);
        for (const id of ["captured", "stat", "graph", "comment", "tree", "table", "sub"] as const)
          if (g.panels.shown[id]) assert.ok(!overlaps(g.panels[id], own), `${at}: ${id} ${JSON.stringify(g.panels[id])} clear of the status ${JSON.stringify(own)}`);
      }
    }
  }
  assert.ok(applied >= 20, `${applied} arrangements applied`);
});

test("双引擎 takes no arrangement", () => {
  const a: PanelArrangement = { left: [], right: [] };
  for (const arrangement of [a, TWO_COLUMNS]) {
    const g = geometry("DoubleEngine", BASE, arrangement);
    assert.deepEqual([g.applied, g.fallback], [null, "mode"]);
    assert.deepEqual(g.panels, geometry("DoubleEngine", BASE, null).panels);
  }
});

test("a divider stopped at a panel's minimum leaves the column's other dividers free", () => {
  // The comment is hidden (SIDE): the column shows four panels.
  const a: PanelArrangement = { left: [], right: [entry("Captured", 88), entry("VariationGraph", 275), entry("CandidateList", 275), entry("WinrateBar", 70), entry("Comment", 275)] };
  assert.deepEqual(geometry("Thinking", SIDE, a).applied, a);
  const [W, H] = [1500, 746];
  const low = moveDivider(W, H, SIDE, "Thinking", a, "CandidateList", 10_000);
  const bar = geometry("Thinking", SIDE, low).layout.stat;
  assert.equal(bar.h, MIN_HEIGHT.WinrateBar, "the 胜率条 at its minimum");
  const up = moveDivider(W, H, SIDE, "Thinking", low, "VariationGraph", 0);
  assert.notDeepEqual(up, low, "the divider above still moves");
  assert.equal(geometry("Thinking", SIDE, up).layout.tree.h, MIN_HEIGHT.VariationGraph);
});
