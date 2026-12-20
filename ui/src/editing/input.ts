// Board mouse and record-editing keys (Input.java mousePressed / mouseReleased / mouseDragged /
// mouseMoved and keyPressed, LizzieFrame onClicked / onClickedRight / openRightClickMenu /
// DraggedReleased). Every document change goes through the Edit command or a catalog entry.
import { run, state, unavailable } from "../app";
import { regionMenuEntries, selecting, selectionClicked, selectionDragged, selectionPressed, selectionReleased, studySelectionDragged, studyToolLit } from "../analysis/region";
import { undo } from "../analysis/table";
import { COMMANDS, setDisplay } from "../commands";
import type { Point, Stone } from "../contract/generated";
import { t } from "../i18n";
import { commitComment } from "./comment";
import { contextMenuShowing, openContextMenu, type ContextEntry, type ContextItem } from "./contextMenu";
import { deleteWithPrompt, edit, editing } from "./state";
import { humanSlGameActive } from "../humansl/state";
import { priorityMenuEntries } from "../engine/customPda";
import { pressStone } from "../display/clickReview";
import { trialDismissal } from "../tsumego/floating";

/** What the workbench knows about the board panel. */
export interface BoardHost {
  /** The intersection under a client point, or null off the grid. */
  pointAt(clientX: number, clientY: number): Point | null;
  /** Whether a client point is on the players' names under the main board as last drawn
   *  (BoardRenderer.isOnPlayerName). */
  onNames(clientX: number, clientY: number): boolean;
  /** Client-space centre and stone radius of an intersection. */
  stoneAt(point: Point): { x: number; y: number; r: number } | null;
  /** Moves of the suggestion variation previewed on the main board as shown (BoardRenderer
   *  hasSelectedVariation), null for a pass, or null when none is shown. 加入变化, the middle
   *  click and `,` keep the passes so each later move keeps its colour. */
  previewMoves(): (Point | null)[] | null;
  /** A suggestion clicked in the candidate table is cleared by a right click
   *  (openRightClickMenu `clickOrder != -1`); true when there was one. */
  clearTableSelection(): boolean;
  /** The intersections strictly inside the client rectangle between two corners on the board the
   *  first corner is on (convertScreenToCoordinatesForSelect), or null when it holds none. */
  selectRange(x1: number, y1: number, x2: number, y2: number): { from: Point; to: Point } | null;
}

function command(id: string): void {
  const entry = COMMANDS[id];
  if (entry) entry.run();
  else unavailable();
}

function stoneOn(point: Point): Stone | null {
  const v = state.view;
  if (!v) return null;
  return v.position.stones[point.y * v.document.size.width + point.x] ?? null;
}

// ------------------------------------------------------------------ moving a stone

/** A stone being moved: pressed with 启用拖动棋子 (Input.Draggedmode, follows the drag and ends
 *  on release) or picked from 移动 (Input.tempDrag, follows the pointer and ends on the next
 *  press). `at` is the document, revision and node it was taken from: once any of them changes
 *  (another document, an edit, navigation) the release moves nothing. */
let moving: { from: Point; color: Stone; picked: boolean; at: string } | null = null;
let ghost: HTMLImageElement | null = null;
let host: BoardHost;

/** DraggedDragged: the moved stone is drawn on the intersection under the pointer. */
function showGhost(clientX: number, clientY: number): void {
  if (!moving) return;
  const point = host.pointAt(clientX, clientY);
  const at = point && host.stoneAt(point);
  if (!at) return;
  if (!ghost) {
    ghost = document.createElement("img");
    ghost.className = "move-stone-ghost";
    ghost.alt = "";
    document.body.append(ghost);
  }
  const src = `/assets/${moving.color === "Black" ? "black0.png" : "white0.png"}`;
  if (ghost.getAttribute("src") !== src) ghost.src = src;
  ghost.style.left = `${at.x - at.r}px`;
  ghost.style.top = `${at.y - at.r}px`;
  ghost.style.width = ghost.style.height = `${at.r * 2 + 1}px`;
}

/** DraggedReleased (LizzieFrame.java:11710): onto another empty intersection the stone moves;
 *  the same point, an occupied one or off the board leaves the record unchanged. */
function finishMove(point: Point | null): void {
  const m = moving;
  moving = null;
  ghost?.remove();
  ghost = null;
  if (!m || !point || m.at !== positionKey() || (point.x === m.from.x && point.y === m.from.y) || stoneOn(point)) return;
  void edit({ op: "EditStone", point: m.from, change: { kind: "MoveTo", point } });
}

function positionKey(): string {
  const v = state.view;
  return v ? `${v.document.id}:${v.document.revision}:${v.position.node}` : "";
}

function startPick(point: Point): void {
  const color = stoneOn(point);
  if (color) moving = { from: point, color, picked: true, at: positionKey() };
}

// ------------------------------------------------------------------ context menus

/** undoForRightClick: during a game a move pair is taken back (悔棋), else Input.undo (a shown
 *  variation steps back first). */
function previousMove(): ContextItem {
  const game = !!state.view?.game;
  return {
    key: "RightClickMenu.previousMove",
    label: game ? t("RightClickMenu.regretOne") : t("RightClickMenu.previousMove"),
    icon: "back",
    run: game ? () => void run({ type: "Game", op: { type: "Regret" } }) : () => undo(1),
  };
}

/** RightClickMenu (empty intersection), Java order with its visibility outside engine games.
 *  During a game the region, tracking, 优先分析, 查找 and 添加 items are hidden
 *  (RightClickMenu.java:124-141) and 分析模式 hides 加入变化 (106-107). */
function pointMenu(point: Point): ContextEntry[] {
  const v = state.view!;
  const preview = host.previewMoves();
  const entries: ContextEntry[] = v.game
    ? [previousMove()]
    : [
      ...regionMenuEntries(point),
      "sep",
      ...priorityMenuEntries(point),
      previousMove(),
      { key: "RightClickMenu.findMove", label: t("RightClickMenu.findMove"), icon: "search", run: () => void edit({ op: "FindMove", point, any_branch: true }) },
      { key: "RightClickMenu.addblack", label: t("RightClickMenu.addblack"), icon: "stone-black", run: () => void edit({ op: "Insert", point, color: "Black" }) },
      { key: "RightClickMenu.addwhite", label: t("RightClickMenu.addwhite"), icon: "stone-white", run: () => void edit({ op: "Insert", point, color: "White" }) },
    ];
  if (v.editing.can_redo) entries.push({ key: "RightClickMenu.reedit", label: t("RightClickMenu.reedit"), icon: "forward", run: () => void edit({ op: "RedoEdit" }) });
  if (v.editing.can_undo) entries.push({ key: "RightClickMenu.cleanupedit", label: t("RightClickMenu.cleanupedit"), icon: "back", run: () => void edit({ op: "UndoEdit" }) });
  if (v.editing.can_undo || v.editing.can_redo)
    entries.push({ key: "RightClickMenu.cleanedittemp", label: t("RightClickMenu.cleanedittemp"), icon: "clear-all", run: () => void edit({ op: "ClearEditCache" }) });
  if (preview && v.game?.kind !== "Analysis")
    entries.push({ key: "RightClickMenu.addSuggestionAsBranch", label: t("RightClickMenu.addSuggestionAsBranch"), run: () => void edit({ op: "AddVariationAsBranch", moves: preview }) });
  return entries;
}

/** RightClickMenu2 (a stone), Java order outside engine games; during a game only 悔棋
 *  (RightClickMenu2.java:67-75). 回看 reviews the stone whatever 启用点击棋子回看 says. */
function stoneMenu(point: Point): ContextEntry[] {
  if (state.view?.game) return [previousMove()];
  return [
    { key: "RightClickMenu2.moveStone", label: t("RightClickMenu2.moveStone"), run: () => startPick(point) },
    { key: "RightClickMenu2.switchone", label: t("RightClickMenu2.switchone"), run: () => void edit({ op: "EditStone", point, change: { kind: "Switch" } }) },
    { key: "RightClickMenu2.deleteone", label: t("RightClickMenu2.deleteone"), run: () => void edit({ op: "EditStone", point, change: { kind: "Delete" } }) },
    "sep",
    { key: "RightClickMenu2.review", label: t("RightClickMenu2.review"), run: () => pressStone(point, true) },
    "sep",
    previousMove(),
    { key: "RightClickMenu2.findStone", label: t("RightClickMenu2.findStone"), icon: "go-to-move", run: () => void edit({ op: "FindMove", point, any_branch: true }) },
  ];
}

// ------------------------------------------------------------------ presses

/** LizzieFrame.handleSetupBoardClick (java:9500): the tool's colour, inverted by a right click;
 *  the eraser removes either colour. */
function setupClick(point: Point, right: boolean): void {
  const tool = editing.setupTool;
  const stone: Stone | null = tool === "erase" ? null : (tool === "black") !== right ? "Black" : "White";
  void edit({ op: "SetupStone", point, stone });
}

/** LizzieFrame.togglePlayerNameWinrates: the win rates beside the names show or hide, kept for
 *  the next start (NameWinrates.toggle). */
function toggleNameWinrates(): void {
  setDisplay({ nameWinrates: !state.view!.settings.display.nameWinrates });
}

/** A left press at `point`; `drag` false when the press is already released (局部研究 tells a
 *  click at its release), so no stone drag starts. */
function leftPress(detail: number, point: Point | null, onNames: boolean, drag = true): void {
  const v = state.view!;
  const settings = v.settings.edit;
  const game = v.game;
  // Input.java:116: the second press of a double click finds the move instead of clicking;
  // during a game it is an ordinary press.
  if (detail === 2 && !v.editing.trying && settings.allowDoubleClick && !game) {
    if (point) void edit({ op: "FindMove", point, any_branch: false });
    return;
  }
  // onClicked's togglePlayerNameWinratesAt (LizzieFrame.java:9436-9443), off the grid only: a
  // press that reaches an intersection stays the board's.
  if (!point) {
    if (onNames) toggleNameWinrates();
    return;
  }
  // tryToMarkup, then Input.insert, then onClicked.
  if (editing.markup) {
    void edit({ op: "ToggleMark", point, tool: editing.markup });
    return;
  }
  const stone = stoneOn(point);
  if (editing.insert) {
    if (!stone) void edit({ op: "Insert", point, color: editing.insert });
    return;
  }
  if (stone) {
    // onClicked (LizzieFrame.java:9705-9714): a press on a stone starts 点击棋子回看, then a drag
    // with 启用拖动棋子 (never released onto the board during a game); Board.place ignores it.
    pressStone(point, false);
    if (drag && settings.allowDrag && !v.editing.trying && !game) moving = { from: point, color: stone, picked: false, at: positionKey() };
    return;
  }
  if (game) {
    // onClicked (LizzieFrame.java:9716-9727): the engine's turn ignores the press, a paused game
    // too; otherwise Board.place, which Rust refuses while the engine is still being set up.
    if (v.position.to_play !== game.human || game.phase === "Paused") return;
    void edit({ op: "Play", point, color: null });
    return;
  }
  playPoint(point, editing.placement === "alternate" ? null : editing.placement);
}

function playPoint(point: Point, color: Stone | null): void {
  const dismiss = state.view?.tsumego && trialDismissal();
  const move = edit({ op: "Play", point, color });
  if (dismiss) void move.then((result) => {
    if (result?.type === "Done") dismiss();
  });
}

function rightPress(clientX: number, clientY: number, point: Point | null): void {
  const v = state.view!;
  // onClickedRight (java:9609): with 添加黑子 / 添加白子 a right click plays the other colour,
  // and a stone opens its menu whatever show-right-menu says; not during a game (java:9628).
  if (point && editing.placement !== "alternate" && !v.game) {
    if (stoneOn(point)) openContextMenu(clientX, clientY, stoneMenu(point));
    else playPoint(point, editing.placement === "Black" ? "White" : "Black");
    return;
  }
  // openRightClickMenu (java:3079), else undoForRightClick.
  if (host.clearTableSelection()) return;
  if ((!v.settings.edit.showRightMenu && !host.previewMoves()) || !point) {
    previousMove().run!();
    return;
  }
  openContextMenu(clientX, clientY, stoneOn(point) ? stoneMenu(point) : pointMenu(point));
}

/** A target pick owns the press and its follow-up clicks/releases, not the record editor. */
let targetLeftSequence = false;
let targetMiddlePress = false;

export function cancelTargetPick(): boolean {
  const target = state.view?.tsumego?.target;
  if (!target?.picking) return false;
  void run({ type: "Tsumego", op: { op: "PickTarget", picking: null, version: target.version } });
  return true;
}

/** Input.mousePressed / IndependentMainBoard.mousePressed: a press at `point` (null off the grid);
 *  a popup opens at the main-window client point (`clientX`, `clientY`); `onNames` when it is on
 *  the players' names under the board. True when the press started a region selection
 *  (selectPressed), which the pressed surface drags to its release. */
export function pressBoard(point: Point | null, button: number, detail: number, altKey: boolean, clientX: number, clientY: number, onNames: boolean): boolean {
  if (!state.view || (button !== 0 && button !== 1 && button !== 2)) return false;
  const target = state.view.tsumego?.target;
  const followsPick = button === 0 && detail > 1 && targetLeftSequence;
  if (button === 0) targetLeftSequence = !!target?.picking || followsPick;
  if (button === 1) targetMiddlePress = !!target?.picking;
  if (target?.picking || followsPick) {
    if (moving) finishMove(null);
    if (button === 2) cancelTargetPick();
    else if (button === 0 && !followsPick && point && target?.picking) {
      void run({ type: "Tsumego", op: { op: "SelectTarget", point, version: target.version } });
    }
    return false;
  }
  // processCommentMousePressed: a press on the board closes the comment edit pane.
  commitComment();
  if (button === 1) return false;
  // Input.java:36-47 during an AI 陪练 game: a right press does nothing (onClickedRight); a left
  // press on the board is the human's move (onClicked), which the core takes or ignores; on a
  // position browsed back to it brings the board back to the game, whatever stands there.
  if (humanSlGameActive()) {
    if (button === 0 && point) void edit({ op: "Play", point, color: null });
    else if (button === 0 && onNames) toggleNameWinrates();
    return false;
  }
  // 死活分析's 编题态: a left press puts a black stone, a right press a white one; pressing a stone of
  // that colour removes it, one of the other colour turns it (the core's ToggleProblemStone).
  if (state.view.tsumego?.phase === "Editing") {
    if (point) void run({ type: "Tsumego", op: { op: "ToggleProblemStone", point, color: button === 2 ? "White" : "Black" } });
    return false;
  }
  if (state.view.editing.setup_mode) {
    if (point) setupClick(point, button === 2);
    return false;
  }
  if (moving?.picked) {
    finishMove(point);
    return false;
  }
  if (contextMenuShowing()) return false;
  // 局部研究: a left press waits for its release to tell a click (a move) from a drag (a region).
  if (state.view.tsumego?.study && button === 0) {
    studyPress = { point, last: point, region: altKey || studyToolLit(), detail, onNames };
    return true;
  }
  // Alt or a lit region button: the press starts a region selection, not a board edit.
  if (selecting(altKey)) {
    selectionPressed(altKey);
    return true;
  }
  if (button === 0) leftPress(detail, point, onNames);
  else rightPress(clientX, clientY, point);
  return false;
}

/** mouseReleased: the middle button plays the previewed variation (playMiddleVariation); the left
 *  one ends a stone dragged with 启用拖动棋子 at `point` (DraggedReleased). */
export function releaseBoard(point: Point | null, button: number): void {
  if (button === 1) {
    if (targetMiddlePress || state.view?.tsumego?.target?.picking || contextMenuShowing()) return;
    const moves = host.previewMoves();
    if (moves) void edit({ op: "PlayVariation", moves });
    return;
  }
  if (button !== 0 || !moving || moving.picked) return;
  const v = state.view;
  if (v && !v.tsumego?.target?.picking && !v.editing.trying && v.settings.edit.allowDrag) finishMove(point);
  else finishMove(null);
}

/** Binds the board panels: the main board and the second board (双引擎模式's right board, 思考模式's
 *  raw board), whose points `pointAt` resolves to the same intersections. */
export function bindBoardInput(boards: HTMLElement[], boardHost: BoardHost): void {
  host = boardHost;
  for (const board of boards) {
    board.addEventListener("contextmenu", (ev) => ev.preventDefault());
    board.addEventListener("mousedown", (ev) => {
      if (!state.view || (ev.button !== 0 && ev.button !== 1 && ev.button !== 2)) return;
      ev.preventDefault();
      const point = ev.button === 1 ? null : host.pointAt(ev.clientX, ev.clientY);
      if (pressBoard(point, ev.button, ev.detail, ev.altKey, ev.clientX, ev.clientY, host.onNames(ev.clientX, ev.clientY))) trackSelection(ev);
    });
    board.addEventListener("mouseup", (ev) => {
      if (ev.button === 1) releaseBoard(null, 1);
    });
  }
  window.addEventListener("mousemove", (ev) => {
    if (!moving) return;
    if (moving.picked || ev.buttons & 1) showGhost(ev.clientX, ev.clientY);
  });
  window.addEventListener("mouseup", (ev) => {
    if (ev.button === 0) releaseBoard(host.pointAt(ev.clientX, ev.clientY), 0);
  });
}

// ------------------------------------------------------------------ selections

/** 局部研究's left press until its release: a drag from the pressed intersection to another one
 *  (`last`, the latest under the pointer) adds an allowed region, and so does any press with Alt
 *  or 框选／追加区域 lit; a plain click plays as usual. */
let studyPress: { point: Point | null; last: Point | null; region: boolean; detail: number; onNames: boolean } | null = null;

type Range = { from: Point; to: Point };

/** What a release of the study press adds now, or null when it plays. */
function studyRange(): Range | null {
  const { point: from, last: to, region } = studyPress ?? {};
  if (!from || !to) return null;
  return region || from.x !== to.x || from.y !== to.y ? { from, to } : null;
}

/** A selection press dragged over `range` (selectDragged) with `point` the intersection under
 *  the pointer, or null off the grid (the study's region runs to it). */
export function dragSelection(range: Range | null, point: Point | null): void {
  if (state.view?.tsumego?.target?.picking) return;
  if (!studyPress) {
    selectionDragged(range);
    return;
  }
  studyPress.last = point ?? studyPress.last;
  studySelectionDragged(studyRange());
}

/** A selection press released over `range` at `point` (selectReleased; `altClick`, a release
 *  with Alt where it was pressed, is mouseClicked's 清除区域). The study's press adds its region
 *  or plays. */
export function endSelection(range: Range | null, point: Point | null, altClick: boolean): void {
  if (state.view?.tsumego?.target?.picking) {
    studyPress = null;
    selectionReleased(null);
    return;
  }
  const press = studyPress;
  if (!press) {
    selectionReleased(range);
    if (altClick) selectionClicked();
    return;
  }
  press.last = point ?? press.last;
  const chosen = studyRange();
  studyPress = null;
  studySelectionDragged(null);
  if (chosen) void run({ type: "Tsumego", op: { op: "AddStudyRegion", ...chosen } });
  else if (!press.region) leftPress(press.detail, press.point, press.onNames, false);
}

/** A selection on the main window's boards from its press to the release. */
function trackSelection(press: MouseEvent): void {
  const range = (ev: MouseEvent) => host.selectRange(press.clientX, press.clientY, ev.clientX, ev.clientY);
  const move = (ev: MouseEvent) => dragSelection(range(ev), host.pointAt(ev.clientX, ev.clientY));
  const up = (ev: MouseEvent) => {
    if (ev.button !== press.button) return;
    window.removeEventListener("mousemove", move);
    window.removeEventListener("mouseup", up);
    endSelection(range(ev), host.pointAt(ev.clientX, ev.clientY), ev.altKey && ev.clientX === press.clientX && ev.clientY === press.clientY);
  };
  window.addEventListener("mousemove", move);
  window.addEventListener("mouseup", up);
}

/** The record-editing keys of Input.keyPressed, in its precedence; browsing keys are left to
 *  the caller. Returns whether the key was handled. */
export function handleEditKey(e: KeyboardEvent): boolean {
  const ctrl = e.ctrlKey || e.metaKey; // controlIsPressed
  switch (e.key) {
    case "ArrowRight":
      if (e.shiftKey) {
        // Java also moves the branch down after 交换黑白 (a missing else); only the exchange runs.
        if (ctrl && e.altKey) command("menu.exchange");
        else void edit({ op: "MoveBranch", up: false });
        return true;
      }
      if (ctrl && e.altKey) {
        command("menu.spinRight");
        return true;
      }
      return false;
    case "ArrowLeft":
      if (e.shiftKey) {
        void edit({ op: "MoveBranch", up: true });
        return true;
      }
      if (ctrl && e.altKey) {
        command("menu.spinLeft");
        return true;
      }
      return false;
    case "ArrowUp":
      if (ctrl && e.altKey && !e.shiftKey) {
        command("menu.mirrorVertical");
        return true;
      }
      return false;
    case "ArrowDown":
      if (ctrl && e.altKey && !e.shiftKey) {
        command("menu.mirrorHorizon");
        return true;
      }
      return false;
    case "Home":
      if (!ctrl) return false;
      void edit({ op: "ClearBoard" });
      return true;
    case "Delete":
    case "Backspace":
      // Alt clears the analysis of the whole game (not a record edit).
      if (e.altKey) return false;
      void deleteWithPrompt(e.shiftKey);
      return true;
  }
  switch (e.code) {
    case "KeyL":
      void edit({ op: "SetAsMain" });
      return true;
    case "KeyP":
      // Input.java:450-455: during an AI 陪练 game P is the coach's 停一手.
      if (humanSlGameActive()) void run({ type: "HumanSl", op: { type: "Pass" } });
      else command("menu.playPassMove");
      return true;
    case "Comma": {
      // Alt+, is genmove (engine play).
      if (e.altKey) return false;
      const moves = host?.previewMoves();
      if (!moves) command("menu.playBestMove");
      else {
        const v = state.view;
        if (v?.tsumego?.mode === "Frame" && v.tsumego.phase === "Editing") {
          // The visible reference is an explicit choice, but editing only permits trying its first move.
          const point = moves[0];
          const target = v.tsumego.target;
          if (point && target && v.analysis) void run({ type: "Tsumego", op: { op: "TryReference", version: target.version, engine: v.analysis.engine, point } });
        } else void edit({ op: "PlayVariation", moves });
      }
      return true;
    }
    case "KeyI":
      command(e.ctrlKey ? "menu.setBoard" : "game.komi");
      return true;
    case "KeyV":
      // Ctrl+V pastes and Alt+V toggles the variation display; plain V is 试下.
      if (ctrl || e.altKey) return false;
      command("toolbar.try-play");
      return true;
  }
  return false;
}
